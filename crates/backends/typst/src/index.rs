//! The document's labels and bibliography keys, read once across every field,
//! body and card, and what each reference names among them.

use std::collections::{HashMap, HashSet};

use quillmark_content::attrs::{Reference, has_prefix, is_ref_key, math_label};
use quillmark_content::model::{
    BlockKind, Codec, ContainerKind, Content, HARD_BREAK, ISLAND_SLOT, Island, IslandType, MarkKind,
};

use quillmark_core::document::{BIBLIOGRAPHY_KEY, LABEL_KEY};
use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::path::{DocPath, DocSeg};
use quillmark_core::quill::QuillConfig;

use crate::bibliography::{Bibliography, DropReason};

/// What the plate JSON of one render holds for a reference to name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocIndex {
    /// Where the first thing in document order each label sits on is.
    labels: HashMap<String, DocPath>,
    /// Where the first in its own card is, for each card that repeats a label
    /// of an earlier one. The document card is no index.
    repeated: HashMap<(Option<usize>, String), DocPath>,
    /// The label of each labelled card, at its title.
    cards: HashMap<DocPath, String>,
    /// The title of each labelled card whose plate data holds one.
    titles: HashMap<DocPath, Content>,
    /// The key of each bibliography entry that reads.
    keys: HashSet<String>,
    /// Those entries' source, where one reads.
    bibliography: Option<String>,
}

/// What a reference's key names. A label wins over a bibliography key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Label,
    Entry,
    Nothing,
}

impl DocIndex {
    pub fn names(&self, key: &str) -> Named {
        match (self.labels.contains_key(key), self.keys.contains(key)) {
            (true, _) => Named::Label,
            (false, true) => Named::Entry,
            (false, false) => Named::Nothing,
        }
    }

    /// Index the plate JSON `data` of a quill of `config`, with a warning for
    /// each label and entry a second one repeats, each entry and field that
    /// does not read, each reference that names nothing or two things, each
    /// labelled figure with no caption, and each text that spells a label,
    /// a reference or a caption and is none.
    pub fn read(config: &QuillConfig, data: &serde_json::Value) -> (Self, Vec<Diagnostic>) {
        let mut index = DocIndex::default();
        let mut diags = Vec::new();
        if let Some(source) = data.get(BIBLIOGRAPHY_KEY).and_then(|v| v.as_str()) {
            let read = Bibliography::read(source);
            let at = DocPath::bibliography();
            diags.extend(read.dropped.iter().map(|d| dropped_entry(&at, d)));
            diags.extend(read.fields.iter().map(|f| dropped_field(&at, f)));
            index.bibliography = (!read.keys.is_empty()).then_some(read.source);
            index.keys = read.keys.into_iter().collect();
        }
        let mut refs: Vec<(DocPath, String)> = Vec::new();
        let mut cards = labelled_cards(data).peekable();
        config.each_plate_content(data, &mut |at, content| {
            while let Some((label, card)) = cards.next_if(|(_, card)| card_of(card) <= card_of(at))
            {
                index.hold_card(label, &card, &mut diags);
            }
            if index.cards.contains_key(at) {
                index.titles.insert(at.clone(), content.clone());
            }
            each_label(content, &mut |label| index.hold(label, at, &mut diags));
            each_uncaptioned(content, &mut |label| diags.push(uncaptioned(at, label)));
            let mut met = HashSet::new();
            each_key(content, &mut |key| {
                if met.insert(key.to_string()) {
                    refs.push((at.clone(), key.to_string()));
                }
            });
        });
        for (label, card) in cards {
            index.hold_card(label, &card, &mut diags);
        }
        for (at, key) in &refs {
            let labelled = index.labels.contains_key(key);
            let (code, message, hint) = match (labelled, index.keys.contains(key)) {
                (false, false) => (
                    "ref::unresolved",
                    format!(
                        "`{key}` names no label and no bibliography entry, so the reference prints as typed"
                    ),
                    "Correct the key, add the label or the entry it names, or write `\\@` for plain text.",
                ),
                (true, true) => (
                    "ref::ambiguous",
                    format!(
                        "`{key}` names both a label and a bibliography entry, and the label is used"
                    ),
                    "Rename the label or the entry's key.",
                ),
                _ => continue,
            };
            diags.push(
                Diagnostic::new(Severity::Warning, message)
                    .with_code(code.to_string())
                    .with_path(at.to_string())
                    .with_arg("key", key.as_str().into())
                    .with_hint(hint.to_string()),
            );
        }
        config.each_plate_content(data, &mut |at, content| {
            each_unread(content, &index, &mut |unread| {
                diags.push(unread_diagnostic(at, unread));
            });
        });
        (index, diags)
    }

