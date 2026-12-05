//! An image island in a content field draws the attachment its url names:
//! as a figure when it carries a caption and stands alone in its paragraph,
//! inline otherwise. Every url the session cannot draw warns on the field's
//! own path, and the plate's own quill assets keep drawing.

use quillmark_core::{
    attachment::Attachments,
    backend::Backend,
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
    TypstBackend::default()
        .open(&quill(), &data, common::test_date(), attachments)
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
        .render(&RenderOptions::default().with_output_format(OutputFormat::Docx))
        .expect("docx");
    let parts = word::unzip(&docx.artifacts[0].bytes);
    let (_, xml) = parts
        .iter()
        .find(|(n, _)| n == "word/document.xml")
        .expect("main part");
    String::from_utf8(xml.clone()).unwrap()
}

#[test]
fn a_content_image_draws_its_attachment_and_a_caption_makes_a_figure() {
    let data = serde_json::json!({
        "$body": content(
            "Before ![a dot](dot.png) after.\n\n![A square](square.png \"The square\")\n\n![gone](gone.png)",
        ),
    });
    let mut attachments = Attachments::new();
    attachments.insert("dot.png", common::png(2, 2));
    attachments.insert("square.png", common::png(8, 8));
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
    assert!(document.contains("The square"), "{document}");
    assert!(document.contains("Figure"), "{document}");
}

#[test]
fn a_caption_under_a_link_or_beside_text_draws_inline_and_shows_no_figure() {
    let data = serde_json::json!({
        "$body": content(
            "[![A](a.png \"Linked\")](https://example.com)\n\nText ![A](a.png \"Beside\")",
        ),
    });
    let mut attachments = Attachments::new();
    attachments.insert("a.png", common::png(2, 2));
    let session = open(data, attachments);
    assert!(
        codes(session.warnings()).is_empty(),
        "{:?}",
        session.warnings()
    );
    let document = document_xml(&session);
    assert!(!document.contains("Figure"), "{document}");
    assert!(!document.contains("Linked"), "{document}");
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
    attachments.insert("y.png", common::png(2, 2));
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
