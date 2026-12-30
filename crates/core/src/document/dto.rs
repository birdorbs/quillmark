//! Versioned, storage-stable serialization for [`Document`].
//!
//! [`Document`]'s in-memory layout is an internal detail and is deliberately not
//! serialized directly. Persisting one converts it to a [`StoredDocument`]: a
//! versioned envelope whose wire format is frozen per schema version. `Document`
//! serializes through it via `#[serde(into / try_from)]`, so the ordinary serde
//! entry points produce and consume the versioned form transparently.
//!
//! Why the envelope is frozen and when a version retires:
//! `prose/INVARIANTS.md` § "Storage". Older tags migrate forward through a
//! chain of hops, and only the newest tree converts to the live [`Document`].
//!
//! # Adding a schema version
//!
//! The tag changes when the bytes the writer emits change, a dropped key or a
//! retired kind included. A bump that only adds vocabulary members needs only
//! the tag: it aliases the newest tree, and the reader matches both tags into
//! it. One that adds an optional key aliases the tree too, and the reader
//! refuses the key under the older tag. Otherwise:
//!
//! 1. Freeze the newest tree: leave its definitions and serde derives as they
//!    are, and replace any field whose type tracks the live crate
//!    (`StoredContent`) with `serde_json::Value`, or the frozen tree writes the
//!    new format under the old tag.
//! 2. Remove the frozen tree's conversions to and from the live `Document`.
//! 3. Add the new tree, its `From<&Document>` and `TryFrom<… for Document>`,
//!    and its `StoredDocument` variant under the new tag.
//! 4. Write the hop from the frozen tree: `From` where the mapping cannot fail,
//!    `TryFrom` where it can reject.
//! 5. Extend the reader so every older tag migrates through the chain.
//!
//! A tree that embeds structured data rejects bad input in its `Deserialize`,
//! as `StoredContent` does; freezing it moves that check into the hop.

#![allow(non_camel_case_types)]

use std::collections::HashSet;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use quillmark_content::lines::model::Lines;
use quillmark_content::markdown::ImportError;
use quillmark_content::model::Content as ContentModel;

use super::fences::DOCUMENT_KIND;
use super::meta::validate_composable_kind;
use super::payload::{
    MetaKey, Payload, PayloadItem, TITLE_FIELD, as_title, literal_title, trim_comment_text,
};
use super::prescan::NestedComment;
use super::{Card, Document};
use crate::quill::TITLE_KEY;
use crate::value::PathSegment;
use crate::value::QuillValue;
use crate::version::QuillReference;

/// The storage version tag every save writes: each card its kind, its title,
/// its label and its fields apart, the title and the body content-model values,
/// and the document's bibliography beside them.
///
/// The wire key is spelled `schema` though it names a storage version, not a
/// field schema: it is the serde tag [`StoredDocument`] dispatches on, and
/// retagging it would break the versioning it exists to serve.
pub const STORAGE_V0_157_0: &str = "quillmark/document@0.157.0";

/// The tag before [`STORAGE_V0_157_0`], read through the same tree. A row of
/// it holds no `bibliography` and no card `label`, keys a `0.155` reader
/// refuses, and so does the read of this tag.
pub const STORAGE_V0_155_0: &str = "quillmark/document@0.155.0";

/// The tag before [`STORAGE_V0_155_0`], read: a card's title is its field
/// named `title`, and its kind an entry of its payload.
///
/// It shares [`STORAGE_V0_153_0`]'s tree. Its content holds figures, captions,
/// references, labels, superscripts and subscripts, and a table cell or a
/// footnote's note can hold an equation, each of which a `0.153` reader
/// refuses.
pub const STORAGE_V0_154_0: &str = "quillmark/document@0.154.0";

/// The tag before [`STORAGE_V0_154_0`], read through the same tree.
///
/// It shares [`STORAGE_V0_135_0`]'s tree, and an image island names its key
/// by `src`, which a `0.135` reader does not decode.
pub const STORAGE_V0_153_0: &str = "quillmark/document@0.153.0";

/// The tag before [`STORAGE_V0_153_0`], read through the same tree: an image
/// island's `url` reads as its `src`.
///
/// It shares [`STORAGE_V0_134_0`]'s tree and adds the `codec` key to a
/// content value, which a `0.134` reader does not decode.
pub const STORAGE_V0_135_0: &str = "quillmark/document@0.135.0";

/// The tag before [`STORAGE_V0_135_0`], read through the same tree.
///
/// A row a pre-release build wrote under this tag holds the line form, and
/// loads migrated as an older tag's row does.
pub const STORAGE_V0_134_0: &str = "quillmark/document@0.134.0";

/// The tag before [`STORAGE_V0_134_0`], read.
pub const STORAGE_V0_131_0: &str = "quillmark/document@0.131.0";

/// The tag before [`STORAGE_V0_131_0`], read.
pub const STORAGE_V0_129_0: &str = "quillmark/document@0.129.0";

/// The tag before [`STORAGE_V0_129_0`], still read.
pub const STORAGE_V0_124_0: &str = "quillmark/document@0.124.0";

/// Read the storage version off a raw DTO payload without deserializing it.
///
/// `None` when `json` is not valid JSON, not an object, or carries no version
/// tag. The returned string is **not** validated against the supported set:
/// callers use it to tell a version this build does not read, newer or
/// retired, from a corrupt payload.
pub fn peek_storage_version(json: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Peek {
        schema: Option<String>,
    }
    serde_json::from_str::<Peek>(json).ok()?.schema
}

/// Versioned envelope for a persisted [`Document`].
///
/// The `schema` field selects the payload version. Deserialization dispatches
/// on it; unknown values are rejected. Every variant below the newest is
/// read-only and migrates forward on reconstruction, and a new version is a new
/// variant, leaving existing ones byte-stable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "schema")]
pub enum StoredDocument {
    #[serde(rename = "quillmark/document@0.157.0")]
    V0_157_0(DocumentV0_155_0),
    #[serde(rename = "quillmark/document@0.155.0")]
    V0_155_0(DocumentV0_155_0),
    #[serde(rename = "quillmark/document@0.154.0")]
    V0_154_0(DocumentV0_134_0),
    #[serde(rename = "quillmark/document@0.153.0")]
    V0_153_0(DocumentV0_134_0),
    #[serde(rename = "quillmark/document@0.135.0")]
    V0_135_0(DocumentV0_134_0),
    #[serde(rename = "quillmark/document@0.134.0")]
    V0_134_0(DocumentV0_134_0),
    #[serde(rename = "quillmark/document@0.131.0")]
    V0_131_0(DocumentV0_131_0),
    #[serde(rename = "quillmark/document@0.129.0")]
    V0_129_0(DocumentV0_129_0),
    #[serde(rename = "quillmark/document@0.124.0")]
    V0_124_0(DocumentV0_124_0),
}

/// Failure while reconstructing a [`Document`] from a [`StoredDocument`].
///
/// Only [`Self::InvalidQuillReference`] is typed: it is the one error a
/// non-malicious caller hits. Every other defect can only arise from a
/// hand-crafted storage DTO and reports through [`Self::Malformed`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum StorageError {
    /// A stored quill reference string could not be parsed.
    InvalidQuillReference {
        /// The offending string.
        value: String,
        /// Parser explanation.
        reason: String,
    },
    /// The stored document is structurally malformed in a way the markdown
    /// parser would reject. The message describes the specific defect.
    Malformed(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::InvalidQuillReference { value, reason } => {
                write!(f, "invalid quill reference {value:?}: {reason}")
            }
            StorageError::Malformed(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for StorageError {}

/// The document card's kind as every tag stores it. A row says `main` where the
/// rest of Quillmark says `document`.
const STORED_DOCUMENT_KIND: &str = "main";

/// The kind a stored composable card of kind `document` reads as. A row may
/// hold one, stored where that was a kind like any other, and no composable
/// card can be named so.
const RENAMED_DOCUMENT_KIND: &str = "document_";

/// The `0.157.0` representation of a [`Document`], and the `0.155.0` one
/// where it holds no `bibliography` and no `label`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentV0_155_0 {
    pub main: CardV0_155_0,
    #[serde(default)]
    pub cards: Vec<CardV0_155_0>,
    /// BibTeX source, under [`STORAGE_V0_157_0`] alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bibliography: Option<String>,
}

/// Frozen `0.155.0` representation of a [`Card`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardV0_155_0 {
    /// Absent, the document card's reads as `main`, and a composable card folds
    /// into the body above it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The title: a content value of one line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<StoredContent>,
    /// The label a reference names the card by, under [`STORAGE_V0_157_0`]
    /// alone, and never the document card's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub payload: PayloadV0_155_0,
    pub body: StoredContent,
    /// Whether the row is older than titles and never set this one. No row
    /// holds it.
    #[serde(skip)]
    pub(crate) title_owed: bool,
}

/// Frozen `0.155.0` representation of a [`Payload`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayloadV0_155_0 {
    #[serde(default)]
    pub items: Vec<PayloadItemV0_155_0>,
    #[serde(default)]
    pub nested_comments: Vec<NestedCommentV0_124_0>,
}

/// Frozen `0.155.0` representation of a payload item. An item carrying a key
/// its variant does not name fails the load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PayloadItemV0_155_0 {
    /// `$quill` system metadata: the quill reference string.
    Quill { value: String },
    /// `$id` system metadata: a composable card's id.
    Id { value: String },
    /// `$ext` system metadata: an opaque mapping, never in the plate JSON.
    Ext {
        value: serde_json::Map<String, serde_json::Value>,
    },
    /// `$seed` system metadata: a mapping keyed by card-kind carrying the
    /// per-kind seed overlays, never in the plate JSON.
    Seed {
        value: serde_json::Map<String, serde_json::Value>,
    },
    /// A user-defined field. One named `title` holds a value no title can.
    Field {
        key: String,
        value: serde_json::Value,
    },
    /// A YAML comment.
    Comment {
        text: String,
        #[serde(default)]
        inline: bool,
    },
}

