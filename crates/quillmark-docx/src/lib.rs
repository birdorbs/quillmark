//! # quillmark-docx: Typst to Word
//!
//! A compiled Typst document goes in, and a `.docx` that Word edits as its
//! own comes out. The crate depends on no Quillmark crate.
//!
//! [`from_typst::export`] takes the `World` a document was compiled from and
//! the compiled document, and returns the `.docx` bytes with a
//! [`notice::Notice`] for each thing the Word file carries less of:
//!
//! ```
//! # #[cfg(feature = "typst")]
//! fn word(world: &dyn typst::World) -> Option<Vec<u8>> {
//!     use quillmark_docx::{Options, from_typst::export};
//!
//!     let live = typst::compile::<typst_layout::PagedDocument>(world).output.ok()?;
//!     let exported = export(&live, world, &Options::default());
//!     for notice in &exported.notices {
//!         eprintln!("{} ({})", notice.message, notice.code);
//!     }
//!     Some(exported.docx)
//! }
//! ```
//!
//! The `qmdocx` command, in the `quillmark-docx-cli` crate, is a whole
//! program around that call: a `World` over a directory, and a `.typ` file
//! written as a `.docx`.
//!
//! ## Hints
//!
//! Word structure comes from the tags Typst leaves in its frames. Where Typst
//! tags nothing, as for a list a template draws itself, a document says so
//! with a hint: a function of [`from_typst::HINTS_TYP`], a Typst module the
//! caller's `World` serves under a path of its choosing. A hint emits only
//! labelled metadata, so the document's ink does not change.
//!
//! | Hint | Around | Word gets |
//! | --- | --- | --- |
//! | `list(levels, body, name: none)` | one list; `levels` holds per level `format`, `prefix`, `suffix`, `underline`, `visible`, `indent` | a multilevel numbering, and one paragraph style per level named from `name` |
//! | `label(level, body)` | a printed number and the space after it, at `level` from 1 | the paragraph numbered live |
//! | `role(name, body, next: none)` | paragraphs | a paragraph style of that name, followed by the style `next` |
//! | `tabbed(body)` | a grid | each row as one paragraph of label, tab and text |
//! | `chrome(body)` | a `place` | the placed object in the page header or footer |
//! | `keep()` | nothing; it ends a paragraph | no page break between that paragraph and the one after |
//! | `font(family, alt: none)` | nothing; once per face | `alt` as the face the family's text names |
//!
//! A misspelt hint or argument fails the compile, and a hint the export
//! cannot take raises a notice.
//!
//! A page number needs no hint. A number the source prints from the page
//! counter, as `counter(page).display()` or `here().page()` does, is a
//! `PAGE` field, and `counter(page).final()` beside it the page count. A
//! number reached otherwise takes Typst's own
//! `pdf.artifact(kind: "page-number")`, or is a field where it stands alone
//! or where other pages print the same text around their own numbers.
//!
//! ## What carries over
//!
//! The Word file holds the document's text, and its structure as Word's
//! own:
//!
//! - paragraphs with their indents, spacing and alignment, headings in
//!   heading styles, and lists Word counts;
//! - tables, with header rows and the rows Typst keeps whole;
//! - links, cross-references as links to bookmarks, and footnotes;
//! - headers and footers, page numbers as `PAGE` fields, and a Word section
//!   where the page size, margins or numbering change;
//! - `columns` as a section set in columns, and an `outline` as a table of
//!   contents Word can update;
//! - equations in Word's equation editor;
//! - fonts, each named as its metric-compatible Word face where it has one
//!   and embedded otherwise.
//!
//! Word decides where its own lines and pages break, so a page that is full
//! in the PDF can spill onto the next. Placed content, a `place` or a drawn
//! shape, is a text box or shape anchored to the page and does not move with
//! the text around it. Chinese, Japanese and Korean text is set in a face
//! Word picks.
//!
//! What Word can hold only as a picture or as frozen text, or not at all,
//! comes back as a [`notice::Notice`], and [`notice::Code`] lists each kind.
//!
//! ## Versions
//!
//! The contract is [`from_typst::export`], [`Options`], [`Export`],
//! [`notice::Notice`], the diagnostic code each
//! [`notice::Code`] names, and the hints of [`from_typst::HINTS_TYP`]. A
//! break to one is a major release.
//!
//! The crate builds against one Typst minor, the one its manifest names, and
//! a caller compiles with the same. A release that moves to the next Typst
//! minor is a major release.
//!
//! Every other public item is hidden from these docs. It is the interface
//! between the Typst reader and the Word writer, serves Quillmark's Typst
//! backend, and changes in a minor release.
//!
//! ## Without Typst
//!
//! With `default-features = false` the crate depends on no Typst and holds
//! no reader: the Word writer, outside the contract, and the [`Options`],
//! [`Export`] and [`notice`] types every reader shares.

mod font;
#[cfg(feature = "typst")]
pub mod from_typst;
#[doc(hidden)]
pub mod layout;
#[doc(hidden)]
pub mod link;
#[doc(hidden)]
pub mod lower;
#[doc(hidden)]
pub mod math;
#[doc(hidden)]
pub mod model;
pub mod notice;
#[doc(hidden)]
pub mod validate;
mod write;

#[doc(hidden)]
pub use write::write_docx;

use notice::Notice;

/// What an export takes besides the document, as `from_typst::export`
/// does. More fields may follow, so build one from [`Options::default`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Options {
    /// The Word file's title, in place of the one the document sets.
    pub title: Option<String>,
    /// The longest side, in pixels, of a picture the reader draws of content
    /// Word has no construct for. 16,384 by default.
    pub max_raster_side: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            title: None,
            max_raster_side: 16_384,
        }
    }
}

/// What an export returns, as `from_typst::export` does. More fields may
/// follow.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Export {
    /// The Word file.
    pub docx: Vec<u8>,
    /// What the Word file carries less of than the document, in the order
    /// the export raises it.
    pub notices: Vec<Notice>,
}
