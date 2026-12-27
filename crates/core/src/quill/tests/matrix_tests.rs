//! `type: matrix`: a vocabulary someone ticks, a member held by being present.
//!
//! A matrix is a cell holding the set of ticked items, each composed as a typed
//! dictionary of the columns. The risk is a walk that reads the set differently
//! from the plate: presence as the tick, an unheld member absent, an open
//! matrix's added items, and the cell's own `default:` and `?`. Each test below
//! pins one surface to the same reading of the same schema.

use crate::document::Document;
use crate::quill::{Quill, QuillConfig, blank, quill_from_yaml, test_date};
use serde_json::json;

use super::{codes_of, document_section};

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
  document:
    fields:
      qualifications:
        type: matrix
        members:
          sq_cc_candidate: Sq/CC Candidate
          flight_cc: Flight CC
          dodin_ops: DODIN Ops
          cyber_200: Cyber 200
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
    let markdown = format!("~~~yaml\n$quill: matrix_probe@0.1.0\n{fields}~~~\n");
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
        document_section(&format!("  fields:\n{fields}\n"))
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
            "  flight_cc: true\n",
            "  dodin_ops: { detail: X }\n",
            "  cyber_200: {}\n",
            "  sq_cc_candidate: false\n",
        )),
    );
    let members = wire.as_object().expect("a matrix projects as a mapping");
    assert_eq!(
        members.keys().collect::<Vec<_>>(),
        ["flight_cc", "dodin_ops", "cyber_200"]
    );
    for (id, detail) in [
        ("flight_cc", "TBD"),
        ("dodin_ops", "X"),
        ("cyber_200", "TBD"),
    ] {
        assert_eq!(
            wire[id].as_object().unwrap().keys().collect::<Vec<_>>(),
            ["detail"],
            "a held member carries its columns alone: {id}"
        );
        assert_eq!(wire[id]["detail"]["text"], json!(detail), "{id}");
    }

    let absent = plate_of(&yaml, &doc("qualifications:\n  flight_cc: null\n"));
    assert_eq!(absent, json!({}));
}

/// Presence is the tick, so a mapping storing `held` contradicts or repeats
/// it. Either value is refused, and the refusal gates the render; a null is
/// absent, as at every type.
#[test]
fn a_stored_tick_is_refused() {
    for spelling in ["{ held: true, detail: X }", "{ held: false }"] {
        let document = doc(&format!("qualifications:\n  flight_cc: {spelling}\n"));
        assert_eq!(
            codes(&document),
            [(
                "validation::held_stored".to_string(),
                "document.qualifications.flight_cc.held".to_string()
            )],
            "{spelling}"
        );
        assert!(
            config().compile_data(&document, test_date()).is_err(),
            "{spelling}"
        );
    }
    assert!(codes(&doc("qualifications:\n  flight_cc: { held: null }\n")).is_empty());
}

/// The plate holds the held set in roster order, whatever order the document
/// wrote it in. A roster member's label is the roster's, so the plate writes no
/// `title` onto it, and one a document authors is warned at.
#[test]
fn the_plate_holds_the_held_set_in_roster_order() {
    let document = doc("qualifications:\n  cyber_200: true\n  flight_cc: { title: Forged }\n");
    assert_eq!(
        codes(&document),
        [(
            "validation::unknown_field".to_string(),
            "document.qualifications.flight_cc.title".to_string()
        )]
    );
    let wire = plate(&document);
    let members = wire.as_object().expect("a matrix projects as a mapping");

    assert_eq!(
        members.keys().collect::<Vec<_>>(),
        ["flight_cc", "cyber_200"]
    );
    assert!(wire["cyber_200"].get("title").is_none(), "{wire}");
}

/// The roster is what a document may name, as an enum's `values:` is.
#[test]
fn a_member_outside_the_roster_is_refused() {
    let found = codes(&doc("qualifications:\n  ghost: { title: Ghost }\n"));
    assert!(
        found.contains(&(
            "validation::enum_violation".to_string(),
            "document.qualifications.ghost".to_string()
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
        "  wing_ig: { title: Wing IG, detail: 81 TRW }\n",
        "  flight_cc: true\n",
        "  aide: { title: Flight CC }\n",
    ));
    assert!(codes_of(&quill_from_yaml(&yaml), &document).is_empty());

    let wire = plate_of(&yaml, &document);
    let members = wire.as_object().expect("a matrix projects as a mapping");
    assert_eq!(
        members.keys().collect::<Vec<_>>(),
        ["flight_cc", "aide", "wing_ig"]
    );
    let reordered = doc(concat!(
        "qualifications:\n",
        "  aide: { title: Flight CC }\n",
        "  flight_cc: true\n",
        "  wing_ig: { title: Wing IG, detail: 81 TRW }\n",
    ));
    assert_eq!(reordered, document);
    let rewire = plate_of(&yaml, &reordered);
    assert_eq!(
        rewire.as_object().unwrap().keys().collect::<Vec<_>>(),
        members.keys().collect::<Vec<_>>()
    );
    assert_eq!(wire["wing_ig"]["title"]["text"], json!("Wing IG"));
    assert_eq!(wire["wing_ig"]["detail"]["text"], json!("81 TRW"));
    assert_eq!(wire["aide"]["title"]["text"], json!("Flight CC"));
    assert_eq!(wire["aide"]["detail"]["text"], json!(""));
}

/// An open matrix's domain is its roster and every key spelled as a member id
/// whose mapping carries a `title` that is not blank. Anything else is the
/// closed matrix's fault, hinted toward the added spelling, and gates the
/// render.
#[test]
fn a_key_outside_an_open_roster_needs_an_id_and_a_title() {
    let quill = quill_from_yaml(&open_yaml());
    for (spelling, key) in [
        ("wing_ig: true", "wing_ig"),
        ("wing_ig: { detail: X }", "wing_ig"),
        ("wing_ig: { title: null }", "wing_ig"),
        ("wing_ig: { title: \"\" }", "wing_ig"),
        ("wing_ig: { title: \" \\t \" }", "wing_ig"),
        ("Wing IG: { title: Wing IG }", "Wing IG"),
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
            Some(format!("document.qualifications.{key}").as_str())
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
        &doc("qualifications:\n  wing_ig: { title: { a: 1 } }\n"),
    );
    assert_eq!(
        titled,
        [(
            "validation::type_mismatch".to_string(),
            "document.qualifications.wing_ig.title".to_string()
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
    let field = &config().document.fields["qualifications"];
    assert_eq!(
        blank(field).as_json(),
        &json!({}),
        "the floor agrees with the projection"
    );

    let defaulted = quill_yaml().replace(
        "        properties:\n",
        "        default: { flight_cc: { detail: \"*Flt* CC\" }, cyber_200: true }\n        properties:\n",
    );
    let wire = plate_of(&defaulted, &doc("title: T\n"));
    assert_eq!(
        wire.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["flight_cc", "cyber_200"]
    );
    assert_eq!(wire["flight_cc"]["detail"]["text"], json!("*Flt* CC"));
    assert_eq!(wire["cyber_200"]["detail"]["text"], json!(""));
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

#[test]
fn a_seed_storing_the_tick_is_refused_by_code() {
    let error = QuillConfig::from_yaml(
        r#"
quill: { name: seeded, version: 1.0.0, backend: typst, description: x }
schema:
  entry:
    seed:
      quals: { flight_cc: { held: true } }
    fields:
      quals: { type: matrix, members: { flight_cc: Flight CC } }
"#,
    )
    .expect_err("refused at load");
    assert!(
        format!("{error:?}").contains("quill::seed_held_stored"),
        "{error:?}"
    );
}
