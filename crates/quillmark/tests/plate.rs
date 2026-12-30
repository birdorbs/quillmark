//! The plate a quill types a document into: each declared value, its addresses,
//! and the JSON `compile_data` answers.

use quillmark::{Document, Quill, quill_from_path};
use quillmark_core::plate::{Node, Plate, Value};
use quillmark_core::region::{doc_path_to_plate_addr, plate_addr_to_doc_path};
use quillmark_fixtures::{quill_names, quills_path};
use serde_json::{Value as Json, json};

mod common;

use common::test_date;

const QUILL: &str = r#"
quill: { name: everything, version: 0.1.0, backend: typst, description: every type at every depth }
typst: { plate_file: plate.typ }
schema:
  document:
    title:
    body:
    bibliography:
    fields:
      subject: { type: text }
      tagline: { type: richtext }
      prose: { type: richtext, shape: blocks }
      count: { type: integer }
      ratio: { type: number }
      agree: { type: boolean }
      colour: { type: enum, values: [red, green] }
      deadline: { type: date }
      issued: { type: date, default: today }
      starts: { type: datetime }
      logo: { type: image }
      dflt_rich: { type: richtext, default: A *default* }
      dflt_list: { type: array, items: { type: text }, default: [one, two] }
      opt_text: { type: text? }
      opt_date: { type: date? }
      opt_image: { type: image? }
      opt_list: { type: array?, items: { type: text } }
      opt_matrix: { type: matrix?, members: { dco: DCO } }
      dates: { type: array, items: { type: date } }
      pictures: { type: array, items: { type: image } }
      grid: { type: array, items: { type: array, items: { type: integer } } }
      rows:
        type: array
        items:
          type: object
          properties:
            org: { type: text }
            note: { type: richtext, shape: blocks }
            mark: { type: image }
            quals: { type: matrix, members: { dco: DCO, cyber: Cyber } }
      address:
        type: object
        properties:
          city: { type: text }
          floor: { type: integer? }
          status: { type: enum, values: [open, closed], variants: { closed: { closed_on: { type: date } } } }
          geo: { type: object, properties: { lat: { type: number } } }
      marking:
        type: enum
        values: [PUBLIC, CUI, SECRET]
        variants:
          CUI:
            poc: { type: text }
            history: { type: array, items: { type: object, properties: { when: { type: date } } } }
          SECRET:
            declassify_on: { type: date? }
      quals:
        type: matrix
        open: true
        members: { flight_cc: Flight CC, dco: DCO, cyber: Cyber }
        properties:
          detail: { type: text }
          year: { type: integer, default: 2020 }
          prose: { type: richtext, shape: blocks }
  note:
    title:
    body:
    fields:
      from: { type: text }
      on: { type: date, default: today }
      stamp: { type: image }
      quals: { type: matrix, open: true, members: { dco: DCO } }
  bare:
    fields:
      title: { type: text }
      amount: { type: number }
"#;

const FULL: &str = r#"# document :: A *full* document

~~~yaml
$quill: everything
nonesuch: { a: 1, b: [x] }
prose: |-
  - one
  - ![Inline](prose.png)
subject: Literal *stars*
count: 42
ratio: 1.50
agree: true
colour: green
deadline: 2026-03-04
starts: 2026-03-04T09:30
logo: { src: images/logo.png, alt: The logo, licence: CC0 }
opt_text: ""
opt_date: 2026-09-24
opt_list: []
opt_matrix: { dco: true }
dates: [2026-01-02, today, ""]
pictures: [a.png, { src: b.png, alt: B }]
grid: [[1, 2], []]
rows:
  - { org: Schrute Farms, note: "![Row](row.png)", mark: mark.png, quals: { cyber: true }, nonesuch: 1 }
  - {}
