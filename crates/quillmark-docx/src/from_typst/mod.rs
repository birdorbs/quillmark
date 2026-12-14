//! Word export of a compiled Typst document, behind the `typst` feature.
//!
//! [`export`] takes the [`World`] a document was compiled from and the
//! compiled [`PagedDocument`], and returns an [`Export`]: the `.docx` bytes
//! with a [`Notice`] for each thing the Word file carries less of. It compiles the
//! world's sources a second time with probes in the library, show and set
//! rules that record what Typst lays out without tagging it. Their ink must
//! equal the live compile's; when it does not, the live document is read
//! instead, without probes, under `docx::probes_disabled`.
//!
//! [`HINTS_TYP`] is the Typst module a document imports to hint at Word
//! structure Typst does not tag: lists, labels, roles and chrome.
//!
//! [`export`], [`Options`], [`Export`] and [`HINTS_TYP`] are this module's
//! API. Every
//! other public item is hidden from these docs and serves `quillmark-typst`,
//! whose own frame walks and page output share the reader's rules; it
//! changes in any release.

mod ink;
mod probes;
#[doc(hidden)]
pub mod read;
#[doc(hidden)]
pub mod render;
#[doc(hidden)]
pub mod tags;

use typst::Library;
use typst::World;
use typst::diag::{FileResult, SourceResult, Warned};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst_layout::PagedDocument;

use crate::layout::LayoutDoc;
use crate::notice::{Code, Notice};

#[doc(hidden)]
pub use ink::{hash_text_ink, ink_hashes};

/// The hint functions, `#import`ed by a document that marks structure for
/// the Word export. Each emits only labelled metadata, so the document's
/// ink does not change.
pub const HINTS_TYP: &str = include_str!("hints.typ");

/// What [`export`] takes besides the document. More fields may follow, so
/// build one from [`Options::default`].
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

/// What [`export`] returns. More fields may follow.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Export {
    /// The Word file.
    pub docx: Vec<u8>,
    /// What the Word file carries less of than the document, in the order
    /// the export raises it.
    pub notices: Vec<Notice>,
}

/// `inner` with `library` in place of its own.
struct WithLibrary<'a> {
    inner: &'a dyn World,
    library: LazyHash<Library>,
}

impl World for WithLibrary<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.inner.book()
    }
    fn main(&self) -> FileId {
        self.inner.main()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        self.inner.source(id)
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.inner.file(id)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.inner.font(index)
    }
    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.inner.today(offset)
    }
}

/// The compile of `world` with the probes in its library, or `None` when
/// they fail to evaluate.
#[doc(hidden)]
pub fn compile_probed(world: &dyn World) -> Option<Warned<SourceResult<PagedDocument>>> {
    let library = probes::with_probes(world, world.library())?;
    let world = WithLibrary {
        inner: world,
        library: LazyHash::new(library),
    };
    Some(typst::compile::<PagedDocument>(&world))
}

/// The probed compile of `world` when its ink equals `live`'s, else `None`.
#[doc(hidden)]
pub fn probed(live: &PagedDocument, world: &dyn World) -> Option<PagedDocument> {
    compile_probed(world)?
        .output
        .ok()
        .filter(|doc| ink_hashes(doc) == ink_hashes(live))
}

/// The notice that the probes moved the document's ink and were dropped.
#[doc(hidden)]
pub fn probes_disabled() -> Notice {
    let code = Code::ProbesDisabled;
    Notice {
        code: code.as_str().to_string(),
        message: code.message("", 1, &[]),
        hint: code.hint().map(str::to_string),
        count: 1,
        pages: Vec::new(),
    }
}

/// The Layout IR of `live`, read from its probed compile, and whether the
/// probes had to be dropped.
fn layout(live: &PagedDocument, world: &dyn World, options: &Options) -> (LayoutDoc, bool) {
    match probed(live, world) {
        Some(doc) => (read::read(&doc, world, options), false),
        None => (read::read(live, world, options), true),
    }
}

/// `live` as a Word file, with the notices the export raises.
///
/// `world` is the one `live` was compiled from: the export compiles its
/// sources again, so a world whose sources have changed since yields a Word
/// file of the live document with less structure, under
/// `docx::probes_disabled`. The second compile fills Typst's `comemo` cache
/// as any compile does; evicting it is the caller's.
pub fn export(live: &PagedDocument, world: &dyn World, options: &Options) -> Export {
    let (doc, unprobed) = layout(live, world, options);
    let mut notices = Vec::new();
    if unprobed {
        notices.push(probes_disabled());
    }
    let (word, lowered) = crate::lower::lower(&doc);
    notices.extend(lowered);
    Export {
        docx: crate::write_docx(&word),
        notices,
    }
}