    /// The source of the bibliography's entries that read, `None` where none
    /// does.
    pub fn bibliography(&self) -> Option<&str> {
        self.bibliography.as_deref()
    }

    /// What `label` means at `at`: its first holder in the same card, else its
    /// first in the document. `None` where nothing holds it.
    pub fn held(&self, label: &str, at: Option<&DocPath>) -> Option<Held<'_>> {
        let card = at.and_then(card_of);
        let own = self.repeated.get(&(card, label.to_string()));
        let (at, name) = match own {
            Some(own) => {
                let card = card.map_or("document".to_string(), |index| index.to_string());
                (own, format!("_qm.{card}.{label}"))
            }
            None => (self.labels.get(label)?, label.to_string()),
        };
        let card = self.cards.get(at).is_some_and(|held| held == label);
        let title = self.titles.get(at).filter(|_| card);
        Some(Held { at, name, title })
    }

    /// The Typst label of the card whose title is at `at`, where it has one.
    pub fn title_name(&self, at: &DocPath) -> Option<String> {
        let label = self.cards.get(at)?;
        self.held(label, Some(at)).map(|held| held.name)
    }

    fn hold(&mut self, label: &str, at: &DocPath, diags: &mut Vec<Diagnostic>) {
        let Some(first) = self.labels.get(label) else {
            self.labels.insert(label.to_string(), at.clone());
            return;
        };
        let card = card_of(at);
        let apart = card_of(first) != card;
        let own = (card, label.to_string());
        let earlier = self.repeated.get(&own).unwrap_or(first);
        diags.push(duplicate_label(
            at,
            label,
            earlier,
            card_of(earlier) != card,
        ));
        if apart {
            self.repeated.entry(own).or_insert_with(|| at.clone());
        }
    }

    fn hold_card(&mut self, label: String, card: &DocPath, diags: &mut Vec<Diagnostic>) {
        let title = card.title();
        self.hold(&label, &title, diags);
        self.cards.insert(title, label);
    }

    /// Whether the bibliography holds an entry that reads under `key`.
    pub fn is_entry(&self, key: &str) -> bool {
        self.keys.contains(key)
    }
}

/// What a label means where it is used.
#[derive(Debug, Clone, PartialEq)]
pub struct Held<'a> {
    pub at: &'a DocPath,
    /// The Typst label it is written under.
    pub name: String,
    /// The title that carries it, where it is a card's.
    pub title: Option<&'a Content>,
}

/// The index of the card `at` is in, `None` for the document card.
fn card_of(at: &DocPath) -> Option<usize> {
    match at.segs().first() {
        Some(DocSeg::Card { index, .. }) => Some(*index),
        _ => None,
    }
}

/// Each labelled card of the plate JSON `data`, its label and its path.
fn labelled_cards(data: &serde_json::Value) -> impl Iterator<Item = (String, DocPath)> + '_ {
    let cards = data.get("$cards").and_then(|v| v.as_array());
    cards
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, card)| {
            let label = card.get(LABEL_KEY)?.as_str()?;
            let kind = card.get("$kind").and_then(|k| k.as_str());
            Some((label.to_string(), DocPath::card(kind, index)))
        })
}

