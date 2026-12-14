//! # quillmark-docx: the Typst-free Word writer
//!
//! A typed Word document ([`model::Document`]) and its writer, [`write_docx`],
//! which serializes it to a `.docx` package. The model makes the structural
//! rules of WordprocessingML hold by its types: every section, cell, header,
//! footer and text box ends in a paragraph, and each property struct is
//! written in schema order. [`model::Document::validate`] checks the rules
//! the types do not hold, and [`write_docx`] asserts it in a debug build.
//! The bytes are a function of the model alone: the
//! zip carries fixed timestamps and a fixed part order, and every id is
//! counted in writing order.
//!
//! [`layout::LayoutDoc`] is the engine-free laid-out document a backend's
//! reader fills, and [`lower::lower`] turns it into the model, with notices
//! for what the Word file carries less of, each of a [`notice::Code`].
//!
//! With the `typst` feature, [`from_typst::export`] turns a compiled Typst
//! document into `.docx` bytes; without it, this crate depends on no Typst.
//! It depends on no Quillmark crate either way.
//!
//! Its Rust API is Quillmark's internal interface between the Typst backend
//! and the writer, published only because `quillmark-typst` depends on it:
//! [`layout`], [`model`], [`lower`] and [`notice`] change in any release,
//! with no semver promise and no migration guide. The diagnostic codes a
//! [`notice::Code`] names are the contract, as every diagnostic code is.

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
