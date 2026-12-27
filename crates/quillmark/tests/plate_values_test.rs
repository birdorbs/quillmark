//! What a cell of each type reaches the plate as, and what a render warns about
//! the input it does not read. A plate that asserts makes a render that succeeds
//! the plate having seen what the case states.

#![cfg(feature = "typst")]

use quillmark::{
    Attachments, CalendarDate, Document, Engine, OutputFormat, Quill, RenderOptions, RenderResult,
};
use serde_json::json;

mod common;

/// A typst quill whose `document` card is `document`'s YAML, under a plate importing
/// the helper as `qm`.
fn quill(main: &str, plate: &str) -> Quill {
    let yaml = format!(
        "quill:\n  name: cells\n  version: 1.0.0\n  backend: typst\n  description: d\n\
         typst:\n  plate_file: plate.typ\nschema:\n  document:\n{main}"
    );
    let plate = format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}\nok\n");
    common::quill_from_files(&[("Quill.yaml", &yaml), ("plate.typ", &plate)])
}

fn doc(fields: &str, body: &str) -> Document {
    let md = format!("~~~\n$quill: cells\n{fields}~~~\n\n{body}");
    Document::parse(&md).expect("parses").document
}

fn render(quill: &Quill, doc: &Document, attachments: Attachments) -> RenderResult {
    let svg = RenderOptions::default().with_output_format(OutputFormat::SVG);
    Engine::new()
        .render_with(quill, doc, common::test_date(), attachments, &svg)
        .unwrap_or_else(|e| panic!("renders: {e:?}"))
}

const OPTIONAL: &str = "    fields:
      quorum: { type: integer? }
      attendees: { type: array?, items: { type: text } }
      adjourned: { type: date? }
      minutes: { type: richtext?, shape: blocks }
      tally:
        type: object
        properties:
          votes_for: { type: integer? }
          votes_against: { type: integer }
";

#[test]
fn an_unanswered_optional_cell_is_none() {
    let plate = r#"
#assert.eq(qm.data.quorum, none)
#assert.eq(qm.data.attendees, none)
#assert.eq(qm.data.adjourned, none)
#assert.eq(qm.data.minutes, none)
#assert.eq((qm.data.tally.votes_against, qm.data.tally.votes_for), (0, none))
#assert.eq("n" + qm.data.quorum, "n")
#for key in ("quorum", "attendees", "adjourned", "minutes") {
  assert.eq(qm.ink(qm.data, key), none)
}
#assert.eq(qm.ink(qm.data.tally, "votes_for"), none)
#assert.eq(qm.ink(qm.data, "adjourned", "[year]"), none)
"#;
    render(&quill(OPTIONAL, plate), &doc("", ""), Attachments::new());
}

#[test]
fn an_authored_zero_is_an_answer() {
    let plate = r#"
#assert.eq(qm.data.quorum, 0)
#assert.eq(qm.data.attendees, ())
#assert.eq(qm.data.adjourned.year(), 2026)
#assert.eq(qm.ink(qm.data, "attendees"), ())
"#;
    let doc = doc("quorum: 0\nattendees: []\nadjourned: 2026-09-24\n", "");
    render(&quill(OPTIONAL, plate), &doc, Attachments::new());
}

/// A `today` field and a plate's `datetime.today()` read one render date.
#[test]
fn the_field_and_the_plate_read_the_supplied_date() {
    let quill = quill(
        "    fields:
      issued: { type: date, default: today }
      signed: { type: date }
",
        r#"
#assert.eq(qm.data.issued, datetime.today())
#assert.eq(qm.data.issued, datetime(year: 2026, month: 3, day: 14))
#assert.eq(qm.data.signed, none)
"#,
    );
    let today: CalendarDate = "2026-03-14".parse().unwrap();
    let mut session = Engine::new()
        .open(&quill, &doc("", ""), today)
        .expect("the plate saw the supplied date");
    session
        .update(&doc("issued: today\n", ""))
        .expect("an update compiles against the session's date");
}

/// A string outside the attachment-key grammar draws nothing and warns at the
/// field or link that names it, `references` leaves it out, and the typed write
/// refuses it.
#[test]
fn a_string_that_is_no_key_renders_nothing_and_warns_where_it_is_named() {
    let quill = quill(
        "    body: {}\n    fields:\n      photo: { type: image }\n",
        "#qm.image(qm.data, \"photo\")\n#qm.data.at(\"$body\")",
    );
    let mut doc = doc(
        "photo:\n  src: ../a.png\n",
        "![A dot](https://example.com/a.png)\n\n![Another](b.png)\n",
    );
    assert_eq!(quill.references(&doc), ["b.png"]);

    let warnings = render(&quill, &doc, Attachments::new()).warnings;
    let warned: Vec<_> = warnings
        .iter()
        .map(|d| {
            (
                d.code.as_deref().unwrap(),
                d.path.as_deref().unwrap(),
                d.args.get("scheme").and_then(|s| s.as_str()),
            )
        })
        .collect();
    assert_eq!(
        warned,
        [
            ("image::invalid_key", "document.photo", None),
            ("image::invalid_key", "document.body", Some("https")),
            ("image::missing", "document.body", None),
        ]
    );

    for src in [
        json!({ "src": "/b.png" }),
        json!("https://example.com/b.png"),
    ] {
        let refused = quill.writer(&mut doc).set("photo", src.clone());
        assert!(refused.is_err(), "{src}: {refused:?}");
    }
    quill
        .writer(&mut doc)
        .set("photo", json!({ "src": "images/b.png" }))
        .expect("a key writes");
}