/// Frozen `0.134.0` representation of a [`Document`]: the V0_129_0 tree, each
/// body a content-model value, raw since [`StoredContent`] tracks the live
/// crate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentV0_134_0 {
    pub main: CardV0_134_0,
    #[serde(default)]
    pub cards: Vec<CardV0_134_0>,
}

/// Frozen `0.134.0` representation of a [`Card`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardV0_134_0 {
    pub payload: PayloadV0_129_0,
    pub body: serde_json::Value,
}

/// A card's body embedded as a content-model value, through its canonical
/// JSON ([`quillmark_content::wire`]): `Serialize` validates, then writes the
/// key-sorted object; `Deserialize` reads it as a stored value
/// ([`ContentModel::from_value_lenient`]), so an invalid body fails the load
/// and a non-canonical one loads canonical, `rewritten` saying so. Both
/// directions check, as [`CanonicalContent`] does.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredContent {
    pub content: ContentModel,
    /// Whether the stored bytes spelled the body otherwise than `content`.
    pub rewritten: bool,
}

impl From<ContentModel> for StoredContent {
    fn from(content: ContentModel) -> Self {
        StoredContent {
            content,
            rewritten: false,
        }
    }
}

impl StoredContent {
    fn read(value: &serde_json::Value) -> Result<Self, quillmark_content::wire::ParseError> {
        ContentModel::from_value_lenient(value).map(|read| StoredContent {
            content: read.content,
            rewritten: read.rewritten,
        })
    }
}

impl Serialize for StoredContent {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.content
            .validate()
            .map_err(|inv| serde::ser::Error::custom(format!("content invariant: {inv}")))?;
        self.content.to_value().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for StoredContent {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        StoredContent::read(&value).map_err(serde::de::Error::custom)
    }
}

/// Frozen `0.131.0` representation of a [`Document`]: the V0_129_0 tree over
/// the content vocabulary holding the `font_family` mark, a table's `head` and
/// a cell's `colspan` and `rowspan`.
pub type DocumentV0_131_0 = DocumentV0_129_0;

/// Frozen `0.129.0` representation of a [`Document`]: the V0_124_0 tree over
/// the content vocabulary holding the `footnote` and `math` islands, the
/// `term` line kind and the `description` container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentV0_129_0 {
    pub main: CardV0_129_0,
    #[serde(default)]
    pub cards: Vec<CardV0_129_0>,
}

/// Frozen `0.129.0` representation of a [`Card`]. The `body` is the canonical
/// content embedded structurally (see [`CanonicalContent`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardV0_129_0 {
    pub payload: PayloadV0_129_0,
    pub body: CanonicalContent,
}

/// The V0_129_0 payload shape: identical to V0_124_0.
pub type PayloadV0_129_0 = PayloadV0_124_0;

/// Frozen `0.124.0` representation of a [`Document`], over the content
/// vocabulary without the `footnote` and `math` islands, the `term`
/// line kind and the `description` container.
///
/// Read-only, and its `body` is raw JSON rather than [`CanonicalContent`]. The
/// live type tracks the live crate, so embedding it here would make this tree
/// *write* the current spelling under the `@0.124.0` tag — the one thing a
/// frozen tree must not do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentV0_124_0 {
    pub main: CardV0_124_0,
    #[serde(default)]
    pub cards: Vec<CardV0_124_0>,
}

/// Frozen `0.124.0` representation of a [`Card`]. See [`DocumentV0_124_0`] for
/// why `body` is raw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardV0_124_0 {
    pub payload: PayloadV0_124_0,
    pub body: serde_json::Value,
}

/// Frozen `0.124.0` representation of a [`Payload`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayloadV0_124_0 {
    #[serde(default)]
    pub items: Vec<PayloadItemV0_124_0>,
    #[serde(default)]
    pub nested_comments: Vec<NestedCommentV0_124_0>,
}

/// Frozen `0.124.0` representation of a unified payload item. An item carrying
/// a key its variant does not name fails the load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PayloadItemV0_124_0 {
    /// `$quill` system metadata: the quill reference string.
    Quill { value: String },
    /// `$kind` system metadata.
    Kind { value: String },
    /// `$id` system metadata: a composable card's id. Written under
    /// [`STORAGE_V0_134_0`].
    Id { value: String },
    /// `$ext` system metadata: an opaque mapping carrying out-of-band
    /// extension data. Never emitted into the plate JSON.
    Ext {
        value: serde_json::Map<String, serde_json::Value>,
    },
    /// `$seed` system metadata: a mapping keyed by card-kind carrying the
    /// per-kind seed overlays. Never emitted into the plate JSON.
    Seed {
        value: serde_json::Map<String, serde_json::Value>,
    },
    /// A user-defined field.
    Field {
        key: String,
        value: serde_json::Value,
    },
    /// A YAML comment.
    Comment {
        text: String,
        #[serde(default)]
        inline: bool,
    },
}

/// A card body embedded as the **canonical content**. Its serde delegates to the
/// frozen canonical serializer (`quillmark_content::lines::serial`) rather than a
/// hand-mirrored DTO tree that could drift from it:
///
/// - `Serialize` validates, then emits the recursively key-sorted structure
///   byte-identical to `to_canonical_json()` as a **nested JSON object**, never
///   an escaped string, independent of `preserve_order`.
/// - `Deserialize` parses, normalizes, and validates, so an invalid content is
///   rejected at load rather than silently round-tripped.
///
/// Both directions check because [`Lines`] is the canonical-form token and
/// not a validity one: `validate` refuses only what `normalize` cannot repair.
/// A store that checked only on load would accept bytes it cannot read back.
#[derive(Debug, Clone, PartialEq)]
pub struct CanonicalContent(pub Lines);

impl Serialize for CanonicalContent {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0
            .validate()
            .map_err(|inv| serde::ser::Error::custom(format!("content invariant: {inv:?}")))?;
        quillmark_content::lines::serial::to_canonical_value(&self.0).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CanonicalContent {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        let rt = quillmark_content::lines::serial::from_canonical_value(&value)
            .map_err(serde::de::Error::custom)?;
        Ok(CanonicalContent(rt))
    }
}

/// Frozen `0.124.0` representation of a [`NestedComment`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NestedCommentV0_124_0 {
    pub container_path: Vec<CommentPathSegmentV0_124_0>,
    pub position: usize,
    pub text: String,
    pub inline: bool,
}

/// Frozen `0.124.0` representation of a [`PathSegment`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CommentPathSegmentV0_124_0 {
    Key(String),
    Index(usize),
}

impl From<Document> for StoredDocument {
    fn from(doc: Document) -> Self {
        StoredDocument::V0_157_0(DocumentV0_155_0::from(&doc))
    }
}

impl From<&Document> for DocumentV0_155_0 {
    fn from(doc: &Document) -> Self {
        DocumentV0_155_0 {
            main: CardV0_155_0 {
                kind: Some(STORED_DOCUMENT_KIND.to_string()),
                ..CardV0_155_0::from(doc.document_card())
            },
            cards: doc.cards().iter().map(CardV0_155_0::from).collect(),
            bibliography: doc.bibliography().map(str::to_string),
        }
    }
}

impl From<&Card> for CardV0_155_0 {
    fn from(card: &Card) -> Self {
        let stored = |content: &ContentModel| {
            StoredContent::from(content.without_transient_anchors().into_owned())
        };
        CardV0_155_0 {
            kind: card.kind().map(str::to_string),
            title: card.title().as_ref().map(stored),
            label: card.label().map(str::to_string),
            payload: PayloadV0_155_0::from(card.payload()),
            body: stored(card.body()),
            title_owed: false,
        }
    }
}

/// The hop out of the payload that held everything: `$kind` leaves the list,
/// and the `title` of each `$seed` overlay is its `$title`. A field named
/// `title` stays here, a string's words literal in it, and becomes the card's
/// title as every tag's does, in [`card_from_stored`].
fn card_out_of_payload(
    payload: PayloadV0_129_0,
    body: StoredContent,
) -> Result<CardV0_155_0, StorageError> {
    let mut kind = None;
    let sets_title = |item: &PayloadItemV0_124_0| matches!(item, PayloadItemV0_124_0::Field { key, value } if key == TITLE_FIELD && !value.is_null());
    let title_owed = !payload.items.iter().any(sets_title);
    let mut items: Vec<PayloadItemV0_155_0> = Vec::with_capacity(payload.items.len());
    let mut after_kind = false;
    for item in payload.items {
        let trails_kind = std::mem::take(&mut after_kind);
        items.push(match item {
            PayloadItemV0_124_0::Kind { value } => {
                if kind.replace(value).is_some() {
                    return Err(StorageError::Malformed(
                        "a card carries two $kind entries".into(),
                    ));
                }
                after_kind = true;
                continue;
            }
            PayloadItemV0_124_0::Quill { value } => PayloadItemV0_155_0::Quill { value },
            PayloadItemV0_124_0::Id { value } => PayloadItemV0_155_0::Id { value },
            PayloadItemV0_124_0::Ext { value } => PayloadItemV0_155_0::Ext { value },
            PayloadItemV0_124_0::Seed { mut value } => {
                for overlay in value.values_mut() {
                    title_out_of_fields(overlay);
                }
                PayloadItemV0_155_0::Seed { value }
            }
            PayloadItemV0_124_0::Field { key, mut value } => {
                if key == TITLE_FIELD
                    && let Some(title) = value.as_str().and_then(literal_title)
                {
                    value = title.to_value();
                }
                PayloadItemV0_155_0::Field { key, value }
            }
            PayloadItemV0_124_0::Comment { text, inline } => PayloadItemV0_155_0::Comment {
                text,
                inline: inline && !trails_kind,
            },
        });
    }
    Ok(CardV0_155_0 {
        kind,
        title: None,
        label: None,
        payload: PayloadV0_155_0 {
            items,
            nested_comments: payload.nested_comments,
        },
        body,
        title_owed,
    })
}

