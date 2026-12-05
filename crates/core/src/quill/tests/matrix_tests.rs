//! `type: matrix`: a vocabulary someone ticks, a member held by being present.
//!
//! A matrix is a cell holding the set of ticked items, each composed as a typed
//! dictionary of the columns. The risk is a walk that reads the set differently
//! from the plate: presence as the tick, an unheld member absent, an open
//! matrix's added items, and the cell's own `default:` and `?`. Each test below
//! pins one surface to the same reading of the same schema.

use crate::document::Document;
use crate::quill::{Quill, QuillConfig, blank, build_transform_schema, quill_from_yaml, test_date};
use crate::value::QuillValue;
use serde_json::json;

use super::{codes_of, main_section};

/// A four-member roster with one column.
fn quill_yaml() -> &'static str {
    r#"
quill:
  name: matrix_probe
  version: "0.1.0"
  backend: typst
  description: Matrix probe

typst:
  plate_file: plate.typ

schema:
  main:
    fields:
      qualifications:
        type: matrix
        members:
          polo: Polo
          golf: Golf
          piano: Piano
          bonds: Bond Sales
        properties:
          detail: { type: text, default: "" }
      title:
        type: text
        default: ""
"#
}

/// The probe with its roster open to added items.
fn open_yaml() -> String {
    quill_yaml().replace(
        "        type: matrix\n",
        "        type: matrix\n        open: true\n",
    )
}

fn config() -> QuillConfig {
    QuillConfig::from_yaml(quill_yaml()).expect("matrix probe loads")
}

fn quill() -> Quill {
    quill_from_yaml(quill_yaml())
}

fn doc(fields: &str) -> Document {
    let markdown = format!("~~~\n$quill: matrix_probe@0.1.0\n$kind: main\n{fields}~~~\n");
    Document::parse(&markdown)
        .expect("document parses")
        .document
}

/// The matrix as the plate receives it.
fn plate_of(yaml: &str, document: &Document) -> serde_json::Value {
    QuillConfig::from_yaml(yaml)
        .expect("probe loads")
        .compile_data(document, test_date())
        .expect("compile_data succeeds")["qualifications"]
        .clone()
}

fn plate(document: &Document) -> serde_json::Value {
    plate_of(quill_yaml(), document)
}

fn codes(document: &Document) -> Vec<(String, String)> {
    codes_of(&quill(), document)
}

fn load_error(backend: &str, fields: &str) -> String {
    let yaml = format!(
        "quill:\n  name: bad\n  version: \"0.1.0\"\n  backend: {backend}\n  description: bad\n\
         {}",
        main_section(&format!("  fields:\n{fields}\n"))
    );
    format!(
        "{:?}",
        QuillConfig::from_yaml(&yaml).expect_err("expected a load error")
    )
}

/// The stored-spelling table: a member present in the document is held,
/// whatever it carries, and reaches the plate as its columns, each cutting the
/// ladder; one absent, `false` or null is not held and reaches no plate.
#[test]
fn a_member_is_held_by_being_present() {
    let yaml = quill_yaml().replace("default: \"\" }", "default: TBD }");
    let wire = plate_of(
        &yaml,
        &doc(concat!(
            "qualifications:\n",
            "  golf: true\n",
            "  piano: { detail: X }\n",
            "  bonds: {}\n",
            "  polo: false\n",
        )),
    );
    let members = wire.as_object().expect("a matrix projects as a mapping");
    assert_eq!(
        members.keys().collect::<Vec<_>>(),
        ["golf", "piano", "bonds"]
    );
    for (id, detail) in [("golf", "TBD"), ("piano", "X"), ("bonds", "TBD")] {
        assert_eq!(
            wire[id].as_object().unwrap().keys().collect::<Vec<_>>(),
            ["detail"],
            "a held member carries its columns alone: {id}"
        );
        assert_eq!(wire[id]["detail"]["text"], json!(detail), "{id}");
    }

    let absent = plate_of(&yaml, &doc("qualifications:\n  golf: null\n"));
    assert_eq!(absent, json!({}));
}