address: { city: Dayton, planet: Earth, status: { value: closed, closed_on: 2026-02-02 }, geo: { lat: 39.75 } }
marking: { value: CUI, poc: Dwight Space, history: [{ when: 2026-01-05 }, {}], declassify_on: 2030-01-01 }
quals:
  wing_ig: { title: Wing IG, detail: Added }
  aide: { title: Aide }
  cyber: { detail: "81 TRW", year: 2024, prose: "*rich*", nonesuch: 1 }
  flight_cc: false
$bibliography: "@book{knuth1984, title = {The TeXbook}, year = 1984}"
~~~

The body cites [@knuth1984].

![Figure](body.png)

# stray ::

~~~yaml
from: Nobody
~~~

![Undrawn](stray.png)

# note :: First *note* {#sec:first}

~~~yaml
from: Pam Bézier
stamp: stamp.png
nonesuch: [1, 2]
quals: { added_one: { title: Added one } }
~~~

![Card](card.png)

# bare ::

~~~yaml
title: A field named title
amount: 12.50
~~~

# note ::

Second.
"#;

const BLANK: &str = r#"~~~yaml
$quill: everything
subject: ""
prose: ""
colour: ""
deadline: ""
issued: today
starts: 2026-03-04T09:30:15
logo: ""
opt_image: ""
opt_date: today
opt_matrix: {}
opt_text: null
address: {}
marking: SECRET
quals: { flight_cc: false, dco: {} }
~~~

# bare ::
"#;

fn everything() -> Quill {
    common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", "")])
}

fn parse(md: &str) -> Document {
    Document::parse(md).expect("parses").document
}

/// `doc` typed, once each value of its plate is found at its two addresses.
fn typed<'q>(name: &str, quill: &'q Quill, doc: &Document) -> Plate<'q> {
    let config = quill.config();
    let plate = quill.plate(doc, test_date()).expect("types");
    let kinds = plate.card_kinds();
    let agree = |address: &str, path| {
        let translated = plate_addr_to_doc_path(address, &kinds);
        assert_eq!(translated.as_ref(), Some(path), "{name} {address}");
        let back = doc_path_to_plate_addr(config, path, &kinds);
        assert_eq!(back.as_deref(), Some(address), "{name} {path}");
    };
    for field in plate.fields() {
        agree(&field.address, &field.path);
        assert_eq!(plate.node(&field.address), Some(Node::Field(field)));
        if let Value::Matrix(members) = &field.value {
            for member in members {
                agree(&member.address, &member.path);
                assert_eq!(plate.node(&member.address), Some(Node::Member(member)));
            }
        }
    }
    for at in plate.contents() {
        agree(at.address, at.path);
    }
    plate
}

#[test]
fn every_value_is_found_at_its_two_addresses() {
    let everything = everything();
    for (name, doc) in [
        ("full", parse(FULL)),
        ("blank", parse(BLANK)),
        ("empty", everything.empty_document()),
        ("seed", everything.seed_document()),
    ] {
        typed(name, &everything, &doc);
    }
    for name in quill_names() {
        let quill = quill_from_path(quills_path(&name)).expect("a fixture loads");
        typed(&name, &quill, &quill.empty_document());
        typed(&name, &quill, &quill.seed_document());
        typed(
            &name,
            &quill,
            &quill.example_document().unwrap_or(quill.seed_document()),
        );
    }
}

