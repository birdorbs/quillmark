//! The document's labels and bibliography keys, read once across every field,
//! body and card, and what each reference names among them.

use std::collections::{HashMap, HashSet};

use quillmark_content::attrs::{Reference, has_prefix, is_ref_key, math_label};
use quillmark_content::model::{
    BlockKind, Codec, Container, ContainerKind, Content, ISLAND_SLOT, Island, IslandType, MarkKind,
};

use super::bibliography::{Bibliography, DropReason};
use super::{FieldSchema, FieldType, QuillConfig};
use crate::error::{Diagnostic, Severity};
use crate::path::DocPath;

/// What the plate JSON of one render holds for a reference to name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocIndex {
    labels: HashMap<String, Labelled>,
    /// Each entry's key, to its field's place in `bibliographies`.
    keys: HashMap<String, usize>,
    bibliographies: Vec<(DocPath, String)>,
}

/// The first thing in document order a label sits on.
#[derive(Debug, Clone, PartialEq)]
pub struct Labelled {
    /// The content field holding it.
    pub at: DocPath,
    /// Whether it takes a number for a reference to print. A heading always
    /// reads as numbered here: a reference to an unnumbered one prints its
    /// title.
    pub numbered: bool,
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
        match (self.labels.contains_key(key), self.keys.contains_key(key)) {
            (true, _) => Named::Label,
            (false, true) => Named::Entry,
            (false, false) => Named::Nothing,
        }
    }

    /// Each `bibliography` field holding an entry that reads, with the source
    /// of those entries.
    pub fn bibliographies(&self) -> &[(DocPath, String)] {
        &self.bibliographies
    }

    pub fn label(&self, label: &str) -> Option<&Labelled> {
        self.labels.get(label)
    }

    /// The place in [`bibliographies`](Self::bibliographies) of the first field
    /// holding an entry under `key`.
    pub fn entry(&self, key: &str) -> Option<usize> {
        self.keys.get(key).copied()
    }
}

impl QuillConfig {
    /// Index the plate JSON `data`, with a warning for each label and entry a
    /// second one repeats, each entry and field that does not read, each
    /// reference that names nothing, two things, or something with no number,
    /// and each text that spells a label or a reference and is neither.
    pub fn index_plate(&self, data: &serde_json::Value) -> (DocIndex, Vec<Diagnostic>) {
        let mut index = DocIndex::default();
        let mut diags = Vec::new();
        self.each_plate_bibliography(data, &mut |at, source| {
            let read = Bibliography::read(source);
            diags.extend(read.dropped.iter().map(|d| dropped_entry(at, d)));
            diags.extend(read.fields.iter().map(|f| dropped_field(at, f)));
            if read.keys.is_empty() {
                return;
            }
            let place = index.bibliographies.len();
            for key in read.keys {
                if let Some(&first) = index.keys.get(&key) {
                    diags.push(shared_key(at, &key, &index.bibliographies[first].0));
                } else {
                    index.keys.insert(key, place);
                }
            }
            index.bibliographies.push((at.clone(), read.source));
        });
        let mut refs: Vec<(DocPath, String)> = Vec::new();
        self.each_plate_content(data, &mut |at, content| {
            each_label(
                content,
                &mut |label, numbered| match index.labels.get(label) {
                    Some(first) => diags.push(duplicate_label(at, label, &first.at)),
                    None => {
                        let at = at.clone();
                        index
                            .labels
                            .insert(label.to_string(), Labelled { at, numbered });
                    }
                },
            );
            let from = refs.len();
            each_key(content, &mut |key| {
                if !refs[from..].iter().any(|(_, k)| k == key) {
                    refs.push((at.clone(), key.to_string()));
                }
            });
        });
        // In a document that sets up nothing to refer to, a key in brackets is
        // as likely a handle, and prints as typed either way.
        let refers = !index.labels.is_empty() || self.declares_bibliography();
        for (at, key) in &refs {
            let found = index.labels.get(key);
            let (code, message, hint) = match found {
                None if index.keys.contains_key(key) || !(refers || has_prefix(key)) => continue,
                None => (
                    "ref::unresolved",
                    format!(
                        "`{key}` names no label and no bibliography entry, so the reference prints as typed"
                    ),
                    "Correct the key, or add the label or the entry it names.",
                ),
                Some(_) if index.keys.contains_key(key) => (
                    "ref::ambiguous",
                    format!(
                        "`{key}` names both a label and a bibliography entry, and the label is used"
                    ),
                    "Rename the label or the entry's key.",
                ),
                Some(on) if !on.numbered => (
                    "ref::unnumbered",
                    format!(
                        "`{key}` names something with no number, so the reference prints as typed"
                    ),
                    "Number what it names, or write the reference out.",
                ),
                Some(_) => continue,
            };
            diags.push(
                Diagnostic::new(Severity::Warning, message)
                    .with_code(code.to_string())
                    .with_path(at.to_string())
                    .with_arg("key", key.as_str().into())
                    .with_hint(hint.to_string()),
            );
        }
        self.each_plate_content(data, &mut |at, content| {
            each_unread(content, &index, &mut |unread| {
                diags.push(unread_diagnostic(at, unread));
            });
        });
        (index, diags)
    }