/// Presence is the tick, so a mapping storing `held` contradicts or repeats
/// it. Either value is refused, and the refusal gates the render; a null is
/// absent, as at every type.
#[test]
fn a_stored_tick_is_refused() {
    for spelling in ["{ held: true, detail: X }", "{ held: false }"] {
        let document = doc(&format!("qualifications:\n  golf: {spelling}\n"));
        assert_eq!(
            codes(&document),
            [(
                "validation::held_stored".to_string(),
                "main.qualifications.golf.held".to_string()
            )],
            "{spelling}"
        );
        assert!(
            config().compile_data(&document, test_date()).is_err(),
            "{spelling}"
        );
    }
    assert!(codes(&doc("qualifications:\n  golf: { held: null }\n")).is_empty());
}

/// The refusal holds wherever a matrix nests, and a quill's own literals are
/// refused at load under the literal's code family.
#[test]
fn a_stored_tick_is_refused_at_every_depth() {
    let yaml = r#"
quill: { name: deep, version: 1.0.0, backend: typst, description: x }
schema:
  main:
    fields:
      rows:
        type: array
        items:
          type: object
          properties:
            quals: { type: matrix, members: { golf: Golf } }
  entry:
    fields:
      quals: { type: matrix, members: { golf: Golf } }
"#;
    let quill = quill_from_yaml(yaml);
    let markdown = concat!(
        "~~~\n$quill: deep@1.0.0\n$kind: main\n",
        "rows:\n  - quals: { golf: { held: true } }\n~~~\n\n",
        "~~~\n$kind: entry\nquals: { golf: { held: false } }\n~~~\n",
    );
    let document = Document::parse(markdown).expect("parses").document;
    let found = codes_of(&quill, &document);
    for path in [
        "main.rows[0].quals.golf.held",
        "cards.entry[0].quals.golf.held",
    ] {
        assert!(
            found.contains(&("validation::held_stored".to_string(), path.to_string())),
            "{path} in {found:?}"
        );
    }
    assert!(quill.compile_data(&document, test_date()).is_err());

    for (literal, code) in [
        (
            "        default: [ { quals: { golf: { held: false } } } ]\n",
            "quill::default_held_stored",
        ),
        ("", "quill::seed_held_stored"),
    ] {
        let bad = yaml
            .replace(
                "        type: array\n",
                &format!("        type: array\n{literal}"),
            )
            .replace(
                "  entry:\n",
                if literal.is_empty() {
                    "  entry:\n    seed:\n      quals: { golf: { held: true } }\n"
                } else {
                    "  entry:\n"
                },
            );
        let error = format!(
            "{:?}",
            QuillConfig::from_yaml(&bad).expect_err("refused at load")
        );
        assert!(error.contains(code), "{code}: {error}");
    }
}

/// The typed write lands one spelling for a held member with nothing else
/// answered, and keeps every other as it came.
#[test]
fn a_held_member_with_no_answers_rests_as_the_bare_tick() {
    let markdown = concat!(
        "~~~\n$quill: matrix_probe@0.1.0\n$kind: main\n",
        "qualifications:\n  golf: {}\n  piano: { detail: X }\n  bonds: false\n",
        "~~~\n",
    );
    let quill = quill();
    let mut parsed = quill.parse(markdown).expect("parses and conforms");
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    assert_eq!(
        parsed
            .document
            .main()
            .payload()
            .get("qualifications")
            .map(|v| crate::quill::plain_leaves(v.as_json()))
            .unwrap(),
        json!({ "golf": true, "piano": { "detail": "X" }, "bonds": false })
    );

    quill
        .writer(&mut parsed.document)
        .set(
            "qualifications",
            QuillValue::from_json(json!({ "polo": {}, "golf": "true" })),
        )
        .expect("the typed write lands");
    assert_eq!(
        parsed
            .document
            .main()
            .payload()
            .get("qualifications")
            .unwrap()
            .as_json(),
        &json!({ "polo": true, "golf": true })
    );
}

/// The plate holds the held set in roster order, whatever order the document
/// wrote it in. A roster member's label is the roster's, so the plate writes no
/// `title` onto it, and one a document authors is warned at.
#[test]
fn the_plate_holds_the_held_set_in_roster_order() {
    let document = doc("qualifications:\n  bonds: true\n  golf: { title: Forged }\n");
    assert_eq!(
        codes(&document),
        [(
            "validation::unknown_field".to_string(),
            "main.qualifications.golf.title".to_string()
        )]
    );
    let wire = plate(&document);
    let members = wire.as_object().expect("a matrix projects as a mapping");

    assert_eq!(members.keys().collect::<Vec<_>>(), ["golf", "bonds"]);
    assert!(wire["bonds"].get("title").is_none(), "{wire}");
}