/// The value at `address`, as its variant and what it holds.
fn shown(plate: &Plate<'_>, address: &str) -> String {
    let named = |fields: &[quillmark_core::plate::Field<'_>]| {
        let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
        names.join(" ")
    };
    match plate.node(address) {
        None => "nothing".to_string(),
        Some(Node::Chosen(member)) => format!("chosen {member}"),
        Some(Node::Member(m)) => {
            format!(
                "{} held={} added={}: {}",
                m.title,
                m.held,
                m.added,
                named(&m.fields)
            )
        }
        Some(Node::Field(field)) => match &field.value {
            Value::None => "none".to_string(),
            Value::Text(content) => format!("text {}", content.text),
            Value::RichText(content) => format!("richtext {}", content.text),
            Value::Integer(n) => format!("integer {n}"),
            Value::Number(n) => format!("number {n}"),
            Value::Boolean(b) => format!("boolean {b}"),
            Value::Enum(member) => format!("enum {member:?}"),
            Value::Variant { chosen, fields } => format!("variant {chosen}: {}", named(fields)),
            Value::Date(None) | Value::DateTime(None) => "blank date".to_string(),
            Value::Date(Some(date)) => format!("date {date}"),
            Value::DateTime(Some(at)) => format!("datetime {at} :{}", at.second()),
            Value::Image(image) => {
                format!("image {:?}", image.as_ref().map(|image| image.src.as_str()))
            }
            Value::Array(elements) => format!("array {}", named(elements)),
            Value::Object(fields) => format!("object {}", named(fields)),
            Value::Matrix(members) => {
                let ids: Vec<&str> = members.iter().map(|m| m.id.as_str()).collect();
                format!("matrix {}", ids.join(" "))
            }
        },
    }
}

#[test]
fn a_value_arrives_as_its_declared_type() {
    let everything = everything();
    let full = typed("full", &everything, &parse(FULL));
    for (address, value) in [
        ("subject", "text Literal *stars*"),
        ("dflt_rich", "richtext A default"),
        ("count", "integer 42"),
        ("ratio", "number 1.5"),
        ("agree", "boolean true"),
        ("colour", "enum \"green\""),
        ("deadline", "date 2026-03-04"),
        ("issued", "date 2026-03-14"),
        ("dates.1", "date 2026-03-14"),
        ("dates.2", "blank date"),
        ("starts", "datetime 2026-03-04T09:30 :0"),
        ("logo", "image Some(\"images/logo.png\")"),
        ("opt_text", "text "),
        ("opt_image", "none"),
        ("opt_list", "array "),
        ("grid.0", "array 0 1"),
        ("rows.1", "object org note mark quals"),
        ("rows.1.mark", "image None"),
        ("rows.0.quals.dco", "DCO held=false added=false: "),
        ("rows.0.quals.cyber", "Cyber held=true added=false: "),
        ("address.floor", "none"),
        ("address.status.value", "chosen closed"),
        ("address.status.closed_on", "date 2026-02-02"),
        ("marking", "variant CUI: poc history"),
        ("marking.history.1.when", "blank date"),
        ("marking.declassify_on", "nothing"),
        ("quals", "matrix flight_cc dco cyber aide wing_ig"),
        ("quals.flight_cc", "Flight CC held=false added=false: "),
        ("quals.flight_cc.year", "nothing"),
        (
            "quals.cyber",
            "Cyber held=true added=false: detail year prose",
        ),
        (
            "quals.aide",
            "Aide held=true added=true: title detail year prose",
        ),
        ("quals.aide.year", "integer 2020"),
        ("nonesuch", "nothing"),
        ("rows.2", "nothing"),
        ("$cards.note.0.from", "text Pam Bézier"),
        (
            "$cards.note.0.quals.added_one",
            "Added one held=true added=true: title",
        ),
        ("$cards.note.1.on", "date 2026-03-14"),
        ("$cards.bare.0.title", "text A field named title"),
        ("$cards.stray.0.from", "nothing"),
    ] {
        assert_eq!(shown(&full, address), value, "{address}");
    }

    let [note, bare, last] = &full.cards[..] else {
        panic!("three cards of declared kinds");
    };
    let title = |card: &quillmark_core::plate::PlateCard<'_>| {
        card.title.as_ref().map(|slot| slot.content.text.clone())
    };
    assert_eq!(title(&full.document).as_deref(), Some("A full document"));
    assert_eq!(
        (title(note), title(last)),
        (Some("First note".into()), Some(String::new()))
    );
    assert_eq!(
        (note.label.as_deref(), last.label.as_deref()),
        (Some("sec:first"), None)
    );
    assert!(bare.title.is_none() && bare.body.is_none());
    assert_eq!(last.path.to_string(), "cards.note[3]");
    assert_eq!(last.address, "$cards.note.1");
    assert!(
        full.bibliography
            .is_some_and(|works| works.contains("knuth1984"))
    );

    let blank = typed("blank", &everything, &parse(BLANK));
    for (address, value) in [
        ("colour", "enum \"\""),
        ("deadline", "blank date"),
        ("opt_date", "date 2026-03-14"),
        ("starts", "datetime 2026-03-04T09:30:15 :15"),
        ("opt_matrix", "matrix dco"),
        ("opt_list", "none"),
        ("address.status", "variant : "),
        ("marking.declassify_on", "none"),
    ] {
        assert_eq!(shown(&blank, address), value, "{address}");
    }
    assert_eq!(blank.bibliography.as_deref(), Some(""));
}

