//! Unified payload representation.
//!
//! A [`Payload`] carries a card's kind and title, and its fields block's whole
//! YAML content in source order as [`PayloadItem`] variants: typed `$` system
//! metadata, user fields, and comments. One source-ordered list is the
//! canonical storage, so a comment adjacent to a `$` line round-trips through
//! the same mechanism as one adjacent to a user field.
//!
//! Comments inside a structured value live on the [`Payload`] itself, at paths
//! whose head segment names the entry that owns them — the form prescan
//! produces and the storage DTO stores, so neither end converts.
//!
//! The map-keyed accessors read the title, under [`TITLE_FIELD`], and then
//! each [`PayloadItem::Field`]; `$` entries have dedicated typed accessors.

use std::borrow::Cow;
use std::sync::LazyLock;

use indexmap::IndexMap;
use quillmark_content::markdown::ImportWarning;
use quillmark_content::model::{Content, ISLAND_SLOT};
use serde_json::{Map as JsonMap, Value as JsonValue};

use super::edit::PayloadViolation;
use super::prescan::NestedComment;
use crate::error::MAX_FIELD_COUNT;
use crate::quill::{CardSchema, FieldSchema, FieldType, Shape};
use crate::value::{PathSegment, QuillValue};
use crate::version::QuillReference;

/// The field name a card's title answers to: a write of it writes the title,
/// and a read of it reads the title.
pub const TITLE_FIELD: &str = "title";

static TITLE_FIELD_KEY: LazyLock<String> = LazyLock::new(|| TITLE_FIELD.to_string());

/// `value` as a card's title: `None` inside where it is null or blank, and
/// `None` for any value a title cannot hold, which is one that is no line of
/// `richtext`. A content object rests in its canonical form under the codec it
/// names, `plain` for words that are literal. A string rests as written, since
/// the card's kind says which of the two it is.
pub(crate) fn as_title(value: &JsonValue) -> Option<Option<QuillValue>> {
    let blank = match value {
        JsonValue::Null => true,
        JsonValue::String(text) => text.trim().is_empty(),
        _ => false,
    };
    if blank {
        return Some(None);
    }
    if value.is_string() {
        super::canonical_richtext_value(value, Shape::Line).ok()?;
        return Some(Some(QuillValue::from_json(value.clone())));
    }
    let title = Content::from_value(value)
        .ok()
        .filter(|title| Shape::Line.admits(title))?;
    Some((!title.is_blank()).then(|| QuillValue::from_json(title.to_value())))
}

/// A held title as content, a string read as markdown.
fn title_content(title: &JsonValue) -> Content {
    let read = match title {
        JsonValue::String(text) => {
            quillmark_content::markdown::from_markdown_admitting(text, Shape::Line.admit())
                .map(|imported| imported.content)
                .ok()
        }
        title => Content::from_value_lenient(title)
            .map(|read| read.content)
            .ok(),
    };
    read.expect("a held title reads as content")
}

/// `title` in the form a field of `schema`'s type reads. A string is that
/// already. Formatted content for a `text` field is its words without
/// formatting, an equation or a reference as its source, each anchor over the
/// words it was over, and any content for another type but `richtext` its words
/// as a string.
fn title_as<'a>(title: &'a QuillValue, schema: &FieldSchema) -> Cow<'a, QuillValue> {
    use quillmark_content::markdown;
    use quillmark_content::model::Codec;
    let reads = match schema.r#type {
        FieldType::RichText { .. } => Some(Codec::Rich),
        FieldType::Text { .. } => Some(Codec::Plain),
        _ => None,
    };
    if title.as_json().is_string() {
        return Cow::Borrowed(title);
    }
    let mut content = title_content(title.as_json());
    if reads == Some(content.codec) {
        return Cow::Borrowed(title);
    }
    if reads == Some(Codec::Rich) {
        content.codec = Codec::Rich;
        return Cow::Owned(QuillValue::from_json(content.to_value()));
    }
    content.marks.clear();
    if !content.islands.is_empty() {
        let mut islands = content.islands.iter().map(|island| {
            let mut alone = Content::empty();
            alone.text = ISLAND_SLOT.to_string();
            alone.islands.push(island.clone());
            markdown::to_markdown(&alone).replace('\n', " ")
        });
        let mut words = String::with_capacity(content.text.len());
        // Where each character of the title lands in its words, and the end.
        let mut landed = vec![0];
        let mut len = 0;
        for ch in content.text.chars() {
            if ch == ISLAND_SLOT {
                let source = islands.next().unwrap_or_default();
                len += source.chars().count();
                words.push_str(&source);
            } else {
                len += 1;
                words.push(ch);
            }
            landed.push(len);
        }
        drop(islands);
        let mut anchors = std::mem::take(&mut content.anchors);
        for anchor in &mut anchors {
            (anchor.start, anchor.end) = (landed[anchor.start], landed[anchor.end]);
        }
        content = markdown::from_plaintext(&words);
        content.anchors = anchors;
    }
    content.codec = Codec::Plain;
    Cow::Owned(QuillValue::from_json(match schema.r#type {
        FieldType::Text { .. } => content.to_value(),
        _ => JsonValue::String(markdown::to_plaintext(&content)),
    }))
}

