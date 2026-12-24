//! What a cell of each type reaches the plate as, and what a render warns about
//! the input it does not read. A plate that asserts makes a render that succeeds
//! the plate having seen what the case states.

#![cfg(feature = "typst")]

use quillmark::{
    Attachments, CalendarDate, Diagnostic, Document, Engine, OutputFormat, Quill, RenderOptions,
    RenderResult, Severity,
};
use quillmark_fixtures::quills_path;
use serde_json::json;

mod common;

/// A typst quill whose `main` card is `main`'s YAML, under a plate importing
/// the helper as `qm`.
fn quill(main: &str, plate: &str) -> Quill {
    let yaml = format!(
        "quill:\n  name: cells\n  version: 1.0.0\n  backend: typst\n  description: d\n\
         typst:\n  plate_file: plate.typ\nschema:\n  main:\n{main}"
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

/// The blank-fill ladder is `quillmark_core::quill::resolved`'s; what shows only
/// in the plate data is that it recurses into properties and elements.
#[test]
fn nested_nulls_blank_fill_in_the_plate_data() {
    let quill = quill(
        "    fields:
      addr:
        type: object
        properties:
          street: { type: text }
          city: { type: text }
      tags:
        type: array
        items: { type: text }
",
        "",
    );
    let doc = doc(
        "addr:\n  street:\n  city: Serifton\ntags:\n  - alpha\n  - null\n  - gamma\n",
        "",
    );
    let data = quill
        .compile_data(&doc, common::test_date())
        .expect("compiles");
    assert_eq!(data["addr"]["street"]["text"], "", "{data}");
    let tags = data["tags"].as_array().expect("tags array");
    assert!(!tags.iter().any(|v| v.is_null()), "{data}");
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
            ("image::invalid_key", "main.photo", None),
            ("image::invalid_key", "main.body", Some("https")),
            ("image::missing", "main.body", None),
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

/// A key no image reads is unclaimed input: the render reads `src` and `alt`,
/// keeps the rest and warns at it, and the typed write refuses it.
#[test]
fn an_image_holding_an_unread_key_renders_and_warns_at_it() {
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64,
        0xf8, 0xcf, 0x50, 0x0f, 0x00, 0x03, 0x86, 0x01, 0x80, 0x5a, 0x34, 0x7d, 0x6b, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let quill = quill(
        "    fields:\n      photo: { type: image }\n",
        "#qm.image(qm.data, \"photo\")",
    );
    let mut doc = doc("photo:\n  src: a.png\n  alt: A dot\n  width: 3cm\n", "");
    assert_eq!(quill.references(&doc), ["a.png"]);

    let mut attachments = Attachments::new();
    attachments.insert("a.png", PNG.to_vec()).unwrap();
    let warnings = render(&quill, &doc, attachments).warnings;
    let warned: Vec<_> = warnings
        .iter()
        .map(|d| (d.code.as_deref(), d.path.as_deref()))
        .collect();
    assert_eq!(
        warned,
        [(Some("validation::unknown_field"), Some("main.photo.width"))]
    );

    let refused = quill
        .writer(&mut doc)
        .set("photo", json!({ "src": "b.png", "width": "3cm" }));
    assert!(refused.is_err(), "{refused:?}");
}

/// A card no declared kind claims reaches the plate in `$cards`, falls through
/// its `$kind` dispatch, and warns at its bare index, ahead of the compile's
/// own warnings.
#[test]
fn unclaimed_cards_render_and_warn() {
    let quill =
        quillmark::quill_from_path(quills_path("status_report")).expect("status_report loads");
    let seeded = quill.seed_document().to_markdown();
    let markdown = format!("{seeded}\n~~~\n$kind: ghost\nnote: unknown\n~~~\n\nGhost body.\n");
    let doc = Document::parse(&markdown)
        .unwrap_or_else(|e| panic!("document failed to parse: {e:?}\n---\n{markdown}"))
        .document;
    let ghost = doc.cards().len() - 1;

    let diags = render(&quill, &doc, Attachments::new()).warnings;

    let unknown = diags
        .iter()
        .find(|d| d.code.as_deref() == Some("validation::unknown_card"))
        .unwrap_or_else(|| panic!("{diags:?}"));
    assert_eq!(unknown.severity, Severity::Warning);
    assert_eq!(unknown.path, Some(format!("cards[{ghost}]")));

    let validation = |d: &Diagnostic| {
        d.code
            .as_deref()
            .is_some_and(|c| c.starts_with("validation::"))
    };
    assert!(
        diags
            .iter()
            .skip_while(|d| validation(d))
            .all(|d| !validation(d)),
        "validate's warnings lead the compile's: {diags:?}"
    );
}
