//! # Quillmark
//!
//! Quillmark fills a document template, a quill, with your data and renders
//! it to PDF, Word, PNG or SVG.
//!
//! Guides, the quill reference and the CLI live at
//! [quillmark.dev](https://quillmark.dev/).
//!
//! `Quill::parse` reads Markdown and conforms it to the quill's schema.
//!
//! ```no_run
//! use quillmark::{quill_from_path, CalendarDate, Engine, OutputFormat, RenderOptions};
//!
//! let quill = quill_from_path("path/to/quill").unwrap();
//! let engine = Engine::new();
//! let today = CalendarDate::new(2026, 3, 14).unwrap(); // the host's local date
//!
//! let doc = quill.parse("~~~\n$quill: my_quill\n$kind: main\ntitle: Hello\n~~~\n\n# Hello World").unwrap().document;
//! let result = engine.render(&quill, &doc, today, &RenderOptions::default().with_output_format(OutputFormat::PDF)).unwrap();
//! ```
//!
//! Or no Markdown at all: a blank canvas and the schema-bound writer.
//!
//! ```no_run
//! use quillmark::{quill_from_path, Document};
//!
//! let quill = quill_from_path("path/to/quill").unwrap();
//! let mut doc = Document::new("my_quill".parse().unwrap());
//!
//! let mut writer = quill.writer(&mut doc);
//! writer.set("title", "Hello").unwrap();
//! ```
//!
//! A type these answer that is not named here is in `quillmark-core`, which an
//! app that needs to name one, or a crate that implements a backend, depends on
//! at the same version.

// The surface an application writes against. A name is here because an app
// constructs it, matches on it, or holds it across a function; a type it only
// reads fields off stays in `quillmark-core`, as does what a backend, a binding
// or a schema walker names. Adding a name later breaks nobody and removing one
// is a major release, so a name waits for a use. `tests/facade_surface.rs` is
// such an app.
pub use quillmark_core::{
    attachment::Attachments,
    document::{AnchorSelector, Document, EditError, Receipt, Target},
    error::{Diagnostic, ParseError, RenderError, RenderResult, Severity},
    path::{DocPath, DocSeg},
    quill::{BoundParseError, CalendarDate, FileTreeNode, Quill},
    region::{ContentHit, HitGranularity, RenderedRegion, plate_addr_to_doc_path},
    session::{ChangeSet, LiveSession},
    types::{Artifact, OutputFormat, RenderOptions},
    value::QuillValue,
    writer::TypedWriter,
};

mod check;
mod engine;
mod load;
#[cfg(feature = "typst")]
pub mod typst;

pub use check::QuillCheck;
pub use engine::Engine;
pub use load::{quill_from_path, tree_from_path};

#[cfg(feature = "typst")]
pub use quillmark_typst::typst_version;
