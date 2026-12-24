//! Base PDFs a test hands the spine: the traditional-xref page trees its input
//! contract admits, and the ones it refuses, which no fixture carries.
//!
//! Object ids are positional — 1 catalog, 2 page tree, a page/contents pair per
//! page from 3, then whatever a variant adds — so a test can splice bytes
//! against them (`3 0 obj` is the first page, and a one-page base ends at
//! `/Size 5`).

use std::ops::Range;

use pdf_writer::types::AnnotationType;
use pdf_writer::writers::Annotation;
use pdf_writer::{Array, Content, Finish, Name, Null, Pdf, Rect, Ref};

/// The id [`BasePdf::null_object`] writes a `null` under, past every id a test
/// base numbers positionally.
pub const NULL_OBJECT: i32 = 99;

/// An id below [`NULL_OBJECT`] that no fixture base writes an object under.
pub const NO_OBJECT: i32 = 98;

/// The id [`BasePdf::raw_object`] writes its bytes under, below [`NO_OBJECT`].
pub const RAW_OBJECT: i32 = 97;

/// How an `/Annots` array holds an annotation dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Written in the array.
    Inline,
    /// An object the array references.
    Referenced,
}

#[derive(Clone, Copy)]
struct Annot {
    page: usize,
    subtype: AnnotationType,
    held: Held,
}

/// One element of a page's `/Annots`.
enum Entry {
    Reference(Ref),
    Inline(AnnotationType),
}

/// A base PDF under construction: US Letter, `pages` pages, each drawing
/// nothing.
#[derive(Clone)]
pub struct BasePdf {
    pages: usize,
    annots: Vec<Annot>,
    indirect_annots: bool,
    catalog_entries: Vec<(String, Vec<u8>)>,
    page_entries: Vec<(String, Vec<u8>)>,
    null_object: bool,
    raw_object: Option<Vec<u8>>,
    tagged: bool,
}

impl BasePdf {
    pub fn letter(pages: usize) -> Self {
        BasePdf {
            pages,
            annots: Vec::new(),
            indirect_annots: false,
            catalog_entries: Vec::new(),
            page_entries: Vec::new(),
            null_object: false,
            raw_object: None,
            tagged: false,
        }
    }

    /// A `subtype` annotation last in page `page`'s `/Annots`, held as `held`.
    pub fn annot(mut self, page: usize, subtype: AnnotationType, held: Held) -> Self {
        self.annots.push(Annot {
            page,
            subtype,
            held,
        });
        self
    }

    /// Each page's `/Annots` as a reference to an array object, which the
    /// input contract refuses on a page the spine stamps.
    pub fn indirect_annots(mut self) -> Self {
        self.indirect_annots = true;
        self
    }

    /// `/key` followed by `value`'s bytes on the catalog, in place of any value
    /// this builder writes there: a spelling pdf-writer does not write, such as
    /// a NUL before the value or a comment glued to it.
    pub fn catalog_raw(mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) -> Self {
        self.catalog_entries.push((key.into(), value.into()));
        self
    }

    /// [`catalog_raw`](Self::catalog_raw) on every page. The page tree keeps
    /// its own `/MediaBox`, so a page nulling its one inherits it.
    pub fn page_raw(mut self, key: impl Into<String>, value: impl Into<Vec<u8>>) -> Self {
        self.page_entries.push((key.into(), value.into()));
        self
    }

    /// A `null` object under [`NULL_OBJECT`], for an entry to reference.
    pub fn null_object(mut self) -> Self {
        self.null_object = true;
        self
    }

    /// Object [`RAW_OBJECT`] holding `body`'s bytes, a value pdf-writer does
    /// not write, such as a generated one.
    pub fn raw_object(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.raw_object = Some(body.into());
        self
    }