/// Which out-of-band system-metadata map a [`PayloadItem::Meta`] carries.
///
/// `$ext` and `$seed` are the same shape: an opaque `Map<String, Value>` that
/// never reaches the plate JSON but round-trips through Markdown and the
/// storage DTO. They differ in canonical sort rank, root-only-ness, and whether
/// the seeding layer interprets them
/// ([`crate::document::SeedOverlay::from_json`] reads `$seed`; `$ext` stays
/// opaque).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetaKey {
    /// `$ext`: opaque out-of-band consumer state (editor renames, agent
    /// annotations). Allowed on any card.
    Ext,
    /// `$seed`: per-card-kind seed overlays. **Root-only** (like `$quill`).
    Seed,
}

impl MetaKey {
    /// The literal source key (`"$ext"` / `"$seed"`).
    pub fn as_str(self) -> &'static str {
        match self {
            MetaKey::Ext => "$ext",
            MetaKey::Seed => "$seed",
        }
    }

    /// Parse the source key (`"$ext"` / `"$seed"`), or `None` for any other key.
    pub fn from_key_str(key: &str) -> Option<Self> {
        match key {
            "$ext" => Some(MetaKey::Ext),
            "$seed" => Some(MetaKey::Seed),
            _ => None,
        }
    }

    /// Canonical sort rank among typed `$` entries (after `$id`).
    fn rank(self) -> u8 {
        match self {
            MetaKey::Ext => 2,
            MetaKey::Seed => 3,
        }
    }
}

/// One entry in a [`Payload`]: a typed `$` system metadata entry, a user field,
/// or a comment line.
///
/// The live in-memory model, deliberately **not** `Serialize`/`Deserialize`:
/// storage goes through the versioned DTOs in `document::dto`.
#[derive(Debug, Clone, PartialEq)]
pub enum PayloadItem {
    /// `$quill` system metadata, holding the parsed quill reference.
    Quill { reference: QuillReference },
    /// `$id` system metadata: a composable card's id, as spelled. A placed
    /// card's is a [card id](super::card_id::is_card_id) no other card holds.
    Id { value: String },
    /// `$ext` / `$seed` system metadata: an opaque mapping discriminated by
    /// [`MetaKey`], never emitted into the plate JSON.
    Meta {
        key: MetaKey,
        value: JsonMap<String, JsonValue>,
    },
    /// A user-defined YAML field.
    Field { key: String, value: QuillValue },
    /// A YAML comment. Text excludes the leading `#`, one optional space and
    /// the whitespace ending the line.
    ///
    /// An `inline` comment (`field: value # text`) attaches to the item that
    /// immediately precedes it; an orphan degrades to an own-line comment.
    Comment { text: String, inline: bool },
}

impl PayloadItem {
    /// Shorthand for a field entry.
    #[cfg(test)]
    pub(crate) fn field(key: impl Into<String>, value: QuillValue) -> Self {
        PayloadItem::Field {
            key: key.into(),
            value,
        }
    }