    fn declares_bibliography(&self) -> bool {
        fn holds(field: &FieldSchema) -> bool {
            let variants = field.variants.iter().flat_map(|v| v.values());
            matches!(field.r#type, FieldType::Bibliography)
                || field.items.as_deref().is_some_and(holds)
                || (field.properties.iter().flat_map(|p| p.values())).any(|f| holds(f))
                || variants
                    .flat_map(|fields| fields.values())
                    .any(|f| holds(f))
        }
        std::iter::once(&self.main)
            .chain(&self.card_kinds)
            .any(|card| card.fields.values().any(holds))
    }

    /// Call `each` on every non-blank `bibliography` value of the plate JSON
    /// `data`, at its path.
    fn each_plate_bibliography(
        &self,
        data: &serde_json::Value,
        each: &mut dyn FnMut(&DocPath, &str),
    ) {
        self.each_plate_card(data, &mut |schema, obj, path| {
            for (key, value) in obj {
                if let Some(field) = schema.fields.get(key.as_str()) {
                    each_source(field, value, &path.field(key), each);
                }
            }
        });
    }
}

fn each_source(
    field: &FieldSchema,
    value: &serde_json::Value,
    path: &DocPath,
    each: &mut dyn FnMut(&DocPath, &str),
) {
    match field.r#type {
        FieldType::Bibliography => {
            if let Some(source) = value.as_str().filter(|s| !s.trim().is_empty()) {
                each(path, source);
            }
        }
        _ if field.r#type.is_leaf() => {}
        _ => field.each_child(value, path, &mut |child, v, at| {
            each_source(child, v, at, each)
        }),
    }
}

/// The figures and statements of `content` that hold a caption with text in it.
fn captioned(content: &Content) -> HashSet<&str> {
    let lines = content.blocks.iter().zip(content.text.split('\n'));
    lines
        .filter(|(block, text)| block.kind == BlockKind::Caption && !text.trim().is_empty())
        .filter_map(|(block, _)| block.path.last().map(String::as_str))
        .collect()
}

/// Call `each` on every label of `content` in the order its text runs, a
/// container's ahead of what it holds, with whether what it sits on takes a
/// number.
fn each_label(content: &Content, each: &mut dyn FnMut(&str, bool)) {
    let kinds: HashMap<&str, &Container> = content
        .containers
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();
    let captioned = captioned(content);
    let mut met: HashSet<&str> = HashSet::new();
    let mut islands = content.islands.iter();
    for (block, text) in content.blocks.iter().zip(content.text.split('\n')) {
        // The numbered figures directly around: a part is numbered under one,
        // and nothing under a part is.
        let mut above = 0;
        for id in &block.path {
            let Some(container) = kinds.get(id.as_str()) else {
                continue;
            };
            let (label, numbered) = match &container.kind {
                ContainerKind::Figure(f) => (&f.label, above < 2),
                ContainerKind::Statement(s) => (&s.label, !s.unnumbered && s.kind != "proof"),
                _ => (&None, true),
            };
            if met.insert(id)
                && let Some(label) = label
            {
                each(label, numbered);
            }
            above = match &container.kind {
                ContainerKind::Figure(f) => {
                    above + usize::from(f.label.is_some() || captioned.contains(id.as_str()))
                }
                _ => 0,
            };
        }
        if let BlockKind::Heading {
            label: Some(label), ..
        } = &block.kind
        {
            each(label, true);
        }
        for island in islands.by_ref().take(text.matches(ISLAND_SLOT).count()) {
            if island.island_type == IslandType::Math
                && let Some(label) = math_label(&island.props)
            {
                each(label, true);
            }
            for slot in island.slots.values() {
                each_label(slot, each);
            }
        }
    }
}