/// The roster is what a document may name, as an enum's `values:` is.
#[test]
fn a_member_outside_the_roster_is_refused() {
    let found = codes(&doc("qualifications:\n  ghost: { title: Ghost }\n"));
    assert!(
        found.contains(&(
            "validation::enum_violation".to_string(),
            "main.qualifications.ghost".to_string()
        )),
        "expected a closed-domain violation, got {found:?}"
    );
}

/// An open matrix holds its roster members in roster order, then each item a
/// document adds in id order, carrying its own title and its columns. Document
/// equality ignores a mapping's key order, so two documents it calls equal
/// compose one plate. An added item titled as a roster member is still the
/// author's answer: it prints and draws nothing.
#[test]
fn an_open_matrix_prints_added_items_after_the_roster_in_id_order() {
    let yaml = open_yaml();
    let document = doc(concat!(
        "qualifications:\n",
        "  hydroplane: { title: Hydroplane, detail: Long Island Sound }\n",
        "  golf: true\n",
        "  cufflinks: { title: Golf }\n",
    ));
    assert!(codes_of(&quill_from_yaml(&yaml), &document).is_empty());

    let wire = plate_of(&yaml, &document);
    let members = wire.as_object().expect("a matrix projects as a mapping");
    assert_eq!(
        members.keys().collect::<Vec<_>>(),
        ["golf", "cufflinks", "hydroplane"]
    );
    let reordered = doc(concat!(
        "qualifications:\n",
        "  cufflinks: { title: Golf }\n",
        "  golf: true\n",
        "  hydroplane: { title: Hydroplane, detail: Long Island Sound }\n",
    ));
    assert_eq!(reordered, document);
    let rewire = plate_of(&yaml, &reordered);
    assert_eq!(
        rewire.as_object().unwrap().keys().collect::<Vec<_>>(),
        members.keys().collect::<Vec<_>>()
    );
    assert_eq!(wire["hydroplane"]["title"]["text"], json!("Hydroplane"));
    assert_eq!(
        wire["hydroplane"]["detail"]["text"],
        json!("Long Island Sound")
    );
    assert_eq!(wire["cufflinks"]["title"]["text"], json!("Golf"));
    assert_eq!(wire["cufflinks"]["detail"]["text"], json!(""));
}

/// An open matrix's domain is its roster and every key spelled as a member id
/// whose mapping carries a `title` that is not blank. Anything else is the
/// closed matrix's fault, hinted toward the added spelling, and gates the
/// render.
#[test]
fn a_key_outside_an_open_roster_needs_an_id_and_a_title() {
    let quill = quill_from_yaml(&open_yaml());
    for (spelling, key) in [
        ("hydroplane: true", "hydroplane"),
        ("hydroplane: { detail: X }", "hydroplane"),
        ("hydroplane: { title: null }", "hydroplane"),
        ("hydroplane: { title: \"\" }", "hydroplane"),
        ("hydroplane: { title: \" \\t \" }", "hydroplane"),
        ("Hydroplane: { title: Hydroplane }", "Hydroplane"),
    ] {
        let document = doc(&format!("qualifications:\n  {spelling}\n"));
        let diags = quill.validate(&document);
        let [diag] = diags.as_slice() else {
            panic!("{spelling}: expected one diagnostic, got {diags:?}");
        };
        assert_eq!(
            diag.code.as_deref(),
            Some("validation::enum_violation"),
            "{spelling}"
        );
        assert_eq!(
            diag.path.as_deref(),
            Some(format!("main.qualifications.{key}").as_str())
        );
        assert_eq!(diag.args.get("open"), Some(&json!(true)), "{spelling}");
        assert!(
            diag.hint.as_deref().is_some_and(|h| h.contains("`title`")),
            "{diag:?}"
        );
        assert!(
            quill.compile_data(&document, test_date()).is_err(),
            "{spelling}"
        );
    }

    let titled = codes_of(
        &quill,
        &doc("qualifications:\n  hydroplane: { title: { a: 1 } }\n"),
    );
    assert_eq!(
        titled,
        [(
            "validation::type_mismatch".to_string(),
            "main.qualifications.hydroplane.title".to_string()
        )],
        "an added item's title is a string cell"
    );
}