/// Call `each` on every label of `content` in the order its text runs, a
/// container's ahead of what it holds.
fn each_label(content: &Content, each: &mut dyn FnMut(&str)) {
    let read = content.figures();
    let mut figures: HashMap<&str, &str> = content
        .containers
        .iter()
        .filter(|c| read.contains(c.id.as_str()))
        .filter_map(|c| match &c.kind {
            ContainerKind::Figure(attrs) => Some((c.id.as_str(), attrs.label.as_deref()?)),
            _ => None,
        })
        .collect();
    let mut islands = content.islands.iter();
    for (block, text) in content.blocks.iter().zip(content.text.split('\n')) {
        for id in &block.path {
            if let Some(label) = figures.remove(id.as_str()) {
                each(label);
            }
        }
        if let BlockKind::Heading {
            label: Some(label), ..
        } = &block.kind
        {
            each(label);
        }
        for island in islands.by_ref().take(text.matches(ISLAND_SLOT).count()) {
            if island.island_type == IslandType::Math
                && let Some(label) = math_label(&island.props)
            {
                each(label);
            }
            for slot in island.slots.values() {
                each_label(slot, each);
            }
        }
    }
}

/// Call `each` on the label of every figure of `content`, its cells' and notes'
/// too, whose caption is missing or blank.
fn each_uncaptioned(content: &Content, each: &mut dyn FnMut(&str)) {
    let mut bare = content.figures();
    for (block, text) in content.blocks.iter().zip(content.text.split('\n')) {
        if block.kind == BlockKind::Caption
            && !text.trim().is_empty()
            && let Some(id) = block.path.last()
        {
            bare.remove(id.as_str());
        }
    }
    for container in content.containers.iter() {
        if let ContainerKind::Figure(attrs) = &container.kind
            && let Some(label) = &attrs.label
            && bare.contains(container.id.as_str())
        {
            each(label);
        }
    }
    for slot in content.islands.iter().flat_map(|i| i.slots.values()) {
        each_uncaptioned(slot, each);
    }
}

/// Text that spells a label, a reference or a caption and was read as none.
#[derive(Debug, PartialEq)]
enum Unread {
    /// `@key`, whose key names something, and whether that is an entry.
    Key(String, bool),
    /// `{#label …}`.
    Label(String),
    /// A `: ` line beside a block it could caption.
    Caption,
}

/// Call `each` once on each spelling `content` holds as text outside its code,
/// its cells' and notes' too.
fn each_unread(content: &Content, index: &DocIndex, each: &mut dyn FnMut(Unread)) {
    fn walk(content: &Content, index: &DocIndex, out: &mut Vec<Unread>) {
        if content.codec == Codec::Plain {
            return;
        }
        let code: Vec<(usize, usize)> = content
            .marks
            .iter()
            .filter(|m| m.kind == MarkKind::Code)
            .map(|m| (m.start, m.end))
            .collect();
        if stray_caption(content) {
            out.push(Unread::Caption);
        }
        let mut start = 0;
        for (block, text) in content.blocks.iter().zip(content.text.split('\n')) {
            if text.contains(['@', '{']) && !matches!(block.kind, BlockKind::Code { .. }) {
                let chars: Vec<char> = text.chars().collect();
                for at in 0..chars.len() {
                    let coded = |&(a, b): &(usize, usize)| (a..b).contains(&(start + at));
                    let found = match chars[at] {
                        '@' | '{' if code.iter().any(coded) => None,
                        '@' if at == 0 || !chars[at - 1].is_alphanumeric() => {
                            key_at(&chars[at + 1..], index)
                        }
                        '{' => label_at(&chars[at + 1..]),
                        _ => None,
                    };
                    out.extend(found.filter(|f| !out.contains(f)));
                }
            }
            start += text.chars().count() + 1;
        }
        for slot in content.islands.iter().flat_map(|i| i.slots.values()) {
            walk(slot, index, out);
        }
    }
    let mut out = Vec::new();
    walk(content, index, &mut out);
    out.into_iter().for_each(each);
}

