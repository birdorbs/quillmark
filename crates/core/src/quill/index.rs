//! The document's labels and bibliography keys, read once across every field,
//! body and card, and what each reference names among them.

use std::collections::{HashMap, HashSet};

use quillmark_content::attrs::{Reference, math_label};
use quillmark_content::model::{
    BlockKind, Container, ContainerKind, Content, ISLAND_SLOT, Island, IslandType,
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
    /// second one repeats, each entry that does not read, and each reference
    /// that names nothing, two things, or something with no number.
    pub fn index_plate(&self, data: &serde_json::Value) -> (DocIndex, Vec<Diagnostic>) {
        let mut index = DocIndex::default();
        let mut diags = Vec::new();
        self.each_plate_bibliography(data, &mut |at, source| {
            let read = Bibliography::read(source);
            diags.extend(read.dropped.iter().map(|d| dropped_entry(at, d)));
            if read.keys.is_empty() {
                return;
            }
            let place = index.bibliographies.len();
            for key in read.keys {
                index.keys.entry(key).or_insert(place);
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
        for (at, key) in &refs {
            let found = index.labels.get(key);
            let (code, message, hint) = match found {
                None if index.keys.contains_key(key) => continue,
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
        (index, diags)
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

/// Call `each` on every label of `content` in the order its text runs, a
/// container's ahead of what it holds, with whether what it sits on takes a
/// number.
fn each_label(content: &Content, each: &mut dyn FnMut(&str, bool)) {
    let kinds: HashMap<&str, &Container> = content
        .containers
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();
    let mut met: HashSet<&str> = HashSet::new();
    let mut islands = content.islands.iter();
    for (block, text) in content.blocks.iter().zip(content.text.split('\n')) {
        let mut outer: Option<&ContainerKind> = None;
        // A subfigure is numbered under its figure, so it is numbered where
        // that is, and one level down only.
        let mut above = true;
        for id in &block.path {
            let Some(container) = kinds.get(id.as_str()) else {
                continue;
            };
            let inside = matches!(outer, Some(ContainerKind::Figure(_)));
            let (label, numbered) = match &container.kind {
                ContainerKind::Figure(f) => (&f.label, !f.unnumbered && (above || !inside)),
                ContainerKind::Statement(s) => (&s.label, !s.unnumbered && s.kind != "proof"),
                _ => (&None, true),
            };
            if let Some(label) = label
                && !met.contains(id.as_str())
            {
                each(label, numbered);
            }
            met.insert(id);
            if matches!(container.kind, ContainerKind::Figure(_)) {
                above = numbered && !inside;
            }
            outer = Some(&container.kind);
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
        }
    }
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
    fn each_mistake_warns_at_its_field() {
        let body = format!(
            "{FIGURE}\n## One {{#fig:a}}\n\n## Two {{#sec:u .unnumbered}}\n\n```\nb\n```\n\n: B {{#fig:b .unnumbered}}\n\n$$x$$ {{#dup}}\n\n[@none; @none], @sec:u, @fig:b, [@dup]"
        );
        let references = "@book{dup, title={A}}\n@book{dup, title={B}}\n@book{bad, title={A}";
        assert_eq!(
            warnings(references, &body),
            vec![
                at("bibliography::duplicate_key", "main.references", "dup"),
                at("bibliography::invalid_entry", "main.references", "bad"),
                at("label::duplicate", "main.body", "fig:a"),
                at("ref::unresolved", "main.body", "none"),
                at("ref::unnumbered", "main.body", "fig:b"),
                at("ref::ambiguous", "main.body", "dup"),
            ]
        );
    }
}