/// Text that spells a label or a reference and was read as neither.
#[derive(Debug, PartialEq)]
enum Unread {
    /// `@key`, whose key names something, and whether that is an entry.
    Key(String, bool),
    /// `{#label …}`.
    Label(String),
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
        .filter(|key| is_ref_key(key))
        .find_map(|key| match index.names(key) {
            Named::Nothing => None,
            named => Some(Unread::Key(key.to_string(), named == Named::Entry)),
        })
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
        Unread::Key(key, entry) => {
            let hint = if entry {
                format!(
                    "Write `[@{key}]`, `[@{key}, p. 7]` with a comma before the page, or `@{{{key}}}` in a \
                     sentence. Several take semicolons: `[@{key}; @other]`."
                )
            } else {
                format!("Write `[@{key}]`.")
            };
            let message = format!("`@{key}` is text here, not a reference to `{key}`");
            ("ref::unread", "key", key, message, hint)
        }
        Unread::Label(label) => {
            let message = format!("`{{#{label}}}` is text here, not a label");
            let hint = "A label is letters and digits with a single `:`, `-`, `_` or `.` between them. It ends a \
                        heading, a display equation's line or a figure's `: ` caption line, after a space, beside \
                        only what that place takes."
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
                reference.items.iter().for_each(|item| each(&item.key));
            }
            for slot in island.slots.values() {
                held(&slot.islands, each);
            }
        }
    }
    held(&content.islands, each);
}

fn duplicate_label(at: &DocPath, label: &str, first: &DocPath) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        format!(
            "the label `{label}` is already on something earlier, in `{first}`, which keeps it"
        ),
    )
    .with_code("label::duplicate".to_string())
    .with_path(at.to_string())
    .with_arg("label", label.into())
    .with_hint("Give this one a label of its own.".to_string())
}

fn shared_key(at: &DocPath, key: &str, first: &DocPath) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        format!("the entry `{key}` repeats a key `{first}` holds, whose entry is cited"),
    )
    .with_code("bibliography::duplicate_key".to_string())
    .with_path(at.to_string())
    .with_arg("key", key.into())
    .with_hint("Remove one of the two, or give it another key.".to_string())
}

fn dropped_field(at: &DocPath, dropped: &super::bibliography::DroppedField) -> Diagnostic {
    let super::bibliography::DroppedField {
        line,
        key,
        field,
        reason,
    } = dropped;
    Diagnostic::new(
        Severity::Warning,
        format!(
            "the `{field}` of the entry `{key}` on line {line} does not read ({reason}), so it is left out"
        ),
    )
    .with_code("bibliography::invalid_field".to_string())
    .with_path(at.to_string())
    .with_arg("line", (*line).into())
    .with_arg("key", key.as_str().into())
    .with_arg("field", field.as_str().into())
    .with_hint("Correct the field, or remove it.".to_string())
}