/// `value` with each content object replaced by its text.
fn texts(value: &Json) -> Json {
    match value {
        Json::Object(object) if object.contains_key("blocks") => object["text"].clone(),
        Json::Object(object) => object.iter().map(|(k, v)| (k.clone(), texts(v))).collect(),
        Json::Array(elements) => elements.iter().map(texts).collect(),
        leaf => leaf.clone(),
    }
}

/// Undeclared input is absent at every depth: a key of a card, an object, a row,
/// a variant, a matrix member or an image, and a card of an undeclared kind.
#[test]
fn the_compiled_json_holds_every_declared_value_and_nothing_else() {
    let everything = everything();
    let data = |md: &str| {
        everything
            .compile_data(&parse(md), test_date())
            .expect("compiles")
    };
    let full = data(FULL);
    assert_eq!(
        full["tagline"],
        quillmark_core::Content::empty().to_value(),
        "a content is Content-JSON"
    );
    assert_eq!(
        texts(&full),
        json!({
            "$quill": "everything",
            "$title": "A full document",
            "$body": "The body cites \u{fffc}.\n\u{fffc}",
            "$bibliography": "@book{knuth1984, title = {The TeXbook}, year = 1984}",
            "$cards": [
                {
                    "$kind": "note",
                    "$label": "sec:first",
                    "$title": "First note",
                    "$body": "\u{fffc}",
                    "from": "Pam Bézier",
                    "on": "2026-03-14",
                    "stamp": { "src": "stamp.png" },
                    "quals": { "added_one": { "title": "Added one" } },
                },
                { "$kind": "bare", "title": "A field named title", "amount": 12.5 },
                {
                    "$kind": "note",
                    "$title": "",
                    "$body": "Second.",
                    "from": "",
                    "on": "2026-03-14",
                    "stamp": "",
                    "quals": {},
                },
            ],
            "subject": "Literal *stars*",
            "tagline": "",
            "prose": "one\n\u{fffc}",
            "count": 42,
            "ratio": 1.5,
            "agree": true,
            "colour": "green",
            "deadline": "2026-03-04",
            "issued": "2026-03-14",
            "starts": "2026-03-04T09:30",
            "logo": { "src": "images/logo.png", "alt": "The logo" },
            "dflt_rich": "A default",
            "dflt_list": ["one", "two"],
            "opt_text": "",
            "opt_date": "2026-09-24",
            "opt_image": null,
            "opt_list": [],
            "opt_matrix": { "dco": {} },
            "dates": ["2026-01-02", "2026-03-14", ""],
            "pictures": [{ "src": "a.png" }, { "src": "b.png", "alt": "B" }],
            "grid": [[1, 2], []],
            "rows": [
                { "org": "Schrute Farms", "note": "\u{fffc}", "mark": { "src": "mark.png" }, "quals": { "cyber": {} } },
                { "org": "", "note": "", "mark": "", "quals": {} },
            ],
            "address": {
                "city": "Dayton",
                "floor": null,
                "status": { "value": "closed", "closed_on": "2026-02-02" },
                "geo": { "lat": 39.75 },
            },
            "marking": {
                "value": "CUI",
                "poc": "Dwight Space",
                "history": [{ "when": "2026-01-05" }, { "when": "" }],
            },
            "quals": {
                "cyber": { "detail": "81 TRW", "year": 2024, "prose": "rich" },
                "aide": { "title": "Aide", "detail": "", "year": 2020, "prose": "" },
                "wing_ig": { "title": "Wing IG", "detail": "Added", "year": 2020, "prose": "" },
            },
        })
    );
    let keys: Vec<&String> = full.as_object().expect("a mapping").keys().collect();
    assert_eq!(
        keys[..6],
        ["$quill", "$body", "$cards", "$title", "prose", "subject"],
        "a card's fields stand in the order the document writes them"
    );

    let blank = data(BLANK);
    for (key, value) in [
        ("$bibliography", json!(null)),
        ("deadline", json!("")),
        ("starts", json!("2026-03-04T09:30:15")),
        ("logo", json!("")),
        ("opt_text", json!(null)),
        ("opt_list", json!(null)),
        (
            "marking",
            json!({ "value": "SECRET", "declassify_on": null }),
        ),
    ] {
        assert_eq!(blank[key], value, "{key}");
    }
}

