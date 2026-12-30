//! An `image` field draws the attachment its value names through `qm.image`,
//! and every reference the session cannot draw warns on its own path.

use quillmark_core::{
    attachment::Attachments,
    document::Document,
    error::Diagnostic,
    session::LiveSession,
    types::{OutputFormat, RenderOptions},
};
use quillmark_typst::TypstBackend;

mod common;
mod word;

const SCHEMA: &str = "schema:\n  document:\n    fields:\n      logo: { type: image }\n      figure: { type: image }\n";

fn open(plate: &str, data: serde_json::Value, attachments: Attachments) -> LiveSession {
    let quill = common::quill_with_plate(&common::yaml(SCHEMA), plate);
    LiveSession::open(
        &TypstBackend::default(),
        &quill,
        &common::document(&quill, &data),
        common::test_date(),
        attachments,
    )
    .expect("open")
}

const PLATE: &str = r#"#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 200pt, height: 200pt, margin: 10pt)
#qm.image(qm.data, "logo", decorative: true, width: 20pt)
#figure(qm.image(qm.data, "figure", width: 60pt), caption: [A figure])
"#;

fn codes(warnings: &[Diagnostic]) -> Vec<(String, String)> {
    warnings
        .iter()
        .filter(|d| d.code.as_deref().is_some_and(|c| c.starts_with("image::")))
        .map(|d| (d.code.clone().unwrap(), d.path.clone().unwrap_or_default()))
        .collect()
}

fn images_in_pdf(session: &LiveSession) -> usize {
    let pdf = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::PDF))
        .expect("render")
        .artifacts
        .remove(0)
        .bytes;
    let doc = lopdf::Document::load_mem(&pdf).expect("pdf parses");
    doc.objects
        .values()
        .filter(|o| {
            o.as_stream().is_ok_and(|s| {
                s.dict.get(b"Subtype").and_then(|v| v.as_name()).ok() == Some(b"Image")
            })
        })
        .count()
}

#[test]
fn an_attached_image_draws_and_a_missing_one_warns_on_its_path() {
    let data = serde_json::json!({
        "logo": { "src": "logo.png" },
        "figure": { "src": "fig.png", "alt": "A grey square" },
    });
    let mut attachments = Attachments::new();
    attachments.insert("logo.png", common::png(4, 4)).unwrap();
    let mut session = open(PLATE, data, attachments);
    assert_eq!(
        codes(session.warnings()),
        [("image::missing".to_string(), "document.figure".to_string())]
    );
    assert_eq!(images_in_pdf(&session), 1);

    let changes = session
        .attach("fig.png", common::png(8, 6))
        .expect("attach");
    assert_eq!(changes.dirty_pages, [0]);
    assert!(
        codes(session.warnings()).is_empty(),
        "{:?}",
        session.warnings()
    );
    assert_eq!(images_in_pdf(&session), 2);
}

#[test]
fn an_image_a_variant_brings_is_referenced_drawn_and_warned_of() {
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  document:\n    fields:\n      kind:\n        type: enum\n        \
             values: [A, B]\n        variants:\n          A:\n            photo: { type: image }\n",
        ),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #qm.image(qm.data, \"kind.photo\", width: 20pt)",
    );
    let md = "~~~\n$quill: t@0.1\nkind: { value: A, photo: { src: a.png, alt: x } }\n~~~\n";
    let doc = Document::parse(md).expect("parse").document;
    assert_eq!(quill.references(&doc), ["a.png"]);

    let mut session = common::open_document(&quill, &doc).expect("open");
    assert_eq!(
        codes(session.warnings()),
        [(
            "image::missing".to_string(),
            "document.kind.photo".to_string()
        )]
    );
    session.attach("a.png", common::png(4, 4)).expect("attach");
    assert_eq!(codes(session.warnings()), []);
    assert_eq!(images_in_pdf(&session), 1);
    let regions = session.regions();
    assert!(
        regions.iter().any(|r| r.field == "kind.photo"),
        "{regions:?}"
    );
}

/// A diagnostic's card index counts every card, though the plate holds only
/// those of declared kinds.
#[test]
fn a_warning_names_its_card_past_one_of_an_undeclared_kind() {
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  document: {}\n  note:\n    fields:\n      pic: { type: image }\n      \
             logo: { type: image }\n      text: { type: richtext }\n",
        ),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #for card in qm.data.at(\"$cards\") [#qm.image(card, \"logo\") #card.text]",
    );
    let md = "~~~\n$quill: t@0.1\n~~~\n\n# stray ::\n\nUnclaimed.\n\n# note ::\n\n~~~\n\
              pic: { src: gone.png, alt: x }\nlogo: { src: a.png }\ntext: See [@none]\n~~~\n";
    let doc = Document::parse(md).expect("parse").document;
    let mut attachments = Attachments::new();
    attachments.insert("a.png", common::png(4, 4)).unwrap();
    let session = LiveSession::open(
        &TypstBackend::default(),
        &quill,
        &doc,
        common::test_date(),
        attachments,
    )
    .expect("open");
    let mut warned: Vec<_> = session
        .warnings()
        .iter()
        .filter_map(|d| Some((d.code.as_deref()?, d.path.as_deref()?)))
        .filter(|(code, _)| code.starts_with("image::") || code.starts_with("ref::"))
        .collect();
    warned.sort();
    assert_eq!(
        warned,
        [
            ("image::missing", "cards.note[1].pic"),
            ("image::no_alt", "cards.note[1].logo"),
            ("ref::unresolved", "cards.note[1].text"),
        ]
    );
}