fn dropped_entry(at: &DocPath, entry: &super::bibliography::DroppedEntry) -> Diagnostic {
    let line = entry.line;
    let named = entry
        .key
        .as_ref()
        .map_or("an entry".to_string(), |k| format!("the entry `{k}`"));
    let (code, message, hint) = match &entry.reason {
        DropReason::Duplicate => (
            "bibliography::duplicate_key",
            format!("{named} on line {line} repeats a key an entry above holds, so it is left out"),
            "Remove one of the two, or give it another key.",
        ),
        DropReason::Invalid(why) => (
            "bibliography::invalid_entry",
            format!("{named} on line {line} does not read as BibTeX ({why}), so it is left out"),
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
    use crate::document::Document;
    use crate::quill::{FileTreeNode, Quill};

    fn quill() -> Quill {
        let yaml = "quill:\n  name: paper\n  version: 0.1.0\n  backend: typst\n  description: x\n\nschema:\n  main:\n    body: {}\n    fields:\n      title: { type: richtext }\n      references: { type: bibliography }\n";
        load(yaml)
    }

    fn load(yaml: &str) -> Quill {
        let mut tree = FileTreeNode::Directory {
            files: Default::default(),
        };
        let file = |s: &str| FileTreeNode::File {
            contents: s.as_bytes().to_vec(),
        };
        tree.insert("Quill.yaml", file(yaml)).unwrap();
        tree.insert("plate.typ", file("")).unwrap();
        Quill::from_tree(tree).unwrap()
    }

    /// Each warning a document of `body` and `references` draws, as its code,
    /// path and the key or label it names.
    fn warnings(references: &str, body: &str) -> Vec<(String, String, String)> {
        let quill = quill();
        let indented: String = references.lines().map(|l| format!("  {l}\n")).collect();
        let md = format!(
            "~~~\n$quill: paper@0.1\ntitle: On @fig:a\nreferences: |\n{indented}~~~\n\n{body}"
        );
        let doc = Document::parse(&md).expect("parse").document;
        quill
            .validate(&doc)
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
    fn a_label_in_a_cell_or_a_note_is_a_label() {
        let body = "| a |\n| --- |\n| $$x$$ {#eq:c} |\n\nBy @eq:c, @eq:n.[^1] @fig:a\n\n[^1]: $$y$$ {#eq:n}";
        let body = format!("{FIGURE}\n{body}");
        assert_eq!(warnings("", &body), vec![]);
    }

    #[test]
    fn each_mistake_warns_at_its_field() {
        let body = format!(
            "{FIGURE}\n## One {{#fig:a}}\n\n## Two {{#sec:u .unnumbered}}\n\n<qm-statement kind=\"proof\" label=\"prf\">\n\nx\n\n</qm-statement>\n\n$$x$$ {{#dup}}\n\n[@none; @none], @sec:u, [@prf], [@dup]"
        );
        let references =
            "@book{dup, title={A}, year={soon}}\n@book{dup, title={B}}\n@book{bad, title={A}";
        assert_eq!(
            warnings(references, &body),
            vec![
                at("bibliography::duplicate_key", "main.references", "dup"),
                at("bibliography::invalid_entry", "main.references", "bad"),
                at("bibliography::invalid_field", "main.references", "dup"),
                at("label::duplicate", "main.body", "fig:a"),
                at("ref::unresolved", "main.body", "none"),
                at("ref::unnumbered", "main.body", "prf"),
                at("ref::ambiguous", "main.body", "dup"),
            ]
        );
    }

    #[test]
    fn text_that_spells_a_reference_or_a_label_warns() {
        let body = format!(
            "{FIGURE}\n@smith says [@smith and @jones], `@smith` \\@fig:a, a@smith @nobody\n\nx {{#sec:x}} {{#1}}"
        );
        assert_eq!(
            warnings("@book{smith, title={A}}", &body),
            vec![
                at("ref::unread", "main.body", "smith"),
                at("ref::unread", "main.body", "fig:a"),
                at("label::unread", "main.body", "sec:x"),
            ]
        );
    }

    #[test]
    fn a_handle_warns_only_where_the_document_has_something_to_refer_to() {
        let yaml = "quill:\n  name: memo\n  version: 0.1.0\n  backend: typst\n  description: x\n\nschema:\n  main:\n    body: {}\n    fields: {}\n";
        let quill = load(yaml);
        let codes = |body: &str| -> Vec<String> {
            let doc = Document::parse(&format!("~~~\n$quill: memo@0.1\n~~~\n\n{body}"));
            let found = quill.validate(&doc.expect("parse").document);
            found.into_iter().filter_map(|d| d.code).collect()
        };
        assert_eq!(codes("Thanks [@handle]."), Vec::<String>::new());
        assert_eq!(codes("See @fig:x."), ["ref::unresolved"]);
        assert_eq!(codes("# A {#a}\n\nThanks [@handle]."), ["ref::unresolved"]);
    }
}
