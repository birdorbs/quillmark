//! # quillmark-docx: Typst to Word
//!
//! A Word writer for a laid-out document, with a reader for Typst behind the
//! `typst` feature. It depends on no Quillmark crate, and without the feature
//! on no Typst.
//!
//! ## From a compiled Typst document
//!
//! With the `typst` feature, `from_typst::export` takes the `World` a
//! document was compiled from and the compiled document, and returns the
//! `.docx` bytes with a notice for each thing the Word file carries less of:
//!
//! ```
//! # #[cfg(feature = "typst")]
//! fn word(world: &dyn typst::World) -> Option<Vec<u8>> {
//!     use quillmark_docx::from_typst::{Options, export};
//!
//!     let live = typst::compile::<typst_layout::PagedDocument>(world).output.ok()?;
//!     let (docx, notices) = export(&live, world, &Options::default());
//!     for notice in &notices {
//!         eprintln!("{} ({})", notice.message, notice.code);
//!     }
//!     Some(docx)
//! }
//! ```
//!
//! Word structure comes from the tags Typst leaves in its frames. Where Typst
//! tags nothing, a document says it with the functions of
//! `from_typst::HINTS_TYP`, a Typst module the caller's `World` serves under
//! a path of its choosing.
//!
//! ## The writer
//!
//! [`layout::LayoutDoc`] is the engine-free laid-out document a reader fills,
//! and [`lower::lower`] turns it into the typed Word document
//! [`model::Document`], with notices for what the Word file carries less of,
//! each of a [`notice::Code`]. [`write_docx`] serializes the model to a
//! `.docx` package. The model makes the structural rules of WordprocessingML
//! hold by its types: every section, cell, header, footer and text box ends
//! in a paragraph, and each property struct is written in schema order.
//! [`model::Document::validate`] checks the rules the types do not hold, and
//! [`write_docx`] asserts it in a debug build. The bytes are a function of
//! the model alone: the zip carries fixed timestamps and a fixed part order,
//! and every id is counted in writing order.
//!
//! ## What is stable
//!
//! `from_typst::export`, `from_typst::Options`,
//! `from_typst::HINTS_TYP` and the diagnostic codes a [`notice::Code`]
//! names are the contract, and a break to one is recorded in Quillmark's
//! migration guides. The `typst` feature builds against one Typst minor, the
//! one this crate's manifest names, and a caller compiles with the same.
//!
//! [`layout`], [`model`], [`lower`] and the rest of [`notice`] are the
//! interface between a reader and the writer. They change in any release,
//! with no semver promise and no migration guide.

mod font;
#[cfg(feature = "typst")]
pub mod from_typst;
pub mod layout;
pub mod link;
pub mod lower;
pub mod math;
pub mod model;
pub mod notice;
pub mod validate;
mod write;

pub use write::write_docx;