    /// A catalog `/StructTreeRoot` holding one empty `Document` element and an
    /// empty `/ParentTree`, the shape Typst's tagged output takes.
    pub fn tagged(mut self) -> Self {
        self.tagged = true;
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let mut pdf = Pdf::new();
        let catalog_id = Ref::new(1);
        let page_tree_id = Ref::new(2);
        let leaves: Vec<(Ref, Ref)> = (0..self.pages)
            .map(|i| {
                let first = 3 + 2 * i as i32;
                (Ref::new(first), Ref::new(first + 1))
            })
            .collect();

        let mut next = 3 + 2 * self.pages as i32;
        let mut alloc = |wanted: bool| {
            wanted.then(|| {
                let id = Ref::new(next);
                next += 1;
                id
            })
        };
        let struct_ids = alloc(self.tagged).zip(alloc(self.tagged));
        let annot_ids: Vec<Option<Ref>> = self
            .annots
            .iter()
            .map(|annot| alloc(annot.held == Held::Referenced))
            .collect();
        let entries: Vec<Vec<Entry>> = (0..self.pages)
            .map(|i| {
                self.annots
                    .iter()
                    .zip(&annot_ids)
                    .filter(|(annot, _)| annot.page == i)
                    .map(|(annot, id)| match *id {
                        Some(id) => Entry::Reference(id),
                        None => Entry::Inline(annot.subtype),
                    })
                    .collect()
            })
            .collect();
        let array_ids: Vec<Option<Ref>> = entries
            .iter()
            .map(|entries| alloc(self.indirect_annots && !entries.is_empty()))
            .collect();

        let media = Rect::new(0.0, 0.0, 612.0, 792.0);
        {
            let mut catalog = pdf.catalog(catalog_id);
            catalog.pages(page_tree_id);
            if let Some((root, _)) = struct_ids {
                catalog.pair(Name(b"StructTreeRoot"), root);
            }
        }
        pdf.pages(page_tree_id)
            .kids(leaves.iter().map(|&(page, _)| page))
            .count(self.pages as i32)
            .media_box(media)
            .finish();

        for (i, &(page_id, content_id)) in leaves.iter().enumerate() {
            {
                let written = |key: &str| !names(&self.page_entries, key);
                let mut page = pdf.page(page_id);
                page.parent(page_tree_id).contents(content_id);
                if written("MediaBox") {
                    page.media_box(media);
                }
                if written("Annots") && !entries[i].is_empty() {
                    match array_ids[i] {
                        Some(id) => {
                            page.pair(Name(b"Annots"), id);
                        }
                        None => write_entries(page.insert(Name(b"Annots")).array(), &entries[i]),
                    }
                }
            }
            pdf.stream(content_id, &Content::new().finish());
            if let Some(id) = array_ids[i] {
                write_entries(pdf.indirect(id).array(), &entries[i]);
            }
        }

        for (annot, id) in self.annots.iter().zip(&annot_ids) {
            if let Some(id) = *id {
                annotate(pdf.annotation(id), annot.subtype);
            }
        }
        if let Some((root, top)) = struct_ids {
            let mut dict = pdf.indirect(root).dict();
            dict.pair(Name(b"Type"), Name(b"StructTreeRoot"));
            dict.pair(Name(b"K"), top);
            dict.insert(Name(b"ParentTree"))
                .dict()
                .insert(Name(b"Nums"))
                .array();
            dict.pair(Name(b"ParentTreeNextKey"), 0);
            dict.finish();
            let mut dict = pdf.indirect(top).dict();
            dict.pair(Name(b"Type"), Name(b"StructElem"));
            dict.pair(Name(b"S"), Name(b"Document"));
            dict.pair(Name(b"P"), root);
            dict.insert(Name(b"K")).array();
            dict.finish();
        }
        if self.null_object {
            pdf.indirect(Ref::new(NULL_OBJECT)).primitive(Null);
        }
        if self.raw_object.is_some() {
            pdf.indirect(Ref::new(RAW_OBJECT)).primitive(Null);
        }
        let mut bytes = pdf.finish();
        for (key, value) in &self.catalog_entries {
            bytes = insert_entry(&bytes, catalog_id, key, value);
        }
        for &(page_id, _) in &leaves {
            for (key, value) in &self.page_entries {
                bytes = insert_entry(&bytes, page_id, key, value);
            }
        }
        if let Some(body) = &self.raw_object {
            let header = format!("\n{RAW_OBJECT} 0 obj\n");
            let at = find(&bytes, header.as_bytes()) + header.len();
            bytes = splice(&bytes, at..at + b"null".len(), body);
        }
        bytes
    }
}

