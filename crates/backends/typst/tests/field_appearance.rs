//! The three type dials on `form-field` (`font`, `size`, `align`), asserted on
//! the stamped PDF: each widget's `/DA` and `/Q`, and the `/DR` `/Font` the
//! `/DA` names resolve against.

use std::collections::{BTreeMap, HashMap};

mod common;

/// A `/T` → widget map, and the base font of each name `/DR` `/Font` registers.
fn acroform(plate: &str) -> (HashMap<String, lopdf::Dictionary>, BTreeMap<String, String>) {
    let (doc, af, widgets) = quillmark_fixtures::acroform::parse(
        &common::compile(plate, &serde_json::json!({})).expect("compile ok"),
    );
    let name = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let resources = af.get(b"DR").unwrap().as_dict().unwrap();
    let fonts = resources.get(b"Font").unwrap().as_dict().unwrap();
    let fonts = fonts
        .iter()
        .map(|(key, v)| {
            let font = doc.get_object(v.as_reference().unwrap()).unwrap();
            let base = font.as_dict().unwrap().get(b"BaseFont").unwrap();
            (name(key), name(base.as_name().unwrap()))
        })
        .collect();
    (widgets, fonts)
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

/// Quadding is written only when it moves the text, left being the PDF
/// default. A `/DA` naming a face absent from `/DR` `/Font` is undefined
/// behavior, so every face used must resolve, and Helvetica must be there for
/// the form-level `/DA` even when no widget asks for it.
#[test]
fn the_dials_reach_da_q_and_dr() {
    let (w, fonts) = acroform(PLATE);
    assert_eq!(da(&w["plain"]), "/Helv 0 Tf 0 g");
    assert_eq!(da(&w["dated"]), "/TiRo 12 Tf 0 g");
    assert_eq!(da(&w["centred"]), "/Cour 0 Tf 0 g");

    assert!(w["plain"].get(b"Q").is_err());
    assert_eq!(w["dated"].get(b"Q").unwrap().as_i64().unwrap(), 2);
    assert_eq!(w["centred"].get(b"Q").unwrap().as_i64().unwrap(), 1);

    let named = |key: &str, base: &str| (key.to_string(), base.to_string());
    assert_eq!(
        fonts.into_iter().collect::<Vec<_>>(),
        [
            named("Cour", "Courier"),
            named("Helv", "Helvetica"),
            named("TiRo", "Times-Roman")
        ]
    );
}

/// A quill that never touches the dials registers one Helvetica in `/DR`.
#[test]
fn untouched_fields_register_helvetica_alone() {
    let (_, fonts) = acroform(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm

#set page(width: 600pt, height: 400pt, margin: 50pt)
#qm.form-field("a", type: "text")
"#,
    );
    assert_eq!(fonts.into_values().collect::<Vec<_>>(), ["Helvetica"]);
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
#box("short", "Pam")
#box("low", "Pam", height: 9pt)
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
    let session = common::open(
        &common::quill_with_plate(&common::yaml(SCHEMA), PLATE),
        &serde_json::json!({ "$cards": [{ "$kind": "aside" }, { "$kind": "note" }] }),
    );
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