/// The longest key opening `after` that names something, where it ends a word.
/// A label a bare `@` reads is text only where its author wrote it so.
fn key_at(after: &[char], index: &DocIndex) -> Option<Unread> {
    let word: String = after.iter().take_while(|c| !c.is_whitespace()).collect();
    let ends = word.char_indices().map(|(at, c)| (at + c.len_utf8(), c));
    let mut ends: Vec<usize> = ends
        .filter(|&(end, c)| {
            let next = word[end..].chars().next();
            (c.is_alphanumeric() || c == '_')
                && !next.is_some_and(|n| n.is_alphanumeric() || n == '_')
        })
        .map(|(end, _)| end)
        .take(16)
        .collect();
    ends.reverse();
    ends.into_iter()
        .map(|end| &word[..end])
        .filter(|key| is_ref_key(key) && !has_prefix(key))
        .find_map(|key| match index.names(key) {
            Named::Nothing => None,
            named => Some(Unread::Key(key.to_string(), named == Named::Entry)),
        })
}

/// Whether a paragraph opening `: ` stands right above an image, a table or a
/// code block, or a line opening so right under an image.
fn stray_caption(content: &Content) -> bool {
    let slot = ISLAND_SLOT.to_string();
    let spells = |text: &str| text.starts_with(": ");
    let mut islands = content.islands.iter();
    let mut above = false;
    for (block, text) in content.blocks.iter().zip(content.text.split('\n')) {
        let first = islands.clone().next().map(|i| &i.island_type);
        islands
            .by_ref()
            .take(text.matches(ISLAND_SLOT).count())
            .for_each(drop);
        let captionable = match block.kind {
            BlockKind::Code { .. } => true,
            _ => text == slot && matches!(first, Some(IslandType::Image | IslandType::Table)),
        };
        let mut lines = text.split(HARD_BREAK);
        let tight = first == Some(&IslandType::Image)
            && lines.next() == Some(slot.as_str())
            && lines.next().is_some_and(spells);
        if tight || (above && captionable) {
            return true;
        }
        above = block.kind == BlockKind::Para && spells(text);
    }
    false
}

/// The label an unread attribute block opening before `after` spells.
fn label_at(after: &[char]) -> Option<Unread> {
    let end = after.iter().position(|c| matches!(c, '{' | '}'))?;
    let inner: String = after[..end].iter().collect();
    let label = inner.split_whitespace().find_map(|p| p.strip_prefix('#'))?;
    let word = label.starts_with(|c: char| c.is_alphabetic());
    (after[end] == '}' && word).then(|| Unread::Label(label.to_string()))
}

fn unread_diagnostic(at: &DocPath, unread: Unread) -> Diagnostic {
    let (code, name, key, message, hint) = match unread {
        Unread::Caption => {
            return Diagnostic::new(
                Severity::Warning,
                "A line opening `: ` is text here, not a caption.".to_string(),
            )
            .with_code("caption::unread".to_string())
            .with_path(at.to_string())
            .with_hint(
                "Put it under the image, table or code block it captions, with a blank line between."
                    .to_string(),
            );
        }
        Unread::Key(key, entry) => {
            let hint = if entry {
                format!(
                    "Write `[@{key}]`, `[@{key}, p. 7]` with a comma before the page, or `@{{{key}}}` or \
                     `@{{{key}}} [p. 7]` in a sentence. Several take semicolons: `[@{key}; @other]`. \
                     Words such as \"see\" go before the bracket."
                )
            } else {
                format!("Write `[@{key}]`.")
            };
            let message = format!("`@{key}` is text here, not a reference to `{key}`.");
            ("ref::unread", "key", key, message, hint)
        }
        Unread::Label(label) => {
            let message = format!("`{{#{label}}}` is text here, not a label.");
            let hint = "A label is letters and digits with a single `:`, `-`, `_` or `.` between them. It ends a \
                        heading, a display equation's line or the `: ` line under a figure, after a space, \
                        beside only what that place takes."
                .to_string();
            ("label::unread", "label", label, message, hint)
        }
    };
    Diagnostic::new(Severity::Warning, message)
        .with_code(code.to_string())
        .with_path(at.to_string())
        .with_arg(name, key.into())
        .with_hint(hint)
}

