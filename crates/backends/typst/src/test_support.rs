//! Quills built from literals and compiled below the session, for this crate's
//! unit tests.

use std::collections::HashMap;

use quillmark_core::error::Diagnostic;
use quillmark_core::plate::Plate;
use quillmark_core::quill::{CalendarDate, FileTreeNode, Quill};
use typst_layout::PagedDocument;

use crate::FontLibrary;
use crate::overlay::FieldWindow;
use crate::world::QuillWorld;

/// A quill of `plate.typ` and `files`, each under its `/`-joined tree path,
/// declaring `schema` (its `schema:` block).
pub(crate) fn quill(schema: &str, plate: &str, files: &[(&str, &[u8])]) -> Quill {
    let yaml = format!(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n{schema}"
    );
    let own = [
        ("Quill.yaml", yaml.as_bytes()),
        ("plate.typ", plate.as_bytes()),
    ];
    let mut root = FileTreeNode::Directory {
        files: HashMap::new(),
    };
    for (path, contents) in own.iter().chain(files) {
        let contents = contents.to_vec();
        root.insert(path, FileTreeNode::File { contents })
            .expect("insert quill file");
    }
    Quill::from_tree(root).expect("load quill")
}

/// A schema of one block richtext field, `prose`.
pub(crate) const PROSE: &str =
    "schema:\n  document:\n    fields:\n      prose: { type: richtext, shape: blocks }\n";

#[path = "../tests/common/document.rs"]
mod document;
pub(crate) use document::document;

/// The Content-JSON a document stores for a richtext field.
pub(crate) fn content(markdown: &str) -> serde_json::Value {
    let imported = quillmark_content::markdown::from_markdown(markdown).expect("import");
    imported.content.to_value()
}

/// The plate of [`document`].
pub(crate) fn plate<'q>(quill: &'q Quill, data: &serde_json::Value) -> Plate<'q> {
    let today = CalendarDate::new(2026, 3, 14).expect("a calendar day");
    let doc = document(quill, data);
    quill.plate(&doc, today).expect("plate")
}

pub(crate) struct Compiled {
    pub world: QuillWorld,
    pub windows: Vec<FieldWindow>,
    pub document: PagedDocument,
    pub warnings: Vec<Diagnostic>,
}

pub(crate) fn compile(quill: &Quill, data: &serde_json::Value, library: FontLibrary) -> Compiled {
    let source = crate::read_plate(quill).expect("plate source");
    let mut world = QuillWorld::new(quill, &source, &library).expect("world");
    let plate = plate(quill, data);
    let windows = world.inject_helper_package(&plate).expect("inject");
    let (document, warnings) = crate::compile::compile_document(&world).expect("compile");
    Compiled {
        world,
        windows,
        document,
        warnings,
    }
}
