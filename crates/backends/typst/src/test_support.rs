//! Quills built from literals and compiled below the session, for this crate's
//! unit tests.

use std::collections::HashMap;

use quillmark_core::error::Diagnostic;
use quillmark_core::quill::{FileTreeNode, Quill, SchemaCodec, build_transform_schema};
use typst_layout::PagedDocument;

use crate::overlay::FieldWindow;
use crate::world::QuillWorld;
use crate::{FontLibrary, SchemaMeta};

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

/// The shape the seam carries for a richtext field.
pub(crate) fn content(markdown: &str) -> serde_json::Value {
    let imported = quillmark_content::markdown::from_markdown(markdown).expect("import");
    imported.content.to_value()
}

pub(crate) struct Compiled {
    pub world: QuillWorld,
    pub windows: Vec<FieldWindow>,
    pub document: PagedDocument,
    pub warnings: Vec<Diagnostic>,
}

pub(crate) fn compile(quill: &Quill, data: &serde_json::Value, library: FontLibrary) -> Compiled {
    let plate = crate::read_plate(quill).expect("plate");
    let schema = build_transform_schema(quill.config(), SchemaCodec::Content);
    let meta = SchemaMeta::from_schema_json(schema.as_json());
    let mut world = QuillWorld::new(quill, &plate, &library).expect("world");
    let windows = world.inject_helper_package(data, &meta).expect("inject");
    let (document, warnings) = crate::compile::compile_document(&world).expect("compile");
    Compiled {
        world,
        windows,
        document,
        warnings,
    }
}
