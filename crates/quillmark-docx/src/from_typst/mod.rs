//! Word export of a compiled Typst document, behind the `typst` feature.
//!
//! [`export`] takes the [`World`] a document was compiled from and the
//! compiled [`PagedDocument`], and returns the `.docx` bytes with a
//! [`Notice`] for each thing the Word file carries less of. It compiles the
//! world's sources a second time with [`probes`] in the library, which record
//! what Typst lays out without tagging it. Their ink must equal the live
//! compile's; when it does not, the live document is read instead, without
//! probes, under `docx::probes_disabled`.
//!
//! [`HINTS_TYP`] is the Typst module a document imports to hint at Word
//! structure Typst does not tag: lists, labels, roles and chrome.

mod ink;
pub mod probes;
pub mod read;
pub mod render;
pub mod tags;

use typst::Library;
use typst::World;
use typst::diag::{FileResult, Warned};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst_layout::PagedDocument;

use crate::layout::{LayoutDoc, Notice};
use crate::notice::Code;

pub use ink::{hash_text_ink, ink_hashes};

/// The hint functions, `#import`ed by a document that marks structure for
/// the Word export. Each emits only labelled metadata.
pub const HINTS_TYP: &str = include_str!("hints.typ");

/// The longest side, in pixels, of a picture the reader draws.
pub const MAX_RASTER_SIDE: u32 = 16_384;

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

/// The probed compile of `world` when its ink equals `live`'s, else `None`.
pub fn probed(live: &PagedDocument, world: &dyn World) -> Option<PagedDocument> {
    let library = probes::with_probes(world, world.library())?;
    let world = WithLibrary {
        inner: world,
        library: LazyHash::new(library),
    };
    let Warned { output, .. } = typst::compile::<PagedDocument>(&world);
    output
        .ok()
        .filter(|doc| ink_hashes(doc) == ink_hashes(live))
}

/// The Layout IR of `live`, read from its probed compile, and whether the
/// probes had to be dropped.
pub fn layout(live: &PagedDocument, world: &dyn World, title: Option<String>) -> (LayoutDoc, bool) {
    match probed(live, world) {
        Some(doc) => (read::read(&doc, world, title), false),
        None => (read::read(live, world, title), true),
    }
}

/// The `.docx` bytes of `live`, compiled from `world`, and the notices the
/// export raises. `title` overrides the document's own.
pub fn export(
    live: &PagedDocument,
    world: &dyn World,
    title: Option<String>,
) -> (Vec<u8>, Vec<Notice>) {
    let (doc, unprobed) = layout(live, world, title);
    let mut notices = Vec::new();
    if unprobed {
        let code = Code::ProbesDisabled;
        notices.push(Notice {
            code: code.as_str().to_string(),
            message: code.message("", 1, &[]),
            count: 1,
            pages: Vec::new(),
        });
    }
    let (word, lowered) = crate::lower::lower(&doc);
    notices.extend(lowered);
    (crate::write_docx(&word), notices)
}