/// `$id`, `$ext` and `$seed` are the document's own.
#[test]
fn a_cards_own_metadata_stays_out_of_the_json() {
    let md = "~~~yaml\n$quill: everything\n$ext: { editor: 1 }\n$seed: { note: { from: A } }\n~~~\n\n\
              # bare ::\n\n~~~yaml\n$id: c1\n$ext: { editor: 2 }\n~~~\n";
    let data = everything()
        .compile_data(&parse(md), test_date())
        .expect("compiles");
    let slots = |card: &Json| -> Vec<String> {
        let keys = card.as_object().expect("a mapping").keys();
        keys.filter(|key| key.starts_with('$')).cloned().collect()
    };
    assert_eq!(
        slots(&data),
        ["$quill", "$body", "$cards", "$title", "$bibliography"]
    );
    assert_eq!(slots(&data["$cards"][0]), ["$kind"]);
}

#[test]
fn the_walks_follow_the_document() {
    let everything = everything();
    let full = typed("full", &everything, &parse(FULL));
    let images: Vec<(String, &str)> = full
        .images()
        .iter()
        .map(|image| (image.path.to_string(), image.key))
        .collect();
    let expected = [
        ("document.prose", "prose.png"),
        ("document.logo", "images/logo.png"),
        ("document.pictures[0]", "a.png"),
        ("document.pictures[1]", "b.png"),
        ("document.rows[0].mark", "mark.png"),
        ("document.rows[0].note", "row.png"),
        ("document.body", "body.png"),
        ("cards.note[1].stamp", "stamp.png"),
        ("cards.note[1].body", "card.png"),
    ];
    assert_eq!(images, expected.map(|(path, key)| (path.to_string(), key)));

    let contents: Vec<&str> = full.contents().iter().map(|at| at.address).collect();
    let note = contents
        .iter()
        .position(|address| address.starts_with("$cards"))
        .expect("a card's content");
    assert_eq!(contents[0], "$title");
    assert_eq!(contents[note - 1], "$body");
    assert_eq!(
        contents[note..note + 4],
        [
            "$cards.note.0.$title",
            "$cards.note.0.from",
            "$cards.note.0.quals.added_one.title",
            "$cards.note.0.$body",
        ]
    );
}

#[test]
fn a_checked_plate_refuses_a_document_of_another_quill() {
    let refused = everything()
        .plate_checked(&parse("~~~yaml\n$quill: memo\n~~~\n"), test_date())
        .expect_err("the names differ");
    assert_eq!(
        refused.diagnostics()[0].code.as_deref(),
        Some("quill::name_mismatch")
    );
}
