//! A plain Typst document, compiled with no quill, exported to Word.
#![cfg(feature = "typst")]

use quillmark_docx::from_typst::{HINTS_TYP, export};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use zip::unzip;

mod zip;

const FONT: &[u8] =
    include_bytes!("../../fixtures/resources/quills/taro/0.1.0/assets/fonts/Figtree-Regular.ttf");

fn project(path: &str) -> FileId {
    FileId::new(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path).unwrap(),
    ))
}

struct Plain {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
    hints: Source,
}

impl Plain {
    fn new(text: &str) -> Self {
        let fonts: Vec<Font> = Font::iter(Bytes::new(FONT)).collect();
        let main = Source::new(project("main.typ"), text.into());
        let hints = Source::new(project("hints.typ"), HINTS_TYP.into());
        Plain {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            main,
            hints,
        }
    }
}

impl World for Plain {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        [&self.main, &self.hints]
            .into_iter()
            .find(|s| s.id() == id)
            .cloned()
            .ok_or_else(|| FileError::NotFound(id.vpath().get_without_slash().into()))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }
    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

#[test]
fn plain_typst_exports_with_hints() {
    let world = Plain::new(
        "#import \"hints.typ\"\n#set text(font: \"Figtree\")\n= Minutes\n\nThe board met.\n",
    );
    let live = typst::compile::<PagedDocument>(&world).output.unwrap();
    let (bytes, notices) = export(&live, &world, None);
    assert!(
        notices.iter().all(|n| n.code != "docx::probes_disabled"),
        "{notices:?}"
    );
    let parts = unzip(&bytes).unwrap();
    let body = parts
        .iter()
        .find(|(name, _)| name == "word/document.xml")
        .map(|(_, xml)| String::from_utf8_lossy(xml).into_owned())
        .unwrap();
    assert!(body.contains("Minutes") && body.contains("The board met."));
}