/// Call `each` on every key `content` refers to, its cells' and notes' too.
fn each_key(content: &Content, each: &mut dyn FnMut(&str)) {
    fn held(islands: &[Island], each: &mut dyn FnMut(&str)) {
        for island in islands {
            if island.island_type == IslandType::Ref
                && let Some(reference) = Reference::read(&island.props)
            {
                let items = reference.items.iter();
                items.for_each(|item| each(&item.key));
            }
            for slot in island.slots.values() {
                held(&slot.islands, each);
            }
        }
    }
    held(&content.islands, each);
}

fn uncaptioned(at: &DocPath, label: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        format!(
            "Figure `{label}` has no caption, so its number prints only where it is referred to."
        ),
    )
    .with_code("caption::missing".to_string())
    .with_path(at.to_string())
    .with_arg("label", label.into())
    .with_hint(format!("Write one: `: Caption {{#{label}}}`."))
}

fn duplicate_label(at: &DocPath, label: &str, first: &DocPath, apart: bool) -> Diagnostic {
    let mut message = format!("Label `{label}` is already used earlier, in `{first}`");
    message.push_str(match apart {
        true => ". A reference in this card names this one, and one in any other the first.",
        false => ", which keeps it.",
    });
    Diagnostic::new(Severity::Warning, message)
        .with_code("label::duplicate".to_string())
        .with_path(at.to_string())
        .with_arg("label", label.into())
        .with_hint("Give this one a label of its own.".to_string())
}

fn dropped_field(at: &DocPath, dropped: &crate::bibliography::DroppedField) -> Diagnostic {
    let crate::bibliography::DroppedField {
        line,
        key,
        field,
        reason,
    } = dropped;
    Diagnostic::new(
        Severity::Warning,
        format!("The `{field}` of entry `{key}` (line {line}) is left out: {reason}."),
    )
    .with_code("bibliography::invalid_field".to_string())
    .with_path(at.to_string())
    .with_arg("line", (*line).into())
    .with_arg("key", key.as_str().into())
    .with_arg("field", field.as_str().into())
    .with_hint("Correct the field, or remove it.".to_string())
}

fn dropped_entry(at: &DocPath, entry: &crate::bibliography::DroppedEntry) -> Diagnostic {
    let line = entry.line;
    let named = entry
        .key
        .as_ref()
        .map_or("An entry".to_string(), |k| format!("Entry `{k}`"));
    let (code, message, hint) = match &entry.reason {
        DropReason::Duplicate => (
            "bibliography::duplicate_key",
            format!("{named} (line {line}) is left out: an entry above has the same key."),
            "Remove one of the two, or give it another key.",
        ),
        DropReason::Invalid(why) => (
            "bibliography::invalid_entry",
            format!("{named} (line {line}) is left out: {why}."),
            "Correct the entry: `@type{key, field = {value}, …}`.",
        ),
    };
    let mut diag = Diagnostic::new(Severity::Warning, message)
        .with_code(code.to_string())
        .with_path(at.to_string())
        .with_arg("line", line.into())
        .with_hint(hint.to_string());
    if let Some(key) = &entry.key {
        diag = diag.with_arg("key", key.as_str().into());
    }
    diag
}

