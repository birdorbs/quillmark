//! An image island in a content field draws the attachment its url names:
//! as a block when it stands alone in its paragraph, inline otherwise. Every url the session cannot draw warns on the field's
//! own path, and the plate's own quill assets keep drawing.

use quillmark_core::{
    attachment::Attachments,
    error::Diagnostic,
    quill::Quill,
    session::LiveSession,
    types::{OutputFormat, RenderOptions},
};
use quillmark_typst::TypstBackend;

mod common;
mod word;
use common::content;

const YAML: &str = r#"
quill:
  name: content_image
  version: 0.1.0
  backend: typst
  description: content images
typst:
  plate_file: plate.typ
schema:
  main:
    body:
      description: prose
    fields:
      intro:
        type: richtext
        shape: blocks
        description: a paragraph carrying an image island
  note:
    description: a note
    body:
      description: prose
    fields: {}
"#;

const PLATE: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: 400pt, margin: 20pt)
#set text(size: 10pt)
#set image(width: 100%)

#image("assets/logo.svg", width: 16pt)

#qm.data.at("intro", default: [])
#qm.data.at("$body", default: [])
#for card in qm.data.at("$cards", default: ()) [#card.at("$body", default: [])]
"#;

const LOGO: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"
viewBox="0 0 16 16"><rect width="16" height="16" fill="blue"/></svg>"#;

fn quill() -> Quill {
    common::quill(
        YAML,
        &[("plate.typ", PLATE.as_bytes()), ("assets/logo.svg", LOGO)],
    )
}

fn open(data: serde_json::Value, attachments: Attachments) -> LiveSession {
    LiveSession::open_data(
        &TypstBackend::default(),
        &quill(),
        &data,
        common::test_date(),
        attachments,
    )
    .expect("open")
}

fn codes(warnings: &[Diagnostic]) -> Vec<(String, String)> {
    warnings
        .iter()
        .filter(|d| {
            d.code
                .as_deref()
                .is_some_and(|c| c.starts_with("image::") || c == "backend::declined_construct")
        })
        .map(|d| (d.code.clone().unwrap(), d.path.clone().unwrap_or_default()))
        .collect()
}

fn document_xml(session: &LiveSession) -> String {
    let docx = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::DOCX))
        .expect("docx");
    let parts = word::unzip(&docx.artifacts[0].bytes);
    let (_, xml) = parts
        .iter()
        .find(|(n, _)| n == "word/document.xml")
        .expect("main part");
    String::from_utf8(xml.clone()).unwrap()
}

#[test]
fn a_content_image_draws_its_attachment_and_its_title_draws_nothing() {
    let data = serde_json::json!({
        "$body": content(
            "![a dot](dot.png)\n\n![A square](square.png \"The square\")\n\n![gone](gone.png)",
        ),
    });
    let mut attachments = Attachments::new();
    attachments.insert("dot.png", common::png(2, 2)).unwrap();
    attachments.insert("square.png", common::png(8, 8)).unwrap();
    let session = open(data, attachments);
    assert_eq!(
        codes(session.warnings()),
        [("image::missing".to_string(), "main.body".to_string())]
    );
    let document = document_xml(&session);
    assert_eq!(
        document.matches("<pic:pic").count(),
        3,
        "the logo and two images: {document}"
    );
    assert!(!document.contains("The square"), "{document}");
    assert!(!document.contains("Figure"), "{document}");
}

#[test]
fn an_image_beside_text_sits_on_its_line() {
    let data = serde_json::json!({
        "$body": content("Before ![A](a.png) after."),
    });
    let mut attachments = Attachments::new();
    attachments.insert("a.png", common::png(2, 2)).unwrap();
    let session = open(data, attachments);
    assert!(
        codes(session.warnings()).is_empty(),
        "{:?}",
        session.warnings()
    );
    let document = document_xml(&session);
    let line = document
        .split("</w:p>")
        .find(|p| p.contains("Before"))
        .expect("the text's paragraph");
    assert!(
        line.contains("<pic:pic") && line.contains("after."),
        "{line}"
    );
}

/// The `extent` of each picture `document` places, in points.
fn extents(document: &str) -> Vec<(f64, f64)> {
    document
        .split("<wp:extent ")
        .skip(1)
        .map(|tail| {
            let attr = |name: &str| {
                let at = tail.find(&format!("{name}=\"")).expect("extent attr") + name.len() + 2;
                let emu: f64 = tail[at..tail[at..].find('"').unwrap() + at]
                    .parse()
                    .unwrap();
                (emu / 12_700.0 * 10.0).round() / 10.0
            };
            (attr("cx"), attr("cy"))
        })
        .collect()
}

/// The plate sets text at 10pt and images to the column's width: a picture
/// beside text is one em tall at its aspect ratio, and one alone keeps the
/// plate's width.
#[test]
fn an_image_beside_text_is_one_em_tall() {
    let data = serde_json::json!({
        "$body": content("Before ![A](wide.png) after.\n\n![B](wide.png)"),
    });
    let mut attachments = Attachments::new();
    attachments.insert("wide.png", common::png(40, 20)).unwrap();
    let session = open(data, attachments);
    let placed = extents(&document_xml(&session));
    assert_eq!(placed[1], (20.0, 10.0), "{placed:?}");
    assert_eq!(placed[2], (260.0, 130.0), "{placed:?}");
}

#[test]
fn every_field_warns_on_its_own_path() {
    let data = serde_json::json!({
        "intro": content("see ![this](x.png)"),
        "$body": content("![](y.png)"),
        "$cards": [
            { "$kind": "note", "$body": content("![a](x.png)") },
        ],
    });
    let mut attachments = Attachments::new();
    attachments.insert("y.png", common::png(2, 2)).unwrap();
    let session = open(data, attachments);
    assert_eq!(
        codes(session.warnings()),
        [
            ("image::missing".to_string(), "main.intro".to_string()),
            (
                "image::missing".to_string(),
                "cards.note[0].body".to_string()
            ),
            ("image::no_alt".to_string(), "main.body".to_string()),
        ]
    );
}