/// `overlay`'s `title`, where a title can hold it, under `$title`.
fn title_out_of_fields(overlay: &mut serde_json::Value) {
    let Some(overlay) = overlay.as_object_mut() else {
        return;
    };
    let Some(at) = overlay.keys().position(|key| key == TITLE_FIELD) else {
        return;
    };
    let mut title = overlay[TITLE_FIELD].clone();
    let _ = migrate_field(&mut title) | canonicalize_field(&mut title);
    if as_title(&title).is_none() || overlay.contains_key(TITLE_KEY) {
        return;
    }
    let title = overlay.shift_remove(TITLE_FIELD).expect("held above");
    overlay.shift_insert(at, TITLE_KEY.to_string(), title);
}

impl TryFrom<DocumentV0_134_0> for DocumentV0_155_0 {
    type Error = StorageError;

    fn try_from(d: DocumentV0_134_0) -> Result<Self, Self::Error> {
        let card = |c: CardV0_134_0| {
            let body = StoredContent::read(&c.body)
                .map_err(|e| StorageError::Malformed(format!("card body: {e}")))?;
            card_out_of_payload(c.payload, body)
        };
        Ok(DocumentV0_155_0 {
            main: card(d.main)?,
            cards: d.cards.into_iter().map(card).collect::<Result<_, _>>()?,
            bibliography: None,
        })
    }
}

/// The hop from the line form: each body migrates, minting its ids. Field and
/// `$seed` values migrate as a `0.134.0` row's do, in `card_from_stored`.
impl TryFrom<DocumentV0_129_0> for DocumentV0_155_0 {
    type Error = StorageError;

    fn try_from(d: DocumentV0_129_0) -> Result<Self, Self::Error> {
        let card = |c: CardV0_129_0| {
            let body = StoredContent {
                content: quillmark_content::migrate::from_lines(&c.body.0),
                rewritten: true,
            };
            card_out_of_payload(c.payload, body)
        };
        Ok(DocumentV0_155_0 {
            main: card(d.main)?,
            cards: d.cards.into_iter().map(card).collect::<Result<_, _>>()?,
            bibliography: None,
        })
    }
}

/// A field's line-form content, at any depth of its value, as the model.
/// True where one migrated.
fn migrate_field(value: &mut serde_json::Value) -> bool {
    if quillmark_content::wire::is_v1(value)
        && let Some(content) = super::emit::canonical_content(value)
    {
        *value = content.to_value();
        return true;
    }
    match value {
        serde_json::Value::Object(map) => map
            .values_mut()
            .fold(false, |any, v| migrate_field(v) | any),
        serde_json::Value::Array(items) => items
            .iter_mut()
            .fold(false, |any, v| migrate_field(v) | any),
        _ => false,
    }
}

/// Each content value in a field's value, at any depth, read as a stored
/// value is: one spelled otherwise than its canonical form is rewritten to
/// it. True where one was. A row says nothing of its fields' types, so a
/// writer's own map with a `text` and a `blocks` is known only by its other
/// keys or by not reading as content, and stays as written.
fn canonicalize_field(value: &mut serde_json::Value) -> bool {
    use quillmark_content::{units::is_content_value, wire};
    let defined = |value: &serde_json::Value| {
        let mut keys = value.as_object().into_iter().flat_map(|m| m.keys());
        keys.all(|k| wire::CONTENT_KEYS.contains(&k.as_str()))
    };
    if is_content_value(value)
        && defined(value)
        && let Ok(read) = ContentModel::from_value_lenient(value)
    {
        if read.rewritten {
            *value = read.content.to_value();
        }
        return read.rewritten;
    }
    match value {
        serde_json::Value::Object(map) => map
            .values_mut()
            .fold(false, |any, v| canonicalize_field(v) | any),
        serde_json::Value::Array(items) => items
            .iter_mut()
            .fold(false, |any, v| canonicalize_field(v) | any),
        _ => false,
    }
}

impl From<&Payload> for PayloadV0_155_0 {
    fn from(payload: &Payload) -> Self {
        PayloadV0_155_0 {
            items: payload
                .items()
                .iter()
                .map(PayloadItemV0_155_0::from)
                .collect(),
            nested_comments: payload
                .nested_comments()
                .iter()
                .map(NestedCommentV0_124_0::from)
                .collect(),
        }
    }
}

impl From<&PayloadItem> for PayloadItemV0_155_0 {
    fn from(item: &PayloadItem) -> Self {
        match item {
            PayloadItem::Quill { reference } => PayloadItemV0_155_0::Quill {
                value: reference.to_string(),
            },
            PayloadItem::Id { value } => PayloadItemV0_155_0::Id {
                value: value.clone(),
            },
            // The DTO keeps `$ext` / `$seed` as explicit variants, so the live
            // model's unified `Meta` splits back out by key. Neither carries
            // `nested_comments`: those live in the payload-level sidecar.
            PayloadItem::Meta {
                key: MetaKey::Ext,
                value,
            } => PayloadItemV0_155_0::Ext {
                value: value.clone(),
            },
            PayloadItem::Meta {
                key: MetaKey::Seed,
                value,
            } => PayloadItemV0_155_0::Seed {
                value: value.clone(),
            },
            PayloadItem::Field { key, value } => PayloadItemV0_155_0::Field {
                key: key.clone(),
                value: {
                    let mut value = value.as_json().clone();
                    quillmark_content::wire::strip_transient_anchors(&mut value);
                    value
                },
            },
            PayloadItem::Comment { text, inline } => PayloadItemV0_155_0::Comment {
                text: text.clone(),
                inline: *inline,
            },
        }
    }
}

impl From<&NestedComment> for NestedCommentV0_124_0 {
    fn from(nc: &NestedComment) -> Self {
        NestedCommentV0_124_0 {
            container_path: nc
                .container_path
                .iter()
                .map(CommentPathSegmentV0_124_0::from)
                .collect(),
            position: nc.position,
            text: nc.text.clone(),
            inline: nc.inline,
        }
    }
}

impl From<&PathSegment> for CommentPathSegmentV0_124_0 {
    fn from(seg: &PathSegment) -> Self {
        match seg {
            PathSegment::Key(k) => CommentPathSegmentV0_124_0::Key(k.clone()),
            PathSegment::Index(i) => CommentPathSegmentV0_124_0::Index(*i),
        }
    }
}

impl TryFrom<StoredDocument> for Document {
    type Error = StorageError;

    fn try_from(stored: StoredDocument) -> Result<Self, Self::Error> {
        from_stored(stored).map(|parsed| parsed.document)
    }
}

impl TryFrom<DocumentV0_155_0> for Document {
    type Error = StorageError;

    fn try_from(payload: DocumentV0_155_0) -> Result<Self, Self::Error> {
        document_from_stored(payload).map(|parsed| parsed.document)
    }
}

/// A stored row's [`Document`], with a
/// [`noncanonical_read`](super::noncanonical_read) warning for each content
/// value the read rewrote to its canonical form.
pub fn from_stored(stored: StoredDocument) -> Result<super::Parsed, StorageError> {
    match stored {
        StoredDocument::V0_155_0(payload) if payload.bibliography.is_some() => {
            Err(StorageError::Malformed(format!(
                "a `{STORAGE_V0_155_0}` row holds no `bibliography`: a row with one is \
                 `{STORAGE_V0_157_0}`"
            )))
        }
        StoredDocument::V0_155_0(payload)
            if payload.main.label.is_some() || payload.cards.iter().any(|c| c.label.is_some()) =>
        {
            Err(StorageError::Malformed(format!(
                "a card of a `{STORAGE_V0_155_0}` row holds no `label`: a row with one is \
                 `{STORAGE_V0_157_0}`"
            )))
        }
        StoredDocument::V0_157_0(payload) | StoredDocument::V0_155_0(payload) => {
            document_from_stored(payload)
        }
        StoredDocument::V0_154_0(payload)
        | StoredDocument::V0_153_0(payload)
        | StoredDocument::V0_135_0(payload)
        | StoredDocument::V0_134_0(payload) => document_from_stored(payload.try_into()?),
        StoredDocument::V0_131_0(payload) | StoredDocument::V0_129_0(payload) => {
            document_from_stored(payload.try_into()?)
        }
        StoredDocument::V0_124_0(payload) => {
            document_from_stored(DocumentV0_129_0::try_from(payload)?.try_into()?)
        }
    }
}

/// The warning a row owes for a composable card, or a `$seed` overlay, read as
/// of [`RENAMED_DOCUMENT_KIND`]. The host stores the row again, as it does any
/// other the read rewrote.
fn renamed_kind() -> crate::error::Diagnostic {
    let mut warning = super::noncanonical_read();
    warning.message = format!(
        "the kind `{DOCUMENT_KIND}` is the document card's, so one stored for a card reads \
         as `{RENAMED_DOCUMENT_KIND}`"
    );
    warning.hint = Some(format!(
        "rename the quill's card kind `{DOCUMENT_KIND}` to `{RENAMED_DOCUMENT_KIND}`, and store \
         the document again"
    ));
    warning
}