    /// The key a [`Payload`]'s nested comments address this entry by: a field's
    /// own key, or the literal `$ext` / `$seed`. `None` for the entries that
    /// carry no structured value to nest inside.
    fn nested_owner_key(&self) -> Option<&str> {
        match self {
            PayloadItem::Field { key, .. } => Some(key),
            PayloadItem::Meta { key, .. } => Some(key.as_str()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn comment(text: impl Into<String>) -> Self {
        PayloadItem::Comment {
            text: text.into(),
            inline: false,
        }
    }

    /// Canonical sort rank for typed `$` entries: `$quill` < `$id` < `$ext` <
    /// `$seed`. `None` for user fields and comments, which keep source
    /// order.
    fn meta_rank(&self) -> Option<u8> {
        match self {
            PayloadItem::Quill { .. } => Some(0),
            PayloadItem::Id { .. } => Some(1),
            PayloadItem::Meta { key, .. } => Some(key.rank()),
            _ => None,
        }
    }
}

/// `text` without the whitespace ending it: the text a comment holds, as a
/// parse of its line reads it.
pub(crate) fn trim_comment_text(mut text: String) -> String {
    text.truncate(text.trim_end().len());
    text
}

/// Ordered, comment-preserving payload of a card: a **read view** onto its
/// storage, holding its kind, its title, and its fields block's `$` entries,
/// user fields, and comments interleaved in source order.
///
/// A field named [`TITLE_FIELD`] is the title, unless its value is one a title
/// cannot hold, which stays a field for validation to refuse.
///
/// Mutation is crate-internal. The invariants an edit must hold — at most one
/// `$quill` / `$ext` / `$seed`, no duplicate field keys, every field
/// name matching `[A-Za-z_][A-Za-z0-9_]*`, at most [`MAX_FIELD_COUNT`] user
/// fields beside the title — are not all expressible in the mutators'
/// signatures, so out-of-crate authoring goes through the verbs that enforce them:
/// `Card::store_field` / `store_ext` / `store_seed_overlay`,
/// `Document::set_quill_ref`, and [`TypedWriter`](crate::writer::TypedWriter).
/// The count is the one a caller cannot check for itself, so the crate-internal
/// insert holds it rather than delegating it.
#[derive(Debug, Clone, PartialEq)]
pub struct Payload {
    kind: Option<String>,
    title: Option<QuillValue>,
    items: Vec<PayloadItem>,
    nested_comments: Vec<NestedComment>,
    from_one: Vec<String>,
}

/// The name [`Payload::from_one`] gives the field `field` of `kind`'s `$seed`
/// overlay.
pub(crate) fn seeded_name(kind: &str, field: &str) -> String {
    format!("$seed.{kind}.{field}")
}

fn split_seeded(name: &str) -> Option<(&str, &str)> {
    name.strip_prefix("$seed.")?.split_once('.')
}

impl Payload {
    pub(crate) fn new() -> Self {
        Self::from_items(Vec::new())
    }

    /// No `$` entries, no comments, each entry a field as it stands, `title`
    /// included.
    pub(crate) fn from_index_map(map: IndexMap<String, QuillValue>) -> Self {
        let items = map
            .into_iter()
            .map(|(key, value)| PayloadItem::Field { key, value })
            .collect();
        Self::from_items(items)
    }

    pub(crate) fn from_items(items: Vec<PayloadItem>) -> Self {
        Self::from_items_with_nested(items, Vec::new())
    }

    /// `nested_comments` addresses its owners by the head path segment, which
    /// is how prescan produces them and how the storage DTO stores them. An
    /// entry matching no item is inert: every reader filters by owner.
    pub(crate) fn from_items_with_nested(
        items: Vec<PayloadItem>,
        nested_comments: Vec<NestedComment>,
    ) -> Self {
        Self {
            kind: None,
            title: None,
            items,
            nested_comments,
            from_one: Vec::new(),
        }
    }

    /// The fields whose markdown strings count heading levels from `#`, as
    /// [`from_markdown_from_one`](quillmark_content::markdown::from_markdown_from_one)
    /// does, each a value of a row older than
    /// [`STORAGE_V0_155_0`](super::STORAGE_V0_155_0) no schema has read yet. A
    /// field a `$seed` overlay holds is [`seeded_name`]. A write of the field
    /// takes it off the list.
    pub(crate) fn from_one(&self) -> &[String] {
        &self.from_one
    }

    /// Set [`from_one`](Self::from_one) to the `names` this payload holds.
    pub(crate) fn set_from_one(&mut self, names: impl IntoIterator<Item = String>) {
        self.from_one.clear();
        for name in names {
            if self.from_one_value(&name).is_some() && !self.from_one.contains(&name) {
                self.from_one.push(name);
            }
        }
    }

    /// The value `name`, one of [`from_one`](Self::from_one)'s, names.
    pub(crate) fn from_one_value(&self, name: &str) -> Option<&JsonValue> {
        match split_seeded(name) {
            Some((kind, field)) => self.seed()?.get(kind)?.get(field),
            None => self.get(name).map(QuillValue::as_json),
        }
    }

    /// Each field of [`from_one`](Self::from_one) a `$seed` overlay holds, by
    /// its overlay's kind.
    pub(crate) fn seeded_from_one(&self) -> Vec<(String, String)> {
        let names = self.from_one.iter().filter_map(|name| split_seeded(name));
        names
            .map(|(kind, field)| (kind.to_string(), field.to_string()))
            .collect()
    }

    /// Replace the field `field` of `kind`'s `$seed` overlay with `value`, whose
    /// headings count from `##` and whose containers are the held value's.
    pub(crate) fn respell_seeded(&mut self, kind: &str, field: &str, value: JsonValue) {
        let seed = self.items.iter_mut().find_map(|item| match item {
            PayloadItem::Meta {
                key: MetaKey::Seed,
                value,
            } => Some(value),
            _ => None,
        });
        if let Some(slot) = seed
            .and_then(|seed| seed.get_mut(kind))
            .and_then(|overlay| overlay.get_mut(field))
        {
            *slot = value;
            let name = seeded_name(kind, field);
            self.from_one.retain(|held| *held != name);
        }
    }

    /// The field named [`TITLE_FIELD`] made the title, where a title can hold
    /// its value. A comment beside it stays.
    pub(crate) fn lift_title(&mut self) {
        let is_title = |item: &PayloadItem| matches!(item, PayloadItem::Field { key, .. } if key == TITLE_FIELD);
        let held = self.items.iter().find_map(|item| match item {
            PayloadItem::Field { value, .. } if is_title(item) => Some(value.as_json()),
            _ => None,
        });
        if let Some(title) = held.and_then(as_title) {
            let mut names = self.from_one.clone();
            let read = title.as_ref().is_some_and(|t| t.as_json().is_object());
            names.retain(|name| name != TITLE_FIELD || !read);
            self.take_item(is_title);
            self.title = title;
            self.set_from_one(names);
        }
    }

    /// The title, one line of content.
    pub fn title(&self) -> Option<Content> {
        self.title
            .as_ref()
            .map(|title| title_content(title.as_json()))
    }

    /// The title as it rests: content, or a string no kind has read yet.
    pub(crate) fn title_value(&self) -> Option<&QuillValue> {
        self.title.as_ref()
    }

    /// Set the title to `title`, as [`as_title`] rests it.
    pub(crate) fn hold_title(&mut self, title: QuillValue) {
        self.from_one.retain(|name| name != TITLE_FIELD);
        self.title = Some(title);
    }

    /// Set the title to `title`, one line of content, or clear it.
    pub(crate) fn set_title(&mut self, title: Option<&Content>) {
        self.from_one.retain(|name| name != TITLE_FIELD);
        self.title = title.and_then(|t| as_title(&t.to_value())?);
    }

    /// Comments inside this payload's structured values, at paths whose head
    /// segment names the owning entry: a field's key, or the literal `$ext` /
    /// `$seed`. One list for the whole payload, which is how prescan produces
    /// them and how the storage DTO stores them.
    pub fn nested_comments(&self) -> &[NestedComment] {
        &self.nested_comments
    }

    /// Drop the comments nested inside entry `key`. Every path that replaces or
    /// removes an entry runs it: the new value need not carry the positions the
    /// old one's comments sat at.
    fn prune_nested(&mut self, key: &str) {
        self.from_one.retain(|name| name != key);
        self.nested_comments.retain(
            |nc| !matches!(nc.container_path.first(), Some(PathSegment::Key(k)) if k == key),
        );
    }

    /// Replace existing field `key` with `value`, keeping each comment nested
    /// in it whose container `value` still holds, as a mapping or a sequence
    /// that is no content object. A rewrite of the field's content leaves
    /// keeps its comments.
    pub(crate) fn replace_keeping_nested(&mut self, key: &str, value: QuillValue) {
        let Some(slot) = self.items.iter_mut().find_map(|item| match item {
            PayloadItem::Field { key: k, value } if k == key => Some(value),
            _ => None,
        }) else {
            return;
        };
        *slot = value;
        let value = slot.as_json().clone();
        self.from_one.retain(|name| name != key);
        self.nested_comments
            .retain(|nc| match nc.container_path.split_first() {
                Some((PathSegment::Key(k), rest)) if k == key => holds_container(&value, rest),
                _ => true,
            });
    }

    /// Ordered iterator over raw items (`$` entries, fields, comments).
    pub fn items(&self) -> &[PayloadItem] {
        &self.items
    }

    /// Rename user field `from` to `to`, carrying the comments nested inside it.
    /// No-op when no such field exists; the caller owns `to` being a well-formed
    /// name not already present.
    pub(crate) fn rename_field(&mut self, from: &str, to: String) {
        let Some(slot) = self.items.iter_mut().find_map(|i| match i {
            PayloadItem::Field { key, .. } if key == from => Some(key),
            _ => None,
        }) else {
            return;
        };
        *slot = to.clone();
        for name in self.from_one.iter_mut().filter(|name| *name == from) {
            *name = to.clone();
        }
        for nc in &mut self.nested_comments {
            if matches!(nc.container_path.first(), Some(PathSegment::Key(k)) if k == from) {
                nc.container_path[0] = PathSegment::Key(to.clone());
            }
        }
    }

    /// Remove and return the first item matching `pred`, with the comments
    /// nested inside it. Its inline trailer stays, as an own-line comment.
    fn take_item(&mut self, pred: impl Fn(&PayloadItem) -> bool) -> Option<PayloadItem> {
        let pos = self.items.iter().position(pred)?;
        let item = self.items.remove(pos);
        if let Some(PayloadItem::Comment { inline, .. }) = self.items.get_mut(pos) {
            *inline = false;
        }
        if let Some(key) = item.nested_owner_key() {
            let key = key.to_string();
            self.prune_nested(&key);
        }
        Some(item)
    }

    /// The `$quill` reference, if declared.
    pub fn quill(&self) -> Option<&QuillReference> {
        self.items.iter().find_map(|i| match i {
            PayloadItem::Quill { reference } => Some(reference),
            _ => None,
        })
    }

    pub fn kind(&self) -> Option<&str> {
        self.kind.as_deref()
    }

    /// The `$id`, if declared: a composable card's id.
    pub fn id(&self) -> Option<&str> {
        self.items.iter().find_map(|i| match i {
            PayloadItem::Id { value } => Some(value.as_str()),
            _ => None,
        })
    }

    pub(crate) fn meta(&self, want: MetaKey) -> Option<&JsonMap<String, JsonValue>> {
        self.items.iter().find_map(|i| match i {
            PayloadItem::Meta { key, value, .. } if *key == want => Some(value),
            _ => None,
        })
    }

    /// Opaque: never interpreted, never emitted into the plate JSON.
    pub fn ext(&self) -> Option<&JsonMap<String, JsonValue>> {
        self.meta(MetaKey::Ext)
    }

    /// The raw `$seed` map, keyed by card-kind. Never reaches the plate JSON;
    /// index it by kind and pass the entry to
    /// [`crate::document::SeedOverlay::from_json`] for a parsed overlay.
    pub fn seed(&self) -> Option<&JsonMap<String, JsonValue>> {
        self.meta(MetaKey::Seed)
    }

    /// Set or replace the `$quill` entry, at its canonical position (before any
    /// `$id` / `$ext` / `$seed`). Comments are untouched.
    pub(crate) fn set_quill(&mut self, reference: QuillReference) {
        self.upsert_meta(PayloadItem::Quill { reference });
    }

    pub(crate) fn set_kind(&mut self, kind: impl Into<String>) {
        self.kind = Some(kind.into());
    }

    /// Set or replace the `$id` entry, after `$quill`.
    pub(crate) fn set_id(&mut self, id: impl Into<String>) {
        self.upsert_meta(PayloadItem::Id { value: id.into() });
    }

    /// Remove the `$id` entry.
    pub(crate) fn remove_id(&mut self) {
        self.take_item(|i| matches!(i, PayloadItem::Id { .. }));
    }

    /// Set or replace an out-of-band meta entry at its canonical position.
    /// Nested comments on a replaced entry are dropped (the new value may not
    /// contain matching positions).
    pub(crate) fn set_meta(&mut self, key: MetaKey, value: JsonMap<String, JsonValue>) {
        self.prune_nested(key.as_str());
        let held: Vec<(String, Option<JsonValue>)> = std::mem::take(&mut self.from_one)
            .into_iter()
            .map(|name| (name.clone(), self.from_one_value(&name).cloned()))
            .collect();
        self.upsert_meta(PayloadItem::Meta { key, value });
        let kept = held
            .into_iter()
            .filter(|(name, value)| self.from_one_value(name) == value.as_ref())
            .map(|(name, _)| name)
            .collect::<Vec<_>>();
        self.set_from_one(kept);
    }

    /// Set or replace the `$ext` entry, after `$quill` / `$id` and before any
    /// user field. Nested comments on a replaced entry are dropped.
    pub(crate) fn set_ext(&mut self, value: JsonMap<String, JsonValue>) {
        self.set_meta(MetaKey::Ext, value);
    }

    /// Set or replace the `$seed` entry, after `$quill` / `$id` / `$ext` and
    /// before any user field. Nested comments on a replaced entry are dropped.
    pub(crate) fn set_seed(&mut self, value: JsonMap<String, JsonValue>) {
        self.set_meta(MetaKey::Seed, value);
    }

    /// Remove an out-of-band meta entry, returning the previous map if any.
    /// Any nested comments attached to the entry are dropped.
    pub(crate) fn take_meta(&mut self, want: MetaKey) -> Option<JsonMap<String, JsonValue>> {
        let taken = self.take_item(|i| matches!(i, PayloadItem::Meta { key, .. } if *key == want));
        let names = std::mem::take(&mut self.from_one);
        self.set_from_one(names);
        match taken? {
            PayloadItem::Meta { value, .. } => Some(value),
            _ => unreachable!(),
        }
    }

    /// Remove the `$ext` entry, returning the previous map if any. Any
    /// nested comments attached to the entry are dropped.
    pub(crate) fn take_ext(&mut self) -> Option<JsonMap<String, JsonValue>> {
        self.take_meta(MetaKey::Ext)
    }

    fn upsert_meta(&mut self, new: PayloadItem) {
        let new_rank = new
            .meta_rank()
            .expect("upsert_meta only accepts $-typed items");
        for slot in self.items.iter_mut() {
            if slot.meta_rank() == Some(new_rank) {
                *slot = new;
                return;
            }
        }
        let insert_at = self
            .items
            .iter()
            .position(|i| matches!(i.meta_rank(), Some(r) if r > new_rank))
            .unwrap_or_else(|| {
                // Insert after the last lower-ranked `$` item and before any
                // non-`$` entry: keeps the `$` ordering without displacing
                // user fields. That item's inline trailer sits at the same
                // index and stays with it.
                let after = self
                    .items
                    .iter()
                    .rposition(|i| matches!(i.meta_rank(), Some(r) if r < new_rank))
                    .map_or(0, |p| p + 1);
                match self.items.get(after) {
                    Some(PayloadItem::Comment { inline: true, .. }) => after + 1,
                    _ => after,
                }
            });
        self.items.insert(insert_at, new);
    }

    /// Iterator over user `(key, &value)` pairs, the title first. Excludes
    /// `$` entries and comments; preserves source order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &QuillValue)> + '_ {
        let title = self.title.as_ref().map(|title| (&*TITLE_FIELD_KEY, title));
        title
            .into_iter()
            .chain(self.items.iter().filter_map(|item| match item {
                PayloadItem::Field { key, value, .. } => Some((key, value)),
                _ => None,
            }))
    }

    /// Iterator over user field keys, the title's first.
    pub fn keys(&self) -> impl Iterator<Item = &String> + '_ {
        self.iter().map(|(key, _)| key)
    }

    /// Number of user fields, the title among them (`$` entries and comments
    /// excluded).
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Look up a user-field value by key. `$` entries are invisible here: use
    /// [`quill`](Self::quill) / [`kind`](Self::kind) / [`ext`](Self::ext) /
    /// [`seed`](Self::seed).
    pub fn get(&self, key: &str) -> Option<&QuillValue> {
        self.iter().find(|(k, _)| *k == key).map(|(_, value)| value)
    }

    /// Number of user fields a card's count holds, its title not among them.
    pub(crate) fn field_count(&self) -> usize {
        self.keys().filter(|key| *key != TITLE_FIELD).count()
    }

    /// [`get`](Self::get) for a field of `schema`'s type: a title in the form
    /// that type reads, and a markdown string that counts
    /// [from `#`](Self::from_one) as the content it is.
    pub(crate) fn get_as(&self, key: &str, schema: &FieldSchema) -> Option<Cow<'_, QuillValue>> {
        match &self.title {
            Some(title) if key == TITLE_FIELD && !title.as_json().is_string() => {
                Some(title_as(title, schema))
            }
            _ => {
                let read = |value| self.counted(key, value, schema, &mut Vec::new());
                self.get(key).map(read)
            }
        }
    }