#[cfg(test)]
mod tests {
    use super::*;
    use quillmark_core::document::Document;
    use quillmark_core::quill::{CalendarDate, Quill};

    fn quill() -> Quill {
        let schema = "schema:\n  document:\n    body: {}\n    fields:\n      title: { type: richtext }\n    bibliography:\n";
        crate::test_support::quill(schema, "", &[])
    }

    fn read(quill: &Quill, md: &str) -> Vec<Diagnostic> {
        let doc = Document::parse(md).expect("parse").document;
        let today = CalendarDate::new(2026, 1, 1).unwrap();
        let data = quill.config().compile_data(&doc, today).expect("compile");
        DocIndex::read(quill.config(), &data).1
    }

    /// Each warning a document of `body` and the bibliography `references` draws, as its code,
    /// path and the key or label it names.
    fn warnings(references: &str, body: &str) -> Vec<(String, String, String)> {
        let quill = quill();
        let indented: String = references.lines().map(|l| format!("  {l}\n")).collect();
        let md = format!(
            "~~~\n$quill: t@0.1\ntitle: On @fig:a\n$bibliography: |\n{indented}~~~\n\n{body}"
        );
        read(&quill, &md)
            .into_iter()
            .map(|d| {
                let named = ["key", "label"]
                    .iter()
                    .find_map(|a| d.args.get(*a)?.as_str());
                let named = named.unwrap_or_default().to_string();
                (
                    d.code.unwrap_or_default(),
                    d.path.unwrap_or_default(),
                    named,
                )
            })
            .collect()
    }

    fn at(code: &str, path: &str, named: &str) -> (String, String, String) {
        (code.into(), path.into(), named.into())
    }

    const FIGURE: &str = "```\na\n```\n\n: A {#fig:a}\n";

    #[test]
    fn a_reference_that_names_a_label_or_an_entry_draws_nothing() {
        let body = format!("{FIGURE}\nSee @fig:a and [@smith, p. 2].");
        assert_eq!(warnings("@book{smith, title={A}}", &body), vec![]);
    }

    #[test]
    fn each_mistake_warns_at_its_field() {
        let body =
            format!("{FIGURE}\n## One {{#fig:a}}\n\n$$x$$ {{#dup}}\n\n[@none; @none], [@dup]");
        let references =
            "@book{dup, title={A}, year={soon}}\n@book{dup, title={B}}\n@book{bad, title={A}";
        assert_eq!(
            warnings(references, &body),
            vec![
                at(
                    "bibliography::duplicate_key",
                    "document.bibliography",
                    "dup"
                ),
                at(
                    "bibliography::invalid_entry",
                    "document.bibliography",
                    "bad"
                ),
                at(
                    "bibliography::invalid_field",
                    "document.bibliography",
                    "dup"
                ),
                at("label::duplicate", "document.body", "fig:a"),
                at("ref::unresolved", "document.body", "none"),
                at("ref::ambiguous", "document.body", "dup"),
            ]
        );
    }

    #[test]
    fn a_labelled_figure_with_no_caption_warns() {
        let body = "```\na\n```\n\n: {#fig:a}\n\n```\nb\n```\n\n: {placement=top}\n\n@fig:a";
        assert_eq!(
            warnings("", body),
            vec![at("caption::missing", "document.body", "fig:a")]
        );
    }

    #[test]
    fn text_that_spells_a_reference_or_a_label_warns() {
        let body = format!(
            "{FIGURE}\n@smith says [@smith and @jones], `@smith` \\@fig:a, a@smith @nobody\n\nx {{#sec:x}} {{#1}}\n\n![s](a.png)\n: Tight."
        );
        assert_eq!(
            warnings("@book{smith, title={A}}", &body),
            vec![
                at("caption::unread", "document.body", ""),
                at("ref::unread", "document.body", "smith"),
                at("label::unread", "document.body", "sec:x"),
            ]
        );
    }
}