/// Move the `$seed` overlay for cards of kind `document`, and its comments, to
/// [`RENAMED_DOCUMENT_KIND`], as its cards are. True where one moved.
fn rename_seed(payload: &mut PayloadV0_155_0) -> bool {
    let seed = payload.items.iter_mut().find_map(|item| match item {
        PayloadItemV0_155_0::Seed { value } => Some(value),
        _ => None,
    });
    let Some(seed) = seed.filter(|seed| !seed.contains_key(RENAMED_DOCUMENT_KIND)) else {
        return false;
    };
    let Some(at) = seed.keys().position(|kind| kind == DOCUMENT_KIND) else {
        return false;
    };
    let overlay = seed.shift_remove(DOCUMENT_KIND).expect("held above");
    seed.shift_insert(at, RENAMED_DOCUMENT_KIND.to_string(), overlay);
    for comment in &mut payload.nested_comments {
        if let [
            CommentPathSegmentV0_124_0::Key(key),
            CommentPathSegmentV0_124_0::Key(kind),
            ..,
        ] = &mut comment.container_path[..]
            && key == "$seed"
            && kind == DOCUMENT_KIND
        {
            *kind = RENAMED_DOCUMENT_KIND.to_string();
        }
    }
    true
}

fn document_from_stored(mut payload: DocumentV0_155_0) -> Result<super::Parsed, StorageError> {
    let mut warnings = Vec::new();
    if rename_seed(&mut payload.main.payload) {
        warnings.push(renamed_kind().with_path(crate::path::DocPath::document().to_string()));
    }
    let (mut main, rewritten) = card_from_stored(payload.main)?;
    warnings.extend(rewritten.warnings(&crate::path::DocPath::document()));
    if main.quill().is_none() {
        return Err(StorageError::Malformed(
            "document card must carry a $quill entry".into(),
        ));
    }
    if main.id().is_some() {
        return Err(StorageError::Malformed(
            "document card must not carry a $id entry: it is addressed as `document`".into(),
        ));
    }
    if main.label().is_some() {
        return Err(StorageError::Malformed(
            "document card must not carry a label".into(),
        ));
    }
    match main.kind() {
        Some(STORED_DOCUMENT_KIND) | None => main.payload_mut().set_kind(DOCUMENT_KIND),
        Some(other) => {
            return Err(StorageError::Malformed(format!(
                "the document card's stored kind is {other:?}, where a row holds \
                 {STORED_DOCUMENT_KIND:?}"
            )));
        }
    }
    let mut cards = Vec::with_capacity(payload.cards.len());
    for (index, card) in payload.cards.into_iter().enumerate() {
        let (mut card, rewritten) = card_from_stored(card)?;
        let renamed = card.kind() == Some(DOCUMENT_KIND);
        if renamed {
            card.payload_mut().set_kind(RENAMED_DOCUMENT_KIND);
        }
        let at = crate::path::DocPath::card(card.kind(), index);
        if renamed {
            warnings.push(renamed_kind().with_path(at.to_string()));
        }
        warnings.extend(rewritten.warnings(&at));
        cards.push(card);
    }
    let mut kindless = false;
    let mut ids = std::collections::HashSet::new();
    for card in &cards {
        if let Some(id) = card.id() {
            if !super::card_id::is_card_id(id) {
                return Err(StorageError::Malformed(format!("invalid card id {id:?}")));
            }
            if !ids.insert(id) {
                return Err(StorageError::Malformed(format!(
                    "card id {id:?} is held by two cards"
                )));
            }
        }
        if card.quill().is_some() {
            return Err(StorageError::Malformed(
                "composable cards must not carry a $quill entry".into(),
            ));
        }
        if card.seed().is_some() {
            return Err(StorageError::Malformed(
                "composable cards must not carry a $seed entry".into(),
            ));
        }
        let Some(kind) = card.kind() else {
            kindless = true;
            continue;
        };
        match validate_composable_kind(kind) {
            Ok(()) => {}
            Err(super::meta::CardKindError::InvalidName) => {
                return Err(StorageError::Malformed(format!(
                    "invalid composable card kind {kind:?}: must match \
                     [a-z_][a-z0-9_]*"
                )));
            }
            Err(super::meta::CardKindError::Reserved) => {
                return Err(StorageError::Malformed(format!(
                    "composable card kind {kind:?} is reserved (root only)"
                )));
            }
        }
    }
    let doc = if kindless {
        fold_kindless(main, cards, payload.bibliography)?
    } else {
        Document::from_parts(main, cards, payload.bibliography)
    };
    within_card_ceiling(doc).map(|document| super::Parsed { document, warnings })
}

/// `doc`, when it holds no more cards than markdown parse admits.
fn within_card_ceiling(doc: Document) -> Result<Document, StorageError> {
    let (count, max) = (doc.cards().len(), crate::error::MAX_CARD_COUNT);
    if count > max {
        return Err(StorageError::Malformed(format!(
            "document has {count} cards, exceeding the maximum of {max}"
        )));
    }
    Ok(doc)
}

/// Fold each card naming no kind into the body above it: its fields and
/// comments as a code block, then its own body. A composable card names its
/// kind, so this is the one reading of such a stored card that keeps its text.
/// Its `$ext` drops, since `$ext` never reaches a render and the body does.
/// Every other card loads untouched.
fn fold_kindless(
    mut main: Card,
    cards: Vec<Card>,
    bibliography: Option<String>,
) -> Result<Document, StorageError> {
    let malformed = |e: &dyn std::fmt::Debug| {
        StorageError::Malformed(format!("folding a card with no kind: {e:?}"))
    };
    let mut kept: Vec<Card> = Vec::with_capacity(cards.len());
    for card in cards {
        if card.kind().is_some() {
            kept.push(card);
            continue;
        }
        let target = match kept.last_mut() {
            Some(card) => card,
            None => &mut main,
        };
        let mut payload = card.payload().clone();
        payload.take_ext();
        let mut yaml = String::new();
        super::emit::emit_payload_items(&mut yaml, &payload);
        let code = code_block(&yaml).map_err(|e| malformed(&e))?;
        let body = append_block(target.body(), &code).map_err(|e| malformed(&e))?;
        let body = append_block(&body, card.body()).map_err(|e| malformed(&e))?;
        body.validate().map_err(|e| malformed(&e))?;
        target.set_body(body);
    }
    Ok(Document::from_parts(main, kept, bibliography))
}

/// `yaml` as one untagged code block, imported as markdown so its text is
/// admitted as any body's is: a field value may hold a bidi control or a line
/// separator that body text refuses.
fn code_block(yaml: &str) -> Result<quillmark_content::model::Content, ImportError> {
    if yaml.trim().is_empty() {
        return Ok(quillmark_content::model::Content::empty());
    }
    let longest = yaml.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    let newline = if yaml.ends_with('\n') { "" } else { "\n" };
    super::import_body(&format!("{fence}\n{yaml}{newline}{fence}\n"))
}

/// `src` as the blocks following `dst`'s, each its own block outside every
/// container `dst` holds. `src` lands as new content under fresh ids, and an
/// anchor whose id `dst` already holds drops whole.
fn append_block(
    dst: &quillmark_content::model::Content,
    src: &quillmark_content::model::Content,
) -> Result<quillmark_content::model::Content, quillmark_content::change::ApplyError> {
    use quillmark_content::change::{AnchorStep, Step};
    use quillmark_content::model::{Anchor, Content};

    let void = |c: &Content| {
        c.text.is_empty() && c.marks.is_empty() && c.anchors.is_empty() && c.islands.is_empty()
    };
    if void(src) {
        return Ok(dst.clone());
    }
    let held: HashSet<String> = dst.anchor_ids().into_iter().collect();
    fn unheld(c: &mut Content, held: &HashSet<String>) {
        c.anchors.retain(|a| !held.contains(&a.id));
        for island in &mut c.islands {
            island
                .slots
                .values_mut()
                .for_each(|slot| unheld(slot, held));
        }
    }
    let mut src = src.clone();
    unheld(&mut src, &held);
    if void(dst) {
        return Ok(src);
    }
    let offset = dst.len_scalars() + 1;
    let mut change = quillmark_content::blocks::append(dst, &src);
    change.steps.extend(src.anchors.iter().map(|a| {
        Step::Anchor(AnchorStep::Place {
            anchor: Anchor::new(a.id.clone(), a.start + offset, a.end + offset),
            quote: None,
        })
    }));
    let filled = quillmark_content::mint::fill(&change, &[dst])?;
    Ok(quillmark_content::change::apply(dst, &filled.change)?.content)
}

impl TryFrom<CardV0_155_0> for Card {
    type Error = StorageError;

    fn try_from(card: CardV0_155_0) -> Result<Self, Self::Error> {
        card_from_stored(card).map(|(card, _)| card)
    }
}

