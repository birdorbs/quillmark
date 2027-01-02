//! A plain Typst document, compiled with no quill, exported to Word.
#![cfg(feature = "typst")]

use quillmark_docx::from_typst::{HINTS_TYP, export};
use quillmark_docx::{Export, Options};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;
use zip::unzip;

mod zip;

const FONT: &[u8] = include_bytes!(
    "../../fixtures/resources/quills/invoice/0.1.0/assets/fonts/Figtree-Regular.ttf"
);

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

fn part(parts: &[(String, Vec<u8>)], name: &str) -> String {
    parts
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, xml)| String::from_utf8_lossy(xml).into_owned())
        .unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn a_plain_typst_document_exports_with_its_structure_and_a_hinted_list() {
    let world = Plain::new(
        "#import \"hints.typ\"\n#set text(font: \"Figtree\")\n= Minutes\n\nThe board met.\n\n\
         #hints.list(((format: \"decimal\", suffix: \". \"),))[\n\
         #hints.label(1)[1.#h(4pt)]Approved the budget.\n]\n",
    );
    let live = typst::compile::<PagedDocument>(&world).output.unwrap();
    let mut options = Options::default();
    options.title = Some("Board minutes".into());
    let Export {
        docx: bytes,
        notices,
        ..
    } = export(&live, &world, &options);
    assert!(
        notices.iter().all(|n| n.code != "docx::probes_disabled"),
        "{notices:?}"
    );
    let parts = unzip(&bytes).unwrap();
    let body = part(&parts, "word/document.xml");
    assert!(body.contains("Minutes") && body.contains("The board met."));
    assert!(body.contains("w:val=\"Heading1\""), "{body}");
    assert!(
        body.contains("Approved the budget.") && !body.contains(">1."),
        "Word numbers the hinted list: {body}"
    );
    assert!(part(&parts, "word/numbering.xml").contains("w:val=\"decimal\""));
    assert!(part(&parts, "docProps/core.xml").contains("Board minutes"));
}

#[test]
fn the_word_files_properties_take_the_documents_and_the_options_title_wins() {
    let world = Plain::new(
        "#set document(title: [Paper], author: (\"Pam\", \"Jim\"), \
         description: \"On engines\", keywords: (\"engines\", \"looms\"))\nBody.\n",
    );
    let live = typst::compile::<PagedDocument>(&world).output.unwrap();
    let core = |options: &Options| {
        let parts = unzip(&export(&live, &world, options).docx).unwrap();
        let xml = part(&parts, "docProps/core.xml");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let get = |tag: &str| {
            doc.descendants()
                .find(|n| n.tag_name().name() == tag)
                .and_then(|n| n.text().map(String::from))
        };
        ["title", "creator", "description", "keywords"].map(get)
    };
    assert_eq!(
        core(&Options::default()),
        [
            Some("Paper".into()),
            Some("Pam; Jim".into()),
            Some("On engines".into()),
            Some("engines, looms".into())
        ]
    );
    let mut options = Options::default();
    options.title = Some("Override".into());
    assert_eq!(core(&options)[0].as_deref(), Some("Override"));
}

#[test]
fn the_probes_that_move_the_ink_are_dropped_with_a_hinted_notice() {
    for source in [
        "#align(center)[Centred.]\n\
             #rect(height: 60pt, pad(3pt, align(bottom)[One two three four.]))\n",
        "#set par(justify: true)\n\
             One two three four.#linebreak(justify: true)Five six seven eight nine ten.\n",
    ] {
        let world = Plain::new(&format!("#set text(font: \"Figtree\")\n{source}"));
        let live = typst::compile::<PagedDocument>(&world).output.unwrap();
        let Export {
            docx: bytes,
            notices,
            ..
        } = export(&live, &world, &Options::default());
        let codes: Vec<&str> = notices.iter().map(|n| n.code.as_str()).collect();
        assert_eq!(codes, ["docx::probes_disabled"], "{source}");
        assert!(notices[0].hint.is_some());
        let body = part(&unzip(&bytes).unwrap(), "word/document.xml");
        assert!(body.contains("One two three four."), "{body}");
    }
}

#[test]
fn a_break_in_letter_spaced_text_keeps_the_probes() {
    let world = Plain::new(
        "#set text(font: \"Figtree\")\n\
         #grid(columns: 2, column-gutter: 9pt, text(tracking: 0.5pt)[Customer \\ Authority], [Name])\n\
         #align(center, text(tracking: 1pt)[Issued \\ Here])\n",
    );
    let live = typst::compile::<PagedDocument>(&world).output.unwrap();
    let export = export(&live, &world, &Options::default());
    assert!(
        export
            .notices
            .iter()
            .all(|n| n.code != "docx::probes_disabled"),
        "{:?}",
        export.notices
    );
    let body = part(&unzip(&export.docx).unwrap(), "word/document.xml");
    assert_eq!(body.matches("<w:br/>").count(), 2, "{body}");
}