/// A matrix is a cell: unanswered, it renders its `default:`, else its blank,
/// the empty set, else under `?` `none`. An authored `{}` is an answer and
/// outranks the default. A default is a literal like any other: its content
/// columns import at load.
#[test]
fn a_matrix_is_a_cell_with_a_default_and_a_question_mark() {
    assert_eq!(plate(&doc("title: T\n")), json!({}));
    let field = &config().main.fields["qualifications"];
    assert_eq!(
        blank(field).as_json(),
        &json!({}),
        "the floor agrees with the projection"
    );

    let defaulted = quill_yaml().replace(
        "        properties:\n",
        "        default: { golf: { detail: \"*Semifinal* round\" }, bonds: true }\n        properties:\n",
    );
    let wire = plate_of(&defaulted, &doc("title: T\n"));
    assert_eq!(
        wire.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["golf", "bonds"]
    );
    assert_eq!(wire["golf"]["detail"]["text"], json!("*Semifinal* round"));
    assert_eq!(wire["bonds"]["detail"]["text"], json!(""));
    assert_eq!(
        plate_of(&defaulted, &doc("qualifications: {}\n")),
        json!({})
    );

    let optional = quill_yaml().replace("        type: matrix\n", "        type: matrix?\n");
    assert_eq!(
        plate_of(&optional, &doc("title: T\n")),
        serde_json::Value::Null
    );
    assert_eq!(plate_of(&optional, &doc("qualifications: {}\n")), json!({}));
}

/// A member id carries a field key's discipline; a mapping stores no `held`
/// and an added item's label is its `title`, so no column takes either name;
/// the roster and the type imply each other, as `open` and the type do; a
/// default names members as a document does; and a form has no widget for an
/// item a document adds.
#[test]
fn a_malformed_matrix_declaration_is_refused_by_code() {
    for (backend, fields, code) in [
        (
            "typst",
            "    m:\n      type: matrix\n      default: { b: true }\n      members: { a: A }\n",
            "quill::default_not_in_enum",
        ),
        (
            "typst",
            "    m:\n      type: matrix\n      members: { \"DO / Det CC\": Label }\n",
            "quill::invalid_matrix_member",
        ),
        (
            "typst",
            "    m:\n      type: matrix\n      members: { a: A }\n      properties:\n        held: { type: text }\n",
            "quill::matrix_reserved_column",
        ),
        (
            "typst",
            "    m:\n      type: matrix\n      members: { a: A }\n      properties:\n        title: { type: text }\n",
            "quill::matrix_reserved_column",
        ),
        (
            "typst",
            "    m:\n      type: matrix\n",
            "quill::field_parse_error",
        ),
        (
            "typst",
            "    m:\n      type: text\n      members: { a: A }\n",
            "quill::field_parse_error",
        ),
        (
            "typst",
            "    m:\n      type: text\n      open: true\n",
            "quill::field_parse_error",
        ),
        (
            "acroform",
            "    record:\n      type: object\n      properties:\n        m: { type: matrix, open: true, members: { a: A } }\n",
            "quill::open_matrix_unsupported",
        ),
    ] {
        assert!(
            load_error(backend, fields).contains(code),
            "{code}: {fields}"
        );
    }
}

/// Seeding writes no default, so a fresh document ticks no member.
#[test]
fn a_matrix_seeds_empty() {
    let seeded = quill_from_yaml(quill_yaml()).seed_document();
    assert!(
        seeded.main().payload().get("qualifications").is_none(),
        "a seeded document ticks nothing"
    );
}