/// A stored card, with what of it the read rewrote to its canonical form: its
/// body, and each field holding a content value spelled otherwise.
fn card_from_stored(mut card: CardV0_155_0) -> Result<(Card, Rewritten), StorageError> {
    let mut rewritten = Rewritten {
        title: card.title.as_ref().is_some_and(|title| title.rewritten),
        body: card.body.rewritten,
        fields: Vec::new(),
        seed: false,
    };
    for item in &mut card.payload.items {
        match item {
            PayloadItemV0_155_0::Field { key, value } => {
                if migrate_field(value) | canonicalize_field(value) {
                    rewritten.fields.push(key.clone());
                }
            }
            PayloadItemV0_155_0::Seed { value } => {
                for overlay in value.values_mut() {
                    rewritten.seed |= migrate_field(overlay) | canonicalize_field(overlay);
                }
            }
            _ => {}
        }
    }
    let mut payload = Payload::try_from(card.payload)?;
    validate_dto_payload(&payload)?;
    let blank =
        |title: &QuillValue| title.as_json().is_object() && as_title(title.as_json()) == Some(None);
    rewritten.title |= payload.get(TITLE_FIELD).is_some_and(blank);
    payload.lift_title();
    if let Some(title) = card.title {
        if payload.get(TITLE_FIELD).is_some() {
            return Err(StorageError::Malformed(
                "a card must not carry a title and a `title` field".into(),
            ));
        }
        if as_title(&title.content.to_value()).is_none() {
            return Err(StorageError::Malformed("a title must be one line".into()));
        }
        payload.set_title(Some(&title.content));
        rewritten.title |= payload.title().as_ref() != Some(&title.content);
    }
    if card.title_owed {
        payload.owe_title();
    }
    if let Some(kind) = card.kind {
        payload.set_kind(kind);
    }
    if let Some(label) = card.label {
        if !quillmark_content::attrs::is_label(&label) {
            return Err(StorageError::Malformed(format!("invalid label {label:?}")));
        }
        payload.set_label(Some(label));
    }
    Ok((Card::from_parts(payload, card.body.content), rewritten))
}

/// What a stored card's read rewrote to its canonical form.
struct Rewritten {
    title: bool,
    body: bool,
    fields: Vec<String>,
    /// Whether a `$seed` overlay held a content value spelled otherwise.
    seed: bool,
}

impl Rewritten {
    /// One [`noncanonical_read`](super::noncanonical_read) warning per value
    /// rewritten, at the card `at` names.
    fn warnings(self, at: &crate::path::DocPath) -> impl Iterator<Item = crate::error::Diagnostic> {
        let title = self.title.then(|| at.title());
        let body = self.body.then(|| at.body());
        let fields = self.fields.into_iter().map(|name| at.field(&name));
        let seed = self.seed.then(|| at.clone());
        title
            .into_iter()
            .chain(body)
            .chain(fields)
            .chain(seed)
            .map(|path| super::noncanonical_read().with_path(path.to_string()))
    }
}

// The hop into V0_129 decodes the raw `body` the V0_124 tree defers, which is
// also where an invalid legacy body is caught, `CanonicalContent`'s parse-time
// check not being available to a raw field.

impl TryFrom<DocumentV0_124_0> for DocumentV0_129_0 {
    type Error = StorageError;