/// The bytes after a key that ISO 32000-1 reads as `null`, for
/// [`BasePdf::catalog_raw`] and [`BasePdf::page_raw`]: the keyword, after a NUL
/// as its white-space or before a comment glued to it (§7.2.2), and a reference
/// to a `null` object or to no object (§7.3.10), which a base built with
/// [`BasePdf::null_object`] resolves.
pub fn null_spellings() -> Vec<Vec<u8>> {
    vec![
        b" null".to_vec(),
        b"\0null".to_vec(),
        b" null%stripped\n".to_vec(),
        format!(" {NULL_OBJECT} 0 R").into_bytes(),
        format!(" {NO_OBJECT} 0 R").into_bytes(),
    ]
}

fn write_entries(mut array: Array<'_>, entries: &[Entry]) {
    for entry in entries {
        match *entry {
            Entry::Reference(id) => {
                array.item(id);
            }
            Entry::Inline(subtype) => annotate(array.push().start::<Annotation>(), subtype),
        }
    }
}

fn annotate(mut annot: Annotation<'_>, subtype: AnnotationType) {
    annot
        .subtype(subtype)
        .rect(Rect::new(10.0, 40.0, 30.0, 60.0));
}

fn names(entries: &[(String, Vec<u8>)], key: &str) -> bool {
    entries.iter().any(|(name, _)| name == key)
}

/// `pdf` with `/key` and `value` written last in object `id`'s dictionary.
fn insert_entry(pdf: &[u8], id: Ref, key: &str, value: &[u8]) -> Vec<u8> {
    let object = find(pdf, format!("\n{} 0 obj\n", id.get()).as_bytes());
    let endobj = object + find(&pdf[object..], b"endobj");
    let at = object + rfind(&pdf[object..endobj], b">>");
    insert(pdf, at, &[format!(" /{key}").as_bytes(), value].concat())
}

fn insert(pdf: &[u8], at: usize, bytes: &[u8]) -> Vec<u8> {
    splice(pdf, at..at, bytes)
}

/// `pdf` with `bytes` in place of those at `range`, and every xref offset past
/// them and `startxref` moved to match.
fn splice(pdf: &[u8], range: Range<usize>, bytes: &[u8]) -> Vec<u8> {
    let mut out = [&pdf[..range.start], bytes, &pdf[range.end..]].concat();

    let xref = rfind(&out, b"\nxref\n") + 1;
    let header = xref + b"xref\n".len();
    let rows = header + find(&out[header..], b"\n") + 1;
    let trailer = rows + find(&out[rows..], b"trailer");
    // pdf-writer's rows are `OOOOOOOOOO GGGGG n\r\n`.
    for row in out[rows..trailer].chunks_exact_mut(20) {
        let offset: usize = std::str::from_utf8(&row[..10]).unwrap().parse().unwrap();
        if row[17] == b'n' && offset > range.start {
            let moved = offset + bytes.len() - range.len();
            row[..10].copy_from_slice(format!("{moved:010}").as_bytes());
        }
    }
    let startxref = rfind(&out, b"startxref\n") + b"startxref\n".len();
    let digits = out[startxref..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    out.splice(startxref..startxref + digits, xref.to_string().into_bytes());
    out
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("a fixture base carries the needle")
}

fn rfind(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .rposition(|w| w == needle)
        .expect("a fixture base carries the needle")
}