/// A member's cells are ordinary addresses: a region on the Typst backend, a
/// widget on acroform. The transform schema is where both resolve one: each
/// roster id's node holds the columns alone, the roster rides in declaration
/// order with its titles for a plate to print, and an open matrix's added item
/// is the node every key past the roster lowers against, its `title` a cell.
#[test]
fn a_members_cells_are_addressable() {
    let schema = build_transform_schema(&config(), crate::quill::SchemaCodec::Content);
    let matrix = &schema.as_json()["properties"]["qualifications"];
    let member = &matrix["properties"]["golf"];

    assert_eq!(
        matrix["quillmark:roster"],
        json!([
            ["polo", "Polo"],
            ["golf", "Golf"],
            ["piano", "Piano"],
            ["bonds", "Bond Sales"],
        ])
    );
    assert_eq!(
        member["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["detail"],
        "a member's cells are its columns: {member}"
    );
    assert!(
        member["properties"]["detail"]["contentMediaType"].is_string(),
        "a column crosses as the content it is: {member}"
    );
    assert!(
        matrix.get("additionalProperties").is_none(),
        "a closed matrix admits nothing"
    );

    let open = QuillConfig::from_yaml(&open_yaml()).expect("open probe loads");
    let schema = build_transform_schema(&open, crate::quill::SchemaCodec::Content);
    let item = &schema.as_json()["properties"]["qualifications"]["additionalProperties"];
    assert_eq!(
        item["properties"]["title"]["quillmark:plain"],
        json!(true),
        "{item}"
    );
    assert!(
        item["properties"]["title"].get("quillmark:shape").is_none(),
        "{item}"
    );
    assert!(
        item["properties"]["detail"]["contentMediaType"].is_string(),
        "{item}"
    );
    assert_eq!(
        open.schema()["main"]["fields"]["qualifications"]["open"],
        json!(true)
    );
}

/// A column's cap reaches every member the page prints, roster or added, and
/// no member it does not.
#[test]
fn an_overfull_column_warns_under_every_held_member() {
    let yaml = open_yaml().replace(
        "detail: { type: text, default: \"\" }",
        "units: { type: array, max: 1, items: { type: text } }",
    );
    let quill = quill_from_yaml(&yaml);
    let found = codes_of(
        &quill,
        &doc(concat!(
            "qualifications:\n",
            "  golf: { units: [a, b] }\n",
            "  hydroplane: { title: Hydroplane, units: [a, b] }\n",
            "  piano: false\n",
        )),
    );
    assert_eq!(
        found,
        [
            (
                "validation::cardinality".to_string(),
                "main.qualifications.golf.units".to_string()
            ),
            (
                "validation::cardinality".to_string(),
                "main.qualifications.hydroplane.units".to_string()
            ),
        ]
    );
}

/// A bare tick is the render floor's boolean coercion, not raw truthiness:
/// `"false"` is the case that tells them apart. A mapping is held whatever it
/// holds.
#[test]
fn the_tick_is_judged_by_the_render_floor_not_by_raw_truthiness() {
    let yaml = quill_yaml().replace(
        "detail: { type: text, default: \"\" }",
        "detail: { type: text }",
    );
    let quill = quill_from_yaml(&yaml);
    let held_at = |fields: &str| -> bool {
        let markdown = format!("~~~\n$quill: matrix_probe@0.1.0\n$kind: main\n{fields}~~~\n");
        let document = Document::parse(&markdown).expect("parses").document;
        quill
            .compile_data(&document, test_date())
            .expect("compiles")["qualifications"]
            .get("golf")
            .is_some()
    };

    for (spelling, held) in [
        ("title: T\n", false),
        ("qualifications:\n  golf: {}\n", true),
        ("qualifications:\n  golf: true\n", true),
        ("qualifications:\n  golf: false\n", false),
        ("qualifications:\n  golf: \"false\"\n", false),
        ("qualifications:\n  golf: \"true\"\n", true),
        ("qualifications:\n  golf: 0\n", false),
        ("qualifications:\n  golf: 1\n", true),
    ] {
        assert_eq!(held_at(spelling), held, "wire disagrees on {spelling:?}");
    }
}

/// A member the floor refuses is the member's own failure, reported where the
/// author wrote it. The container is not mis-shaped, and a sibling spelled as
/// the bare tick is not: both would otherwise report `validation::type_mismatch`
/// at a path the author cannot act on.
#[test]
fn one_members_refusal_does_not_convict_the_matrix_or_its_siblings() {
    let found = codes(&doc("qualifications:\n  golf: true\n  piano: [1, 2]\n"));
    let mismatches: Vec<&String> = found
        .iter()
        .filter(|(code, _)| code == "validation::type_mismatch")
        .map(|(_, path)| path)
        .collect();

    assert_eq!(
        mismatches,
        [&"main.qualifications.piano".to_string()],
        "only the refused member reports: {found:?}"
    );
}