    fn try_from(d: DocumentV0_124_0) -> Result<Self, Self::Error> {
        Ok(DocumentV0_129_0 {
            main: CardV0_129_0::try_from(d.main)?,
            cards: d
                .cards
                .into_iter()
                .map(CardV0_129_0::try_from)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl TryFrom<CardV0_124_0> for CardV0_129_0 {
    type Error = StorageError;

    fn try_from(card: CardV0_124_0) -> Result<Self, Self::Error> {
        let body = quillmark_content::lines::serial::from_canonical_value(&card.body)
            .map_err(|e| StorageError::Malformed(format!("card body: {e}")))?;
        Ok(CardV0_129_0 {
            payload: card.payload,
            body: CanonicalContent(body),
        })
    }
}

impl TryFrom<PayloadV0_155_0> for Payload {
    type Error = StorageError;

    fn try_from(p: PayloadV0_155_0) -> Result<Self, Self::Error> {
        let mut items = Vec::with_capacity(p.items.len());
        for item in p.items {
            items.push(PayloadItem::try_from(item)?);
        }
        let nested = p
            .nested_comments
            .into_iter()
            .map(NestedComment::from)
            .collect();
        Ok(Payload::from_items_with_nested(items, nested))
    }
}

impl TryFrom<PayloadItemV0_155_0> for PayloadItem {
    type Error = StorageError;

    fn try_from(item: PayloadItemV0_155_0) -> Result<Self, Self::Error> {
        Ok(match item {
            PayloadItemV0_155_0::Quill { value } => {
                let reference = QuillReference::from_str(&value).map_err(|reason| {
                    StorageError::InvalidQuillReference {
                        value: value.clone(),
                        reason,
                    }
                })?;
                PayloadItem::Quill { reference }
            }
            PayloadItemV0_155_0::Id { value } => PayloadItem::Id { value },
            PayloadItemV0_155_0::Ext { value } => PayloadItem::Meta {
                key: MetaKey::Ext,
                value: depth_check_meta_map(value, "$ext")?,
            },
            PayloadItemV0_155_0::Seed { value } => PayloadItem::Meta {
                key: MetaKey::Seed,
                value: depth_check_meta_map(value, "$seed")?,
            },
            PayloadItemV0_155_0::Field { key, value } => {
                super::edit::validate_field(&key, &value)
                    .map_err(|v| StorageError::Malformed(v.message(&key)))?;
                PayloadItem::Field {
                    key,
                    value: QuillValue::from_json(value),
                }
            }
            PayloadItemV0_155_0::Comment { text, inline } => PayloadItem::Comment {
                text: trim_comment_text(text),
                inline,
            },
        })
    }
}

/// Depth-bound a `$ext` / `$seed` mapping at the storage boundary (§8).
fn depth_check_meta_map(
    value: serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, StorageError> {
    crate::value::depth_check_meta_map(value, |max| {
        StorageError::Malformed(format!(
            "{key} nests deeper than the maximum of {} levels",
            max
        ))
    })
}

impl From<NestedCommentV0_124_0> for NestedComment {
    fn from(nc: NestedCommentV0_124_0) -> Self {
        NestedComment {
            container_path: nc
                .container_path
                .into_iter()
                .map(PathSegment::from)
                .collect(),
            position: nc.position,
            text: trim_comment_text(nc.text),
            inline: nc.inline,
        }
    }
}

impl From<CommentPathSegmentV0_124_0> for PathSegment {
    fn from(seg: CommentPathSegmentV0_124_0) -> Self {
        match seg {
            CommentPathSegmentV0_124_0::Key(k) => PathSegment::Key(k),
            CommentPathSegmentV0_124_0::Index(i) => PathSegment::Index(i),
        }
    }
}

/// Reject a payload no markdown-parsed `Document` could produce. The parser
/// rejects each on source; this guards hand-crafted storage DTOs.
fn validate_dto_payload(payload: &Payload) -> Result<(), StorageError> {
    super::edit::validate_payload(payload).map_err(|v| StorageError::Malformed(v.to_string()))
}

/// `doc` as a row of the tag `schema`, one before [`STORAGE_V0_155_0`]: each
/// card's kind and title in its payload.
#[cfg(test)]
pub(super) fn older_row(doc: &Document, schema: &str) -> serde_json::Value {
    let mut row = serde_json::to_value(doc).unwrap();
    row["schema"] = schema.into();
    let unfold = |card: &mut serde_json::Value| {
        let card = card.as_object_mut().unwrap();
        let (kind, title) = (card.remove("kind"), card.remove("title"));
        let items = card["payload"]["items"].as_array_mut().unwrap();
        let at = usize::from(items.first().is_some_and(|item| item["type"] == "quill"));
        if let Some(kind) = kind {
            items.insert(at, serde_json::json!({"type": "kind", "value": kind}));
        }
        if let Some(title) = title {
            items.push(serde_json::json!({"type": "field", "key": "title", "value": title}));
        }
    };
    unfold(&mut row["main"]);
    row["cards"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .for_each(unfold);
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Codec;

    fn sample() -> Document {
        Document::parse(
            "\
~~~yaml
$quill: sample_memo@0.1
# a top-level comment
memo_for:
  - ORG/SYMBOL # inline comment inside a sequence
date: 2504-10-05
subject: Subject of the Memorandum
~~~

The body of the memorandum.

# indorsement ::

~~~yaml
for: ORG/SYMBOL
from: ORG/SYMBOL
~~~

This body and the metadata above are an indorsement card.
",
        )
        .unwrap()
        .document
    }

    /// A row stores the document card as `main`, and one of an older tag reads
    /// equal and saves to the same bytes.
    #[test]
    fn a_row_stores_the_document_card_as_main() {
        let doc = sample();
        let row = serde_json::to_value(&doc).unwrap();
        assert_eq!(row["main"]["kind"], "main");
        for schema in [
            STORAGE_V0_157_0,
            STORAGE_V0_155_0,
            STORAGE_V0_154_0,
            STORAGE_V0_153_0,
            STORAGE_V0_135_0,
            STORAGE_V0_134_0,
        ] {
            let stored = match schema {
                STORAGE_V0_157_0 => row.clone(),
                STORAGE_V0_155_0 => {
                    let mut row = row.clone();
                    row["schema"] = schema.into();
                    row
                }
                _ => older_row(&doc, schema),
            };
            let read: Document = serde_json::from_value(stored).unwrap();
            assert_eq!(read, doc, "{schema}");
            assert_eq!(read.document_card().kind(), Some("document"));
            let saved = serde_json::to_string(&read).unwrap();
            assert_eq!(saved, serde_json::to_string(&doc).unwrap(), "{schema}");
        }
    }

    /// So is what `$seed` holds for that kind, its comments with it.
    #[test]
    fn a_stored_seed_for_kind_document_is_kept() {
        let source =
            "~~~yaml\n$quill: q\n$seed:\n  note:\n    a: 1\n  chapter:\n    # why\n    b: 2\n~~~\n";
        let doc = Document::parse(source).unwrap().document;
        let row = serde_json::to_string(&doc).unwrap();
        let row = row.replace("\"chapter\"", "\"document\"");
        let parsed = from_stored(serde_json::from_str(&row).unwrap()).unwrap();
        assert_eq!(parsed.warnings.len(), 1, "{:?}", parsed.warnings);
        let kept = source.replace("chapter", "document_");
        assert_eq!(parsed.document.to_markdown(), kept);
    }

    /// A card kind named `document` was one like any other, so a row may hold
    /// it, and its card is kept under a kind a card can have.
    #[test]
    fn a_stored_card_of_kind_document_is_kept() {
        let doc = sample();
        for schema in [STORAGE_V0_157_0, STORAGE_V0_154_0] {
            let mut row = match schema {
                STORAGE_V0_157_0 => serde_json::to_value(&doc).unwrap(),
                _ => older_row(&doc, schema),
            };
            match schema {
                STORAGE_V0_157_0 => row["cards"][0]["kind"] = "document".into(),
                _ => {
                    let items = row["cards"][0]["payload"]["items"].as_array_mut().unwrap();
                    let kind = items.iter_mut().find(|item| item["type"] == "kind");
                    kind.unwrap()["value"] = "document".into();
                }
            }
            let parsed = from_stored(serde_json::from_value(row).unwrap()).unwrap();
            let warned = |w: &crate::error::Diagnostic| {
                w.path.as_deref() == Some("cards.document_[0]")
                    && w.code.as_deref() == Some(super::super::NONCANONICAL_READ)
            };
            assert!(parsed.warnings.iter().any(warned), "{:?}", parsed.warnings);
            let (card, was) = (&parsed.document.cards()[0], &doc.cards()[0]);
            assert_eq!(card.kind(), Some("document_"));
            assert_eq!(card.body(), was.body());
            assert_eq!(card.id(), was.id());
            assert_eq!(card.payload().get("from"), was.payload().get("from"));
            let written = parsed.document.to_markdown();
            assert_eq!(Document::parse(&written).unwrap().document, parsed.document);
        }
    }

    /// `overwrite_body` takes a caller's content unchecked, so an invalid
    /// shape reaches the DTO.
    #[test]
    fn an_unreadable_body_is_refused_on_write() {
        use quillmark_content::model::{Container, ContainerKind, Content};

        let mut doc = sample();
        let mut body = Content::empty();
        body.text = "x".to_string();
        for n in 0..=quillmark_content::MAX_NESTING_DEPTH {
            let id = format!("q{n}");
            body.containers
                .push(Container::new(id.clone(), ContainerKind::Quote));
            body.blocks[0].path.push(id);
        }
        doc.document_card_mut().overwrite_body(body);
        let err = serde_json::to_string(&doc).expect_err("write refuses what load would reject");
        assert!(err.to_string().contains("nests 13 deep"), "{err}");
    }

    #[test]
    fn content_field_survives_storage_round_trip_losslessly() {
        // The storage DTO is the lossless carrier: an `underline` with no
        // markdown form survives here where a markdown save would drop it.
        use quillmark_content::model::MarkKind;

        let mut doc = sample();
        let mut content = quillmark_content::markdown::from_markdown("underlined intro")
            .unwrap()
            .content;
        content.marks.push(quillmark_content::model::Mark::new(
            0,
            10,
            quillmark_content::model::MarkKind::Underline,
        ));
        let json = content.to_value();
        let schema = crate::quill::FieldSchema::new(
            "intro".to_string(),
            crate::quill::FieldType::RichText {
                shape: crate::quill::Shape::Blocks,
            },
            None,
        );
        doc.document_card_mut()
            .commit_field("intro", crate::value::QuillValue::from_json(json), &schema)
            .unwrap();

        let stored = serde_json::to_string(&doc).unwrap();
        let restored: Document = serde_json::from_str(&stored).unwrap();
        assert_eq!(
            doc, restored,
            "content field must survive storage round-trip"
        );
        let read = restored
            .document_card()
            .field_content("intro", Codec::Richtext)
            .unwrap()
            .unwrap();
        assert!(
            read.marks
                .iter()
                .any(|m| matches!(m.kind, MarkKind::Underline)),
            "underline (content-only) must survive the DTO carrier"
        );
    }

    fn row_0_124_0(
        item: serde_json::Value,
        nested: serde_json::Value,
    ) -> serde_json::Map<String, serde_json::Value> {
        row(STORAGE_V0_124_0, item, nested)
    }

    fn row(
        schema: &str,
        item: serde_json::Value,
        nested: serde_json::Value,
    ) -> serde_json::Map<String, serde_json::Value> {
        let serde_json::Value::Object(row) = serde_json::json!({
            "schema": schema,
            "main": {
                "payload": { "items": [
                    { "type": "quill", "value": "q@1.0" },
                    { "type": "kind", "value": "main" },
                    item,
                ], "nested_comments": nested },
                "body": {"islands": [], "lines": [{"containers": [], "kind": "para"}],
                         "marks": [], "text": ""},
            },
            "cards": [],
        }) else {
            unreachable!()
        };
        row
    }

    #[test]
    fn a_row_with_an_unknown_key_fails_the_load() {
        let field = serde_json::json!({ "type": "field", "key": "a", "value": [1] });
        for schema in [STORAGE_V0_129_0, STORAGE_V0_124_0] {
            let with_fill = row(
                schema,
                serde_json::json!({ "type": "field", "key": "a", "value": 1, "fill": true }),
                serde_json::json!([]),
            );
            let mut at_root = row(schema, field.clone(), serde_json::json!([]));
            at_root.insert("extra".into(), serde_json::json!(1));
            let mut at_card = row(schema, field.clone(), serde_json::json!([]));
            at_card["main"]["extra"] = serde_json::json!(1);
            let mut at_payload = row(schema, field.clone(), serde_json::json!([]));
            at_payload["main"]["payload"]["extra"] = serde_json::json!(1);

            for (row, key) in [
                (with_fill, "fill"),
                (at_root, "extra"),
                (at_card, "extra"),
                (at_payload, "extra"),
            ] {
                let err = serde_json::from_value::<Document>(row.into()).unwrap_err();
                assert!(
                    err.to_string().contains(&format!("unknown field `{key}`")),
                    "{schema}: {err}"
                );
            }
        }
    }

    #[test]
    fn a_stored_nested_comment_spanning_lines_fails_the_load() {
        let row = row_0_124_0(
            serde_json::json!({ "type": "field", "key": "a", "value": [1] }),
            serde_json::json!([{
                "container_path": [{"Key": "a"}],
                "position": 0,
                "text": "x\n~~~\n\n~~~\n$kind: evil",
                "inline": false,
            }]),
        );
        assert!(serde_json::from_value::<Document>(row.into()).is_err());
    }

    /// The `0.124.0` hop decodes its raw body with the live decoder, which
    /// loads an element as the lines it held.
    #[test]
    fn a_0_124_0_row_reads_through_the_body_decode() {
        let mut row = row_0_124_0(
            serde_json::json!({ "type": "field", "key": "a", "value": [1] }),
            serde_json::json!([]),
        );
        row["main"]["body"] = serde_json::json!({
            "islands": [],
            "lines": [{"containers": [{"attrs": {"$name": "keep"}, "container": "element"}], "kind": "para"}],
            "marks": [],
            "text": "a",
        });
        let doc: Document = serde_json::from_value(row.into()).unwrap();
        assert!(doc.document_card().body().blocks[0].path.is_empty());
        let rewritten = serde_json::to_string(&doc).unwrap();
        assert_eq!(
            peek_storage_version(&rewritten).as_deref(),
            Some(STORAGE_V0_157_0)
        );
    }

    /// A `richtext` field rests as a content object inside an opaque payload
    /// value, under no schema tag of its own; one not in its canonical spelling
    /// stays as written, and the decoder's own tolerance is what reads it,
    /// under an older tag and a pre-release `0.134.0` row alike.
    #[test]
    fn a_legacy_content_field_reads_without_a_migration() {
        for schema in [STORAGE_V0_134_0, STORAGE_V0_129_0] {
            let field = serde_json::json!({ "type": "field", "key": "intro", "value": {
                "islands": [],
                "lines": [{"containers": [], "kind": "code", "lang": "rust"}],
                "marks": [{"end": 2, "start": 0, "type": "anchor", "id": "a1"}],
                "text": "hi",
            }});
            let stored = row(schema, field, serde_json::json!([]));
            let doc: Document = serde_json::from_value(stored.into()).unwrap();
            let content = Codec::Richtext
                .decode_field(
                    doc.document_card()
                        .payload()
                        .get("intro")
                        .unwrap()
                        .as_json(),
                )
                .expect("the legacy spelling still decodes");
            assert_eq!(
                content.blocks[0].kind,
                quillmark_content::model::BlockKind::Code {
                    lang: Some("rust".into())
                },
                "{schema}"
            );
            assert_eq!(content.anchors[0].id, "a1", "{schema}");
        }
    }

    /// A stored number reads back as the `f64` it was written from, so storing
    /// it again writes the same bytes.
    #[test]
    fn a_float_round_trips_through_storage_exactly() {
        let src = "~~~yaml\n$quill: q@1.0\nrate: 18.990000000000002\n~~~\n";
        let doc = Document::parse(src).unwrap().document;
        let json = serde_json::to_string(&doc).unwrap();
        assert!(json.contains("18.990000000000002"), "{json}");
        let restored = Document::from_stored(&json).unwrap().document;
        assert_eq!(serde_json::to_string(&restored).unwrap(), json);
    }

    /// A field's content is untagged, so no hop respells a stored `loss`, an
    /// `island` or `term` line kind, or an `element` container there: the
    /// decoder reads each.
    #[test]
    fn a_retired_content_spelling_in_a_field_loads() {
        let blob = |value: &str| {
            format!(
                r#"{{
                "schema": "quillmark/document@0.129.0",
                "main": {{
                    "payload": {{"items": [
                        {{"type": "quill", "value": "q@1.0"}},
                        {{"type": "kind", "value": "main"}},
                        {{"type": "field", "key": "x", "value": {value}}}
                    ]}},
                    "body": {{"islands": [], "lines": [{{"containers": [], "kind": "para"}}], "marks": [], "text": ""}}
                }},
                "cards": []
            }}"#
            )
        };

        let canonical = concat!(
            r#"{"islands":[{"id":"isl-0","props":{"alt":"a","url":"u.png"},"type":"image"},"#,
            r#"{"id":"isl-1","props":{"aligns":["none"],"header":[{"marks":[],"text":"h"}],"#,
            r#""rows":[[{"marks":[],"text":"c"}]]},"type":"table"}],"#,
            r#""lines":[{"containers":[],"kind":"para"},{"containers":[],"kind":"para"}],"#,
            r#""marks":[],"text":"see \ufffc\n\ufffc"}"#
        );
        let retired = canonical
            .replace(r#""id":"isl-0","#, r#""id":"isl-0","loss":"lossless","#)
            .replace(r#""id":"isl-1","#, r#""id":"isl-1","loss":"degraded","#)
            .replacen(r#""kind":"para"}]"#, r#""kind":"island"}]"#, 1)
            .replacen(
                r#"{"containers":[],"kind":"para"}"#,
                r#"{"containers":[{"attrs":{"$name":"keep"},"container":"element"}],"kind":"term"}"#,
                1,
            );
        assert_eq!(retired.matches(r#""loss":"#).count(), 2, "{retired}");
        assert!(retired.contains(r#""kind":"island""#), "{retired}");
        assert!(retired.contains(r#""kind":"term""#), "{retired}");
        let current = serde_json::from_str::<Document>(&blob(&canonical))
            .expect("the current spelling loads");
        let respelled =
            serde_json::from_str::<Document>(&blob(&retired)).expect("the retired spelling loads");
        assert_eq!(respelled.to_markdown(), current.to_markdown());
    }

    #[test]
    fn a_row_no_document_could_have_stored_fails_the_load() {
        use serde_json::json;

        let field = json!({ "type": "field", "key": "a", "value": 1 });
        let base = serde_json::Value::from(row(STORAGE_V0_129_0, field, json!([])));
        let card = |items: serde_json::Value| json!([{ "payload": { "items": items }, "body": base["main"]["body"] }]);
        for (at, value, message) in [
            (
                "/schema",
                json!("quillmark/document@0.99.0"),
                "unknown variant `quillmark/document@0.99.0`",
            ),
            (
                "/main/payload/items",
                json!([{ "type": "kind", "value": "main" }]),
                "$quill",
            ),
            (
                "/main/payload/items/0/value",
                json!("not a valid ref!!"),
                "invalid quill reference",
            ),
            (
                "/cards",
                card(json!([{ "type": "kind", "value": "main" }])),
                "reserved (root only)",
            ),
            (
                "/cards",
                card(json!([
                    { "type": "kind", "value": "indorsement" },
                    { "type": "seed", "value": { "note": { "from": "X" } } },
                ])),
                "composable cards must not carry a $seed entry",
            ),
        ] {
            let mut bad = base.clone();
            *bad.pointer_mut(at).unwrap() = value;
            let err = serde_json::from_value::<Document>(bad)
                .unwrap_err()
                .to_string();
            assert!(err.contains(message), "{err}");
        }
    }

    /// A stored card with no kind folds into the body above it: its fields
    /// and comments as a code block, then its body, whose marks shift with it.
    #[test]
    fn a_stored_kindless_card_folds_into_the_body_above() {
        let parsed = Document::parse(
            "~~~yaml\n$quill: q@1.0\n~~~\n\nIntro. ![a](a.png)\n\n# note ::\n\nNote.\n",
        )
        .unwrap()
        .document;
        let mut ext = serde_json::Map::new();
        ext.insert(
            "editor".into(),
            serde_json::json!({"title": "Secret draft name"}),
        );
        let kindless = Payload::from_items(vec![
            PayloadItem::Meta {
                key: MetaKey::Ext,
                value: ext,
            },
            PayloadItem::comment("note"),
            PayloadItem::Field {
                key: "name".to_string(),
                value: QuillValue::from_json(serde_json::json!("server")),
            },
        ]);
        let body = super::super::import_body("Conclusion. ![c](c.png)").unwrap();
        let kindless = Card::from_parts(kindless, body);
        let stored = Document {
            document_card: parsed.document_card().clone(),
            bibliography: None,
            cards: vec![kindless, parsed.cards()[0].clone()],
        };

        let image = |alt: &str, url: &str| serde_json::json!([{"id": "isl-0", "props": {"alt": alt, "url": url}, "type": "image"}]);
        let mut json = v1_row(
            &stored,
            STORAGE_V0_134_0,
            &[
                v1_para("Intro. \u{FFFC}", image("a", "a.png")),
                v1_para("Conclusion. \u{FFFC}", image("c", "c.png")),
                v1_para("Note.", serde_json::json!([])),
            ],
        );
        let anchor = serde_json::json!([{"type": "anchor", "id": "c1", "start": 0, "end": 5}]);
        json["main"]["body"]["marks"] = anchor.clone();
        json["cards"][1]["body"]["marks"] = anchor;
        json["cards"][0]["body"]["marks"] = serde_json::json!([
            {"type": "anchor", "id": "c1", "start": 0, "end": 10},
            {"type": "anchor", "id": "c2", "start": 0, "end": 10}
        ]);
        json["main"]["body"]["islands"][0]["id"] = "isl-1".into();
        json["cards"][0]["body"]["islands"][0]["id"] = "isl-1".into();
        let restored: Document = serde_json::from_value(json).unwrap();
        assert_eq!(restored.cards().len(), 1);
        assert_eq!(restored.cards()[0].kind(), Some("note"));
        assert_eq!(
            restored.document_card().body_markdown(),
            "Intro. ![a](a.png)\n\n```\n# note\nname: server\n```\n\nConclusion. ![c](c.png)"
        );
        let main = restored.document_card().body();
        let islands: Vec<&str> = main.islands.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(islands, ["isl-1", "isl-2"]);
        let anchors: Vec<(String, String)> = main
            .anchors
            .iter()
            .map(|a| {
                (
                    a.id.clone(),
                    main.text
                        .chars()
                        .skip(a.start)
                        .take(a.end - a.start)
                        .collect(),
                )
            })
            .collect();
        let expected = [("c1", "Intro"), ("c2", "Conclusion")];
        assert_eq!(
            anchors,
            expected.map(|(i, t)| (i.to_string(), t.to_string()))
        );
        assert_eq!(restored.cards()[0].body().anchors.len(), 1);
    }

    /// `doc` as a row of the line-form tag `schema`, its main body and each
    /// card's spelled as `bodies` holds them.
    fn v1_row(doc: &Document, schema: &str, bodies: &[serde_json::Value]) -> serde_json::Value {
        let mut row = older_row(doc, schema);
        assert_eq!(bodies.len(), 1 + doc.cards().len());
        row["main"]["body"] = bodies[0].clone();
        for (n, body) in bodies[1..].iter().enumerate() {
            row["cards"][n]["body"] = body.clone();
        }
        row
    }

    /// Every tag whose row reads without the `0.124.0` hop.
    const MODEL_TAGS: [&str; 6] = [
        STORAGE_V0_154_0,
        STORAGE_V0_153_0,
        STORAGE_V0_135_0,
        STORAGE_V0_134_0,
        STORAGE_V0_131_0,
        STORAGE_V0_129_0,
    ];

    /// `**hi** there` in the line form.
    fn v1_intro() -> serde_json::Value {
        serde_json::json!({
            "islands": [],
            "lines": [{"containers": [], "kind": "para"}],
            "marks": [{"end": 2, "start": 0, "type": "strong"}],
            "text": "hi there",
        })
    }

    /// One paragraph of `text` in the line form.
    fn v1_para(text: &str, islands: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "islands": islands,
            "lines": [{"containers": [], "kind": "para"}],
            "marks": [],
            "text": text,
        })
    }

    #[test]
    fn current_tag_round_trips_as_fixed_point() {
        let doc = sample();
        let first = serde_json::to_string(&doc).unwrap();
        let restored: Document = serde_json::from_str(&first).unwrap();
        assert_eq!(doc, restored);
        let second = serde_json::to_string(&restored).unwrap();
        assert_eq!(first, second);
    }

    /// A row whose body and field hold values a write's decode refuses loads
    /// them canonical, warned at each, and re-stores to bytes that load
    /// warning nothing; a row the write stored warns nothing.
    #[test]
    fn a_noncanonical_stored_value_loads_canonical_and_warns_where() {
        let mut row: serde_json::Value = serde_json::to_value(sample()).unwrap();
        let noncanonical = serde_json::json!({
            "text": "ab\ncd", "blocks": [{"id": "b0", "kind": "para"}, {"id": "b1", "kind": "para"}],
            "marks": [{"start": 3, "end": 5, "type": "strong"}, {"start": 0, "end": 2, "type": "strong"}, {"start": 1, "end": 1, "type": "emph"}],
        });
        row["main"]["body"] = noncanonical.clone();
        row["main"]["payload"]["items"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"type": "field", "key": "note", "value": noncanonical}));
        let json = row.to_string();
        assert!(ContentModel::from_value(&noncanonical).is_err());

        let parsed = Document::from_stored(&json).unwrap();
        let at: Vec<_> = parsed
            .warnings
            .iter()
            .map(|w| (w.code.as_deref(), w.path.as_deref()))
            .collect();
        assert_eq!(
            at,
            [
                (Some(super::super::NONCANONICAL_READ), Some("document.body")),
                (Some(super::super::NONCANONICAL_READ), Some("document.note"))
            ]
        );
        let doc = parsed.document;
        assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), doc);
        let canonical = ContentModel::from_value_lenient(&noncanonical)
            .unwrap()
            .content;
        assert_eq!(doc.document_card().body(), &canonical);
        assert_eq!(
            doc.document_card()
                .payload()
                .get("note")
                .map(|v| v.as_json().clone()),
            Some(canonical.to_value())
        );

        let restored = serde_json::to_string(&doc).unwrap();
        let again = Document::from_stored(&restored).unwrap();
        assert_eq!((again.document, again.warnings), (doc, Vec::new()));
        assert_eq!(
            Document::from_stored(&serde_json::to_string(&sample()).unwrap())
                .unwrap()
                .warnings,
            []
        );
    }

    /// A map shaped as content that is a writer's own, by a list no block
    /// reads from or by a key content has none of, loads as it was saved.
    #[test]
    fn a_map_that_only_looks_like_content_loads_as_saved() {
        let source = "~~~yaml\n$quill: q\nitem:\n  text: hello\n  blocks: [1, 2]\nextra:\n  text: hello\n  blocks:\n    - id: b0\n      kind: para\n  note: mine\n$seed:\n  note:\n    item:\n      text: a\n      blocks: [b]\n~~~\n";
        let doc = Document::parse(source).unwrap().document;
        let read = Document::from_stored(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!((read.document, read.warnings), (doc, Vec::new()));
    }

    /// A `0.135.0` row's image names its key `url`: it loads as `src`, warned
    /// at its card, and saves under the newest tag.
    #[test]
    fn a_0_135_0_image_url_loads_as_its_src() {
        let mut row = older_row(&sample(), STORAGE_V0_135_0);
        let body = |key: &str| {
            serde_json::json!({
                "text": "\u{FFFC}", "blocks": [{"id": "b0", "kind": "para"}],
                "islands": [{"id": "isl-0", "type": "image", "props": {"alt": "a", key: "p.png"}}],
            })
        };
        row["main"]["body"] = body("url");
        assert!(ContentModel::from_value(&body("url")).is_err());

        let parsed = Document::from_stored(&row.to_string()).unwrap();
        let codes: Vec<_> = parsed
            .warnings
            .iter()
            .map(|w| (w.code.as_deref(), w.path.as_deref()))
            .collect();
        assert_eq!(
            codes,
            [(Some(super::super::NONCANONICAL_READ), Some("document.body"))]
        );
        let doc = parsed.document;
        assert_eq!(
            doc.document_card().body(),
            &ContentModel::from_value(&body("src")).unwrap()
        );
        let saved = serde_json::to_value(&doc).unwrap();
        assert_eq!(saved["schema"], STORAGE_V0_157_0);
        assert_eq!(saved["main"]["body"]["islands"][0]["props"]["src"], "p.png");
    }

    /// A document holding a composable card saves under the newest tag, each card's
    /// `$id` an `id` item; an older row's cards mint theirs on load, the same
    /// ids on every load; a bad, duplicated, or document-card id refuses.
    #[test]
    fn a_card_id_saves_under_the_newest_tag() {
        let doc = sample();
        let row: serde_json::Value = serde_json::to_value(&doc).unwrap();
        assert_eq!(row["schema"], STORAGE_V0_157_0);
        let id = doc.cards()[0].id().unwrap().to_string();
        assert!(
            row["cards"][0]["payload"]["items"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!({"type": "id", "value": id}))
        );

        let mut older = v1_row(
            &doc,
            STORAGE_V0_129_0,
            &[
                v1_para("The body of the memorandum.", serde_json::json!([])),
                v1_para(
                    "This body and the metadata above are an indorsement card.",
                    serde_json::json!([]),
                ),
            ],
        );
        older["cards"][0]["payload"]["items"]
            .as_array_mut()
            .unwrap()
            .retain(|item| item["type"] != "id");
        let first: Document = serde_json::from_value(older.clone()).unwrap();
        let second: Document = serde_json::from_value(older).unwrap();
        assert_eq!(first.cards()[0].id(), second.cards()[0].id());
        assert!(first.cards()[0].id().is_some());

        let refuse = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut bad = row.clone();
            edit(&mut bad);
            serde_json::from_value::<Document>(bad)
                .unwrap_err()
                .to_string()
        };
        let set_id = |value: &str| {
            let value = value.to_string();
            move |row: &mut serde_json::Value| {
                for item in row["cards"][0]["payload"]["items"].as_array_mut().unwrap() {
                    if item["type"] == "id" {
                        item["value"] = value.clone().into();
                    }
                }
            }
        };
        assert!(refuse(&set_id("-x")).contains("invalid card id"));
        assert!(
            refuse(&|row| {
                let card = row["cards"][0].clone();
                row["cards"].as_array_mut().unwrap().push(card);
            })
            .contains("held by two cards")
        );
        assert!(
            refuse(&|row| {
                row["main"]["payload"]["items"]
                    .as_array_mut()
                    .unwrap()
                    .push(serde_json::json!({"type": "id", "value": "m"}));
            })
            .contains("must not carry a $id")
        );
    }

    /// Every save writes the newest tag, and a line-form row, of an older tag
    /// or a pre-release `0.134.0`, loads with its body and its line-form
    /// fields migrated, the same ids on every load.
    #[test]
    fn an_older_row_migrates_its_body_and_saves_under_the_newest_tag() {
        let intro = v1_intro();
        for schema in MODEL_TAGS {
            let row = serde_json::json!({
                "schema": schema,
                "main": {
                    "payload": {"items": [
                        {"type": "quill", "value": "q@0.1"},
                        {"type": "kind", "value": "main"},
                        {"type": "field", "key": "intro", "value": intro}
                    ]},
                    "body": {"text": "one\ntwo", "lines": [
                        {"kind": "para", "containers": []},
                        {"kind": "para", "containers": [], "continues": true}
                    ], "marks": [{"start": 0, "end": 3, "type": "anchor", "attrs": {"id": "c1"}}], "islands": []}
                },
                "cards": []
            });
            let first: Document = serde_json::from_value(row.clone()).unwrap();
            let second: Document = serde_json::from_value(row).unwrap();
            assert_eq!(first, second, "{schema}");
            assert_eq!(
                first.document_card().body().text,
                "one\u{2028}two",
                "{schema}"
            );
            assert_eq!(first.document_card().body().anchors.len(), 1, "{schema}");
            let field = first
                .document_card()
                .payload()
                .get("intro")
                .unwrap()
                .as_json();
            assert!(
                ContentModel::from_value(field).is_ok() && field.get("lines").is_none(),
                "{schema}"
            );
            let saved = serde_json::to_value(&first).unwrap();
            assert_eq!(saved["schema"], STORAGE_V0_157_0);
            assert_eq!(serde_json::from_value::<Document>(saved).unwrap(), first);
        }
    }

    /// A line-form value in a field or a `$seed` overlay, under any tag,
    /// loads as the model and warns at its card, so a host stores the row
    /// again before the line form stops being read.
    #[test]
    fn a_line_form_field_or_seed_value_migrates_and_warns() {
        let intro = v1_intro();
        for schema in MODEL_TAGS {
            let row = serde_json::json!({
                "schema": schema,
                "main": {
                    "payload": {"items": [
                        {"type": "quill", "value": "q@0.1"},
                        {"type": "kind", "value": "main"},
                        {"type": "seed", "value": {"note": {"blurb": intro}}},
                        {"type": "field", "key": "intro", "value": intro}
                    ]},
                    "body": {"text": "x", "lines": [{"kind": "para", "containers": []}], "marks": [], "islands": []}
                },
                "cards": []
            });
            let parsed = from_stored(serde_json::from_value(row).unwrap()).unwrap();
            let paths: Vec<_> = parsed
                .warnings
                .iter()
                .filter(|w| w.code.as_deref() == Some(super::super::NONCANONICAL_READ))
                .filter_map(|w| w.path.clone())
                .collect();
            assert!(
                paths.iter().any(|p| p == "document.intro"),
                "{schema}: {paths:?}"
            );
            assert!(paths.iter().any(|p| p == "document"), "{schema}: {paths:?}");
            let seed = parsed.document.document_card().seed().unwrap();
            let blurb = &seed["note"]["blurb"];
            assert!(
                ContentModel::from_value(blurb).is_ok() && blurb.get("lines").is_none(),
                "{schema}"
            );
            let saved = serde_json::to_value(&parsed.document).unwrap();
            assert!(!saved.to_string().contains("\"lines\""), "{schema}");
        }
    }

    /// Both tags refuse it, by two machineries: `CanonicalContent`'s
    /// parse-time check under the current one, the hop's own decode under
    /// `0.124.0`, whose frozen tree carries the body raw.
    #[test]
    fn deserialize_rejects_invalid_content_body() {
        for schema in [STORAGE_V0_129_0, STORAGE_V0_124_0] {
            let field = serde_json::json!({ "type": "field", "key": "a", "value": 1 });
            let mut row = row(schema, field, serde_json::json!([]));
            assert!(serde_json::from_value::<Document>(row.clone().into()).is_ok());
            row["main"]["body"]["text"] = "a\nb".into();
            assert!(
                serde_json::from_value::<Document>(row.into()).is_err(),
                "accepted a one-line `lines` over two lines of text under {schema}"
            );
        }
    }
}
