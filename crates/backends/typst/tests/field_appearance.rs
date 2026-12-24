//! The three type dials on `form-field` (`font`, `size`, `align`), asserted on
//! the stamped PDF: each widget's `/DA` and `/Q`, and the `/DR` `/Font` the
//! `/DA` names resolve against.

mod common;

/// The parsed document, its AcroForm dict, and a `/T` → widget map.
fn acroform(
    plate: &str,
) -> (
    lopdf::Document,
    lopdf::Dictionary,
    std::collections::HashMap<String, lopdf::Dictionary>,
) {
    quillmark_fixtures::acroform::parse(
        &common::compile(plate, &serde_json::json!({})).expect("compile ok"),
    )
}

fn da(w: &lopdf::Dictionary) -> String {
    String::from_utf8_lossy(w.get(b"DA").expect("/DA").as_str().unwrap()).into_owned()
}

const PLATE: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm

#set page(width: 600pt, height: 400pt, margin: 50pt)
#qm.form-field("plain", type: "text")
#qm.form-field("dated", type: "text", font: "times", size: 12pt, align: "right")
#qm.form-field("centred", type: "text", font: "courier", align: "center")
"#;

/// The base fonts `/DR` `/Font` registers, sorted.
fn dr_base_fonts(doc: &lopdf::Document, af: &lopdf::Dictionary) -> Vec<String> {
    let fonts = af
        .get(b"DR")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"Font")
        .unwrap()
        .as_dict()
        .unwrap();
    let mut base_fonts: Vec<String> = fonts
        .iter()
        .map(|(_, v)| {
            let f = doc
                .get_object(v.as_reference().unwrap())
                .unwrap()
                .as_dict()
                .unwrap();
            String::from_utf8_lossy(f.get(b"BaseFont").unwrap().as_name().unwrap()).into_owned()
        })
        .collect();
    base_fonts.sort();
    base_fonts
}

/// Quadding is written only when it moves the text, left being the PDF
/// default. A `/DA` naming a face absent from `/DR` `/Font` is undefined
/// behavior, so every face used must resolve, and Helvetica must be there for
/// the form-level `/DA` even when no widget asks for it.
#[test]
fn the_dials_reach_da_q_and_dr() {
    let (doc, af, w) = acroform(PLATE);
    assert_eq!(da(&w["plain"]), "/Helv 0 Tf 0 g");
    assert_eq!(da(&w["dated"]), "/TiRo 12 Tf 0 g");
    assert_eq!(da(&w["centred"]), "/Cour 0 Tf 0 g");

    assert!(w["plain"].get(b"Q").is_err());
    assert_eq!(w["dated"].get(b"Q").unwrap().as_i64().unwrap(), 2);
    assert_eq!(w["centred"].get(b"Q").unwrap().as_i64().unwrap(), 1);

    assert_eq!(
        dr_base_fonts(&doc, &af),
        ["Courier", "Helvetica", "Times-Roman"]
    );
    let fonts = af
        .get(b"DR")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"Font")
        .unwrap()
        .as_dict()
        .unwrap();
    for key in ["Helv", "TiRo", "Cour"] {
        assert!(fonts.has(key.as_bytes()), "/DR /Font is missing /{key}");
    }
}

/// A quill that never touches the dials registers one Helvetica in `/DR`.
#[test]
fn untouched_fields_register_helvetica_alone() {
    let (doc, af, _) = acroform(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm

#set page(width: 600pt, height: 400pt, margin: 50pt)
#qm.form-field("a", type: "text")
"#,
    );
    assert_eq!(dr_base_fonts(&doc, &af), ["Helvetica"]);
}

/// `0pt` reaches the PDF as `0 Tf`, which *is* auto-size, so it has to be
/// refused rather than granted as the opposite of what it asks for. The dials
/// are meaningless where there is no variable text, so a signature refuses
/// them rather than accepting a call whose styling silently vanishes.
#[test]
fn a_dial_the_widget_cannot_honour_is_rejected() {
    for (call, assert) in [
        ("type: \"text\", size: 0pt", "positive length"),
        ("type: \"text\", size: -4pt", "positive length"),
        ("type: \"signature\", align: \"right\"", "text fields only"),
    ] {
        let e = common::compile(
            &format!(
                "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.form-field(\"t\", {call})\n"
            ),
            &serde_json::json!({}),
        )
        .expect_err(&format!("{call} must not compile"));
        assert!(
            format!("{e:?}").contains(assert),
            "expected the helper's assert for {call}, got {e:?}"
        );
    }
}

/// A live session names each field whose value the stamped appearance loses
/// part of, a card's among them.
#[test]
fn a_value_the_stamped_form_cannot_show_warns_at_its_field() {
    const PLATE: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 600pt, height: 400pt, margin: 50pt)
#let box(name, value, ..args) = qm.form-field(name, type: "text", width: 100pt, value: value, ..args)
#let long = "Sample name " * 20
#box("subject", long, field: "subject")
#for (i, card) in qm.data.at("$cards").enumerate() {
  box("card" + str(i), "→ here", field: card.at("$path") + "subject")
}
#box("loose", long, size: 10pt)
#box("short", "Ada")
#box("low", "Ada", height: 9pt)
"#;
    const SCHEMA: &str = "\
schema:
  main:
    fields:
      subject: { type: text }
  aside:
    fields:
      subject: { type: text }
  note:
    fields:
      subject: { type: text }
";
    let session = quillmark_core::session::LiveSession::open_data(
        &quillmark_typst::TypstBackend::default(),
        &common::quill_with_plate(&common::yaml(SCHEMA), PLATE),
        &serde_json::json!({ "$cards": [{ "$kind": "aside" }, { "$kind": "note" }] }),
        common::test_date(),
        quillmark_core::attachment::Attachments::new(),
    )
    .expect("open");
    let warned: Vec<_> = session
        .warnings()
        .iter()
        .map(|d| (d.code.as_deref().unwrap_or(""), d.path.as_deref()))
        .collect();
    assert_eq!(
        warned,
        [
            ("typst::text_overflow", Some("main.subject")),
            ("typst::unencodable_text", Some("cards.aside[0].subject")),
            ("typst::unencodable_text", Some("cards.note[1].subject")),
            ("typst::text_overflow", None),
        ]
    );
    let loose = &session.warnings()[3].message;
    assert!(loose.starts_with("form field `loose`"), "{loose}");
}
