//! Quill builders shared by the backend's acceptance tests: a self-contained
//! quill from literals, and the `sample_memo` fixture as a host when a test needs
//! real fonts and packages but nothing quill-specific.

// Each integration test binary compiles this module and uses part of it.
#![allow(dead_code)]

mod document;
pub use document::document;

use quillmark_core::attachment::Attachments;
use quillmark_core::document::Document;
use quillmark_core::error::{Diagnostic, RenderError};
use quillmark_core::quill::{CalendarDate, FileTreeNode, Quill};
use quillmark_core::session::LiveSession;
use quillmark_core::types::{OutputFormat, RenderOptions};
use quillmark_typst::TypstBackend;
use std::collections::HashMap;

/// No fonts dir is needed (the backend's embedded Roboto faces render text)
/// and the backend injects the helper package. `files` are inserted under their
/// `/`-joined tree paths.
pub fn quill(yaml: &str, files: &[(&str, &[u8])]) -> Quill {
    let mut root = FileTreeNode::Directory {
        files: HashMap::new(),
    };
    for (path, bytes) in
        std::iter::once(("Quill.yaml", yaml.as_bytes())).chain(files.iter().copied())
    {
        root.insert(
            path,
            FileTreeNode::File {
                contents: bytes.to_vec(),
            },
        )
        .expect("insert quill file");
    }
    Quill::from_tree(root).expect("load quill")
}

/// A `Quill.yaml` whose plate is `plate.typ`, declaring `schema` (its `schema:`
/// block).
pub fn yaml(schema: &str) -> String {
    format!(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
         typst:\n  plate_file: plate.typ\n{schema}"
    )
}

/// [`quill`] for the common `Quill.yaml` + `plate.typ` pair.
pub fn quill_with_plate(yaml: &str, plate: &str) -> Quill {
    quill(yaml, &[("plate.typ", plate.as_bytes())])
}

/// The fixture's `typst.plate_file: plate.typ` makes the backend read this.
pub fn host_with_plate(plate: &str) -> Quill {
    let mut tree = quillmark::tree_from_path(quillmark_fixtures::quills_path("sample_memo"))
        .expect("walk fixture");
    if let FileTreeNode::Directory { files } = &mut tree {
        files.insert(
            "plate.typ".to_string(),
            FileTreeNode::File {
                contents: plate.as_bytes().to_vec(),
            },
        );
    }
    Quill::from_tree(tree).expect("load source")
}

/// The shape the seam carries for a richtext field: canonical Content-JSON, not
/// a markdown string.
pub fn content(markdown: &str) -> serde_json::Value {
    let rt = quillmark_content::markdown::from_markdown(markdown)
        .expect("import")
        .content;
    rt.to_value()
}

/// A `width` × `height` PNG of one colour.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    writer
        .write_image_data(&vec![200; (width * height * 3) as usize])
        .expect("pixels");
    writer.finish().expect("finish");
    out
}

/// The render date the tests open sessions with.
pub fn test_date() -> CalendarDate {
    CalendarDate::new(2026, 3, 14).expect("a calendar day")
}

/// A session of the default backend over the [`document`] of `quill` holding
/// `data`, with no attachments.
pub fn try_open(quill: &Quill, data: &serde_json::Value) -> Result<LiveSession, RenderError> {
    open_document(quill, &document(quill, data))
}

/// A session of the default backend over `doc`, with no attachments.
pub fn open_document(quill: &Quill, doc: &Document) -> Result<LiveSession, RenderError> {
    LiveSession::open(
        &TypstBackend::default(),
        quill,
        doc,
        test_date(),
        Attachments::new(),
    )
}

/// [`try_open`] for a document that compiles.
pub fn open(quill: &Quill, data: &serde_json::Value) -> LiveSession {
    try_open(quill, data).expect("open")
}

/// Each Typst fixture quill's seed and example documents, as the fixture's
/// name, its quill, and the document.
pub fn typst_fixture_documents() -> impl Iterator<Item = (String, Quill, Document)> {
    quillmark_fixtures::quill_names()
        .into_iter()
        .flat_map(|name| {
            let quill = quillmark::quill_from_path(quillmark_fixtures::quills_path(&name))
                .unwrap_or_else(|e| panic!("{name} loads: {e:?}"));
            let docs: Vec<_> = if quill.backend_id() == "typst" {
                std::iter::once(quill.seed_document())
                    .chain(quill.example_document())
                    .collect()
            } else {
                Vec::new()
            };
            docs.into_iter()
                .map(move |doc| (name.clone(), quill.clone(), doc))
        })
}

/// Each page's SVG for a body of `markdown`, and the render's warnings.
pub fn body_svgs(quill: &Quill, markdown: &str) -> (Vec<String>, Vec<Diagnostic>) {
    let data = serde_json::json!({ "$body": content(markdown) });
    let session = try_open(quill, &data).unwrap_or_else(|e| panic!("{markdown:?} compiles: {e}"));
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::SVG))
        .expect("render");
    let pages = result
        .artifacts
        .iter()
        .map(|a| String::from_utf8(a.bytes.clone()).expect("svg is text"))
        .collect();
    (pages, result.warnings)
}

/// [`body_svgs`] for a body that renders to one page.
pub fn body_page(quill: &Quill, markdown: &str) -> (String, Vec<Diagnostic>) {
    let (mut pages, warnings) = body_svgs(quill, markdown);
    assert_eq!(pages.len(), 1, "one page for {markdown:?}");
    (pages.remove(0), warnings)
}

/// The glyphs an SVG draws.
pub fn glyphs(svg: &str) -> usize {
    svg.matches("<use ").count()
}

/// The PDF `plate` compiles to against the `sample_memo` host, given `data`.
pub fn compile(plate: &str, data: &serde_json::Value) -> Result<Vec<u8>, RenderError> {
    let session = try_open(&host_with_plate(plate), data)?;
    let result = session.render(&RenderOptions::default().with_output_format(OutputFormat::PDF))?;
    Ok(result.artifacts[0].bytes.clone())
}

/// A session over one richtext `prose` on a letter page.
pub fn body_session(body: serde_json::Value) -> LiveSession {
    open(
        &quill_with_plate(
            &yaml(
                "schema:\n  document:\n    fields:\n      prose: { type: richtext, shape: blocks }\n",
            ),
            r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 612pt, height: 792pt, margin: 72pt)
#set text(size: 11pt)

#qm.data.prose
"#,
        ),
        &serde_json::json!({ "prose": body }),
    )
}