    /// `value`, the field `key`'s, as [`get_as`](Self::get_as) reads it, what
    /// its markdown drops pushed onto `drops` where it counts
    /// [from `#`](Self::from_one).
    pub(crate) fn counted<'a>(
        &self,
        key: &str,
        value: &'a QuillValue,
        schema: &FieldSchema,
        drops: &mut Vec<(Vec<PathSegment>, ImportWarning)>,
    ) -> Cow<'a, QuillValue> {
        if !self.from_one.iter().any(|name| name == key) {
            return Cow::Borrowed(value);
        }
        let read = crate::reader::read_from_one(value.as_json(), schema, drops);
        Cow::Owned(QuillValue::from_json(read))
    }

    /// [`to_index_map`](Self::to_index_map) for a card of `schema`, each value
    /// as [`get_as`](Self::get_as) reads it.
    pub(crate) fn fields_as(&self, schema: Option<&CardSchema>) -> IndexMap<String, QuillValue> {
        let mut map = self.to_index_map();
        if let (Some(title), Some(field)) = (
            &self.title,
            schema.and_then(|schema| schema.fields.get(TITLE_FIELD)),
        ) {
            map[TITLE_FIELD] = title_as(title, field).into_owned();
        }
        for name in &self.from_one {
            if let Some(field) = schema.and_then(|schema| schema.fields.get(name))
                && let Some(value) = map.get_mut(name)
            {
                *value = self
                    .counted(name, value, field, &mut Vec::new())
                    .into_owned();
            }
        }
        map
    }

    /// Insert or update a user field.
    /// Preserves position for an existing key; appends a new one. `$` entries
    /// and comments are untouched; replacing a field discards its
    /// `nested_comments` (the new value tree may not carry matching positions).
    ///
    /// The name and the value are the caller's to validate, as
    /// `Card::store_field` does. The count is this payload's own: an append past
    /// [`MAX_FIELD_COUNT`] is [`PayloadViolation::TooManyFields`], and a replace
    /// never fails, nor does a title.
    pub(crate) fn insert(
        &mut self,
        key: impl Into<String>,
        value: QuillValue,
    ) -> Result<Option<QuillValue>, PayloadViolation> {
        let key = key.into();
        if key != TITLE_FIELD {
            return self.insert_item(key, value);
        }
        let Some(title) = as_title(value.as_json()) else {
            let old = self.title.take();
            return Ok(self.insert_item(key, value)?.or(old));
        };
        let old = self.remove(TITLE_FIELD);
        self.title = title;
        Ok(old)
    }

    /// Refuse a field more than [`MAX_FIELD_COUNT`].
    fn check_room(&self) -> Result<(), PayloadViolation> {
        let count = self.field_count() + 1;
        match count > MAX_FIELD_COUNT {
            true => Err(PayloadViolation::TooManyFields {
                count,
                max: MAX_FIELD_COUNT,
            }),
            false => Ok(()),
        }
    }

    /// The `names` an insert would land past [`MAX_FIELD_COUNT`], and the count
    /// the whole run reaches; `None` when the run fits. A name is charged once,
    /// and only when it is absent, so what comes back is the run's overflowing
    /// tail in iterator order — which is what lets a batch refuse per name
    /// before it applies any of itself.
    pub(crate) fn overflow<'n>(
        &self,
        names: impl IntoIterator<Item = &'n str>,
    ) -> Option<(usize, Vec<&'n str>)> {
        let present: std::collections::HashSet<&str> = self.keys().map(String::as_str).collect();
        let mut added: std::collections::HashSet<&'n str> = std::collections::HashSet::new();
        let mut count = self.field_count();
        let mut past = Vec::new();
        for name in names {
            if name == TITLE_FIELD || present.contains(name) || !added.insert(name) {
                continue;
            }
            count += 1;
            if count > MAX_FIELD_COUNT {
                past.push(name);
            }
        }
        (!past.is_empty()).then_some((count, past))
    }

    /// Each field, its value open to an edit that keeps the comments nested
    /// inside it: the caller keeps every container those comments name.
    /// The title is not among them.
    pub(crate) fn fields_mut(&mut self) -> impl Iterator<Item = (&String, &mut QuillValue)> + '_ {
        self.items.iter_mut().filter_map(|item| match item {
            PayloadItem::Field { key, value } => Some((&*key, value)),
            _ => None,
        })
    }

    /// Insert or replace field `key` with `value`. Position-preserving for an
    /// existing key, append otherwise.
    fn insert_item(
        &mut self,
        key: String,
        value: QuillValue,
    ) -> Result<Option<QuillValue>, PayloadViolation> {
        for item in self.items.iter_mut() {
            if let PayloadItem::Field { key: k, value: v } = item {
                if k == &key {
                    let old = std::mem::replace(v, value);
                    self.prune_nested(&key);
                    return Ok(Some(old));
                }
            }
        }
        if key != TITLE_FIELD {
            self.check_room()?;
        }
        self.items.push(PayloadItem::Field { key, value });
        Ok(None)
    }

    /// Remove a user field by key, returning its value. Its inline trailer
    /// stays as an own-line comment; other comments and `$` entries are
    /// untouched.
    pub(crate) fn remove(&mut self, key: &str) -> Option<QuillValue> {
        if key == TITLE_FIELD
            && let Some(title) = self.title.take()
        {
            self.from_one.retain(|name| name != TITLE_FIELD);
            return Some(title);
        }
        match self
            .take_item(|item| matches!(item, PayloadItem::Field { key: k, .. } if k == key))?
        {
            PayloadItem::Field { value, .. } => Some(value),
            _ => unreachable!(),
        }
    }

    /// Project the user-field portion into an `IndexMap<String, QuillValue>`.
    /// Comments and `$` entries are dropped. Preserves order.
    pub fn to_index_map(&self) -> IndexMap<String, QuillValue> {
        self.iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qv(s: &str) -> QuillValue {
        QuillValue::from_json(serde_json::json!(s))
    }

    #[test]
    fn meta_setters_insert_in_canonical_order() {
        let mut fm = Payload::new();
        fm.insert("a", qv("Hi")).unwrap();
        fm.set_seed(JsonMap::new());
        fm.set_ext(JsonMap::new());
        fm.set_id("c1");
        fm.set_quill("foo@0.1".parse().unwrap());
        let items = fm.items();
        assert!(matches!(items[0], PayloadItem::Quill { .. }));
        assert!(matches!(items[1], PayloadItem::Id { .. }));
        assert!(matches!(
            items[2],
            PayloadItem::Meta {
                key: MetaKey::Ext,
                ..
            }
        ));
        assert!(matches!(
            items[3],
            PayloadItem::Meta {
                key: MetaKey::Seed,
                ..
            }
        ));
        assert!(matches!(items[4], PayloadItem::Field { .. }));
    }

    /// A nested comment addressed to `key`, one segment deep.
    fn nested(key: &str, text: &str) -> NestedComment {
        NestedComment {
            container_path: vec![PathSegment::Key(key.to_string())],
            position: 0,
            text: text.to_string(),
            inline: false,
        }
    }

    fn owners(fm: &Payload) -> Vec<&str> {
        fm.nested_comments()
            .iter()
            .map(|nc| match &nc.container_path[0] {
                PathSegment::Key(k) => k.as_str(),
                PathSegment::Index(_) => unreachable!("rooted at a key"),
            })
            .collect()
    }

    fn payload_with_nested() -> Payload {
        Payload::from_items_with_nested(
            vec![
                PayloadItem::Meta {
                    key: MetaKey::Ext,
                    value: JsonMap::new(),
                },
                PayloadItem::field("a", qv("1")),
                PayloadItem::field("b", qv("2")),
            ],
            vec![
                nested("a", "in a"),
                nested("b", "in b"),
                nested("$ext", "in ext"),
            ],
        )
    }

    /// Comments key off the owning entry, so touching one entry leaves every
    /// other entry's comments where they were.
    #[test]
    fn replacing_an_entry_prunes_only_its_own_nested_comments() {
        let mut fm = payload_with_nested();
        fm.insert("a", qv("updated")).unwrap();
        assert_eq!(owners(&fm), vec!["b", "$ext"]);

        let mut fm = payload_with_nested();
        fm.set_ext(JsonMap::new());
        assert_eq!(owners(&fm), vec!["a", "b"]);
    }

    #[test]
    fn removing_an_entry_takes_its_nested_comments_with_it() {
        let mut fm = payload_with_nested();
        fm.remove("a").expect("a is a field");
        assert_eq!(owners(&fm), vec!["b", "$ext"]);

        let mut fm = payload_with_nested();
        fm.take_meta(MetaKey::Ext).expect("$ext is present");
        assert_eq!(owners(&fm), vec!["a", "b"]);
    }

    /// Renaming carries them: the key is how a comment finds its value, so a
    /// rename that left the head behind would orphan every comment inside it.
    #[test]
    fn renaming_a_field_carries_its_nested_comments() {
        let mut fm = payload_with_nested();
        fm.rename_field("a", "renamed".to_string());
        assert_eq!(owners(&fm), vec!["renamed", "b", "$ext"]);
    }
}

/// Whether `path` reaches a mapping or a sequence inside `value` that is no
/// content object.
fn holds_container(value: &serde_json::Value, path: &[PathSegment]) -> bool {
    let mut at = value;
    for seg in path {
        let next = match (seg, at) {
            (PathSegment::Key(k), serde_json::Value::Object(map)) => map.get(k),
            (PathSegment::Index(i), serde_json::Value::Array(items)) => items.get(*i),
            _ => None,
        };
        match next {
            Some(v) => at = v,
            None => return false,
        }
    }
    match at {
        serde_json::Value::Array(_) => true,
        serde_json::Value::Object(_) => super::emit::canonical_content(at).is_none(),
        _ => false,
    }
}