#[test]
fn an_image_without_alt_warns_unless_the_plate_draws_it_as_decoration() {
    let data = serde_json::json!({
        "logo": { "src": "a.png" },
        "figure": { "src": "a.png" },
    });
    let mut attachments = Attachments::new();
    attachments.insert("a.png", common::png(4, 4)).unwrap();
    let session = open(PLATE, data, attachments);
    assert_eq!(
        codes(session.warnings()),
        [("image::no_alt".to_string(), "document.figure".to_string())]
    );
}

#[test]
fn alt_text_the_plate_gives_answers_for_an_image_without_its_own() {
    let data = serde_json::json!({ "logo": { "src": "a.png" }, "figure": "" });
    let warned = |alt: &str| {
        let mut attachments = Attachments::new();
        attachments.insert("a.png", common::png(4, 4)).unwrap();
        let plate = format!(
            "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.image(qm.data, \"logo\", alt: {alt})"
        );
        codes(open(&plate, data.clone(), attachments).warnings())
    };
    assert_eq!(warned("\"Acme\""), []);
    for alt in ["none", "\"\""] {
        assert_eq!(
            warned(alt),
            [("image::no_alt".to_string(), "document.logo".to_string())]
        );
    }
}

#[test]
fn bytes_that_are_no_png_or_jpeg_draw_nothing() {
    let data = serde_json::json!({ "logo": "", "figure": { "src": "f", "alt": "x" } });
    let mut attachments = Attachments::new();
    attachments
        .insert("f", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec())
        .unwrap();
    let session = open(PLATE, data, attachments);
    assert_eq!(
        codes(session.warnings()),
        [(
            "image::unsupported".to_string(),
            "document.figure".to_string()
        )]
    );
    assert_eq!(images_in_pdf(&session), 0);
}

#[test]
fn an_image_cut_short_draws_nothing_and_warns_until_a_whole_one_replaces_it() {
    let data = serde_json::json!({ "logo": "", "figure": { "src": "f.png", "alt": "x" } });
    let whole = common::png(40, 40);
    let mut attachments = Attachments::new();
    attachments
        .insert("f.png", whole[..whole.len() / 2].to_vec())
        .unwrap();
    let mut session = open(PLATE, data, attachments);
    assert_eq!(
        codes(session.warnings()),
        [("image::damaged".to_string(), "document.figure".to_string())]
    );
    assert_eq!(images_in_pdf(&session), 0);

    session.attach("f.png", whole).expect("attach");
    assert_eq!(codes(session.warnings()), []);
    assert_eq!(images_in_pdf(&session), 1);
}

#[test]
fn an_address_that_is_no_image_field_is_a_compile_error() {
    let plate = "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.image(qm.data, \"nope\")\n";
    let quill = common::quill_with_plate(&common::yaml(SCHEMA), plate);
    let err = common::try_open(&quill, &serde_json::json!({}))
        .err()
        .expect("an unknown address fails the compile");
    assert!(
        err.diagnostics()[0]
            .message
            .contains("not an image field address"),
        "{:?}",
        err.diagnostics()
    );
}

#[test]
fn a_decorative_image_claims_pdf_ua_and_stays_a_picture_in_word() {
    let data = serde_json::json!({
        "logo": { "src": "a.png" },
        "figure": { "src": "a.png", "alt": "Grey" },
    });
    let mut attachments = Attachments::new();
    attachments.insert("a.png", common::png(4, 4)).unwrap();
    let session = open(PLATE, data, attachments);
    let pdf = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::PDF))
        .expect("render");
    assert!(
        pdf.warnings
            .iter()
            .all(|d| d.code.as_deref() != Some("typst::pdf_ua")),
        "{:?}",
        pdf.warnings
    );
    assert!(
        pdf.artifacts[0]
            .bytes
            .windows(b"pdfuaid:part".len())
            .any(|w| w == b"pdfuaid:part")
    );
    let docx = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::DOCX))
        .expect("docx");
    let parts = word::unzip(&docx.artifacts[0].bytes);
    let (_, xml) = parts
        .iter()
        .find(|(n, _)| n == "word/document.xml")
        .expect("main part");
    let document = String::from_utf8(xml.clone()).unwrap();
    assert_eq!(document.matches("<pic:pic").count(), 2, "{document}");
    assert!(!document.contains("wp:anchor"), "{document}");
}
