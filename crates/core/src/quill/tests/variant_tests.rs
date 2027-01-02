//! Enum variants: fields that exist only for one enum value.
//!
//! The axis has four surfaces that must agree on one answer — load, the render
//! floor, validation, and the authoring projections — and the shape of bug it
//! invites is a disagreement between them. Each test below pins one surface to
//! the same reading of the same schema.

use crate::document::Document;
use crate::quill::{Quill, QuillConfig, quill_from_yaml, test_date};
use serde_json::json;

use super::{codes_of, document_section, text};

/// A quill whose `classification` enum brings a `CUI` field set into play:
/// `controlled_by` with no `default:`, `category` defaulted.
fn quill_yaml() -> &'static str {
    r#"
quill:
  name: variant_probe
  version: "0.1.0"
  backend: typst
  description: Enum variant probe

typst:
  plate_file: plate.typ

schema:
  document:
    fields:
      classification:
        type: enum
        values: [UNCLASSIFIED, CUI, SECRET]
        default: ""
        variants:
          CUI:
            controlled_by: { type: text }
            category: { type: text, default: "" }
          SECRET:
            declassify_on: { type: text }
      title:
        type: text
        default: ""
"#
}

fn config() -> QuillConfig {
    QuillConfig::from_yaml(quill_yaml()).expect("variant probe loads")
}

fn quill() -> Quill {
    quill_from_yaml(quill_yaml())
}

fn doc(fields: &str) -> Document {
    let markdown = format!("~~~yaml\n$quill: variant_probe@0.1.0\n{fields}~~~\n");
    Document::parse(&markdown)
        .expect("document parses")
        .document
}

fn plate(document: &Document) -> serde_json::Value {
    config()
        .compile_data(document, test_date())
        .expect("compile_data succeeds")["classification"]
        .clone()
}

fn codes(document: &Document) -> Vec<(String, String)> {
    codes_of(&quill(), document)
}

fn load(fields: &str) -> Result<QuillConfig, String> {
    QuillConfig::from_yaml(&format!(
        "quill:\n  name: probe\n  version: \"0.1.0\"\n  backend: typst\n  description: probe\n\
         {}",
        document_section(&format!("  fields:\n{fields}\n"))
    ))
}

fn load_error(fields: &str) -> String {
    format!("{:?}", load(fields).expect_err("expected a load error"))
}

/// A variant key is a declared, non-blank member; a hoisted cell earns the flat
/// path's key gate (else a variant could declare `$kind`), may not shadow the
/// `value` discriminant, carries neither a group nor worlds of its own, and two
/// worlds may repeat a name only identically.
#[test]
fn a_malformed_variant_declaration_is_refused_by_code() {
    for (fields, code) in [
        (
            "    name:\n      type: text\n      variants:\n        A:\n          x: { type: text }\n",
            "quill::variants_on_non_enum",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        B:\n          x: { type: text }\n",
            "quill::variant_unknown_value",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        \"\":\n          x: { type: text }\n",
            "quill::variant_unknown_value",
        ),
        (
            "    c:\n      type: enum\n      values: [\"1\"]\n      default: 1\n      \
             variants:\n        \"1\":\n          x: { type: text }\n",
            "quill::default_type_mismatch",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        A:\n          value: { type: text }\n",
            "quill::variant_reserved_field_name",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        A:\n          $kind: { type: text }\n",
            "quill::invalid_field_name",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        A: {}\n",
            "quill::variant_empty",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants: {}\n",
            "quill::variant_empty",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        A:\n          x: { type: text, ui: { group: g } }\n",
            "quill::nested_group_not_supported",
        ),
        (
            "    c:\n      type: enum\n      values: [A]\n      variants:\n        A:\n          x: { type: enum, values: [P], variants: { P: { y: { type: text } } } }\n",
            "quill::variant_placement",
        ),
        (
            "    c:\n      type: enum\n      values: [A, B]\n      variants:\n        A:\n          note: { type: text }\n        B:\n          note: { type: integer }\n",
            "quill::variant_field_collision",
        ),
    ] {
        assert!(load_error(fields).contains(code), "{code}: {fields}");
    }
}

/// Repetition is how a shared field set is spelled, so the gate is disagreement
/// rather than repetition.
#[test]
fn a_name_two_worlds_declare_identically_loads() {
    let config = QuillConfig::from_yaml(&quill_yaml().replace(
        "          SECRET:\n            declassify_on: { type: text }",
        "          SECRET:\n            declassify_on: { type: text }\n            controlled_by: { type: text }",
    ))
    .expect("an identically-repeated variant field loads");
    let doc = Document::parse(
        "~~~\n$quill: variant_probe@0.1.0\nclassification:\n  value: SECRET\n  controlled_by: SAF/AA\n  declassify_on: 20301231\n~~~\n",
    )
    .expect("parses")
    .document;
    let data = config
        .compile_data(&doc, test_date())
        .expect("compile_data succeeds");
    assert_eq!(
        data["classification"]["controlled_by"]["text"],
        json!("SAF/AA")
    );
}

/// A world may open where the position's own live shape is the schema's. A
/// typed dictionary qualifies at any depth; an element, a column and a cell do
/// not, and an object inherits their ban rather than laundering it.
#[test]
fn a_world_opens_in_a_dictionary_and_nowhere_else_below_a_card() {
    load(
        r#"    o:
      type: object
      properties:
        c:
          type: enum
          values: [A]
          variants:
            A:
              x: { type: text }
"#,
    )
    .expect("a dictionary's property opens a world");

    // Each ban reaches through an object, so the position a message names is the
    // one that carries it rather than the dictionary that laundered it.
    for (position, fields) in [
        (
            "an array element",
            r#"    a:
      type: array
      items:
        type: object
        properties:
          c:
            type: enum
            values: [A]
            variants:
              A:
                x: { type: text }
"#,
        ),
        (
            "a matrix column",
            r#"    m:
      type: matrix
      members:
        one: One
      properties:
        c:
          type: enum
          values: [A]
          variants:
            A:
              x: { type: text }
"#,
        ),
        (
            "another variant's field",
            r#"    c:
      type: enum
      values: [P]
      variants:
        P:
          o:
            type: object
            properties:
              d:
                type: enum
                values: [A]
                variants:
                  A:
                    x: { type: text }
"#,
        ),
    ] {
        let err = load_error(fields);
        assert!(
            err.contains("quill::variant_placement") && err.contains(position),
            "{position}: {err}"
        );
    }
}

/// The container is a closed shape: the live world arrives complete and
/// blank-filled, so an unguarded read inside the branch a plate writes is
/// total, and a dormant world's payload never reaches the plate.
#[test]
fn the_plate_carries_exactly_the_live_world() {
    for (fields, want) in [
        ("", json!({ "value": "" })),
        ("classification:\n  value:\n", json!({ "value": "" })),
        (
            "classification:\n  value: CUI\n",
            json!({ "value": "CUI", "controlled_by": text(""), "category": text("") }),
        ),
        (
            "classification:\n  value: UNCLASSIFIED\n  controlled_by: SAF/AA\n",
            json!({ "value": "UNCLASSIFIED" }),
        ),
        (
            "classification: SECRET\n",
            json!({ "value": "SECRET", "declassify_on": text("") }),
        ),
    ] {
        assert_eq!(plate(&doc(fields)), want, "{fields}");
    }
}

#[test]
fn the_discriminant_falls_to_the_default_and_carries_its_world() {
    let yaml = quill_yaml().replace(
        "        default: \"\"\n        variants:",
        "        default: CUI\n        variants:",
    );
    let data = QuillConfig::from_yaml(&yaml)
        .unwrap()
        .compile_data(&doc(""), test_date())
        .unwrap();
    assert_eq!(
        data["classification"],
        json!({ "value": "CUI", "controlled_by": text(""), "category": text("") })
    );
}

/// Flipping a discriminant in an editor must not cost the author their answers,
/// and must not hand them a document that refuses to render.
#[test]
fn a_stranded_value_is_kept_and_warned_never_gated() {
    let document = doc("classification:\n  value: UNCLASSIFIED\n  controlled_by: SAF/AA\n");
    let diags = quill().validate(&document);
    let stranded = diags
        .iter()
        .find(|d| d.code.as_deref() == Some("validation::out_of_variant"))
        .expect("out_of_variant warning");
    assert_eq!(stranded.severity, crate::error::Severity::Warning);
    assert_eq!(
        stranded.path.as_deref(),
        Some("document.classification.controlled_by")
    );
    assert_eq!(stranded.args["variant"], json!("CUI"));
    // Kept in the document…
    assert_eq!(
        document
            .document_card()
            .payload()
            .get("classification")
            .unwrap()
            .as_json()["controlled_by"],
        json!("SAF/AA")
    );
    // …and dropped from the wire.
    assert_eq!(plate(&document), json!({ "value": "UNCLASSIFIED" }));
}

/// The live world's fields still type-check; a dormant world's do not, since
/// nothing downstream reads them.
#[test]
fn only_the_live_worlds_fields_are_type_checked() {
    let bad_live = codes(&doc(
        "classification:\n  value: CUI\n  controlled_by: [1, 2]\n",
    ));
    assert!(
        bad_live
            .iter()
            .any(|(code, path)| code == "validation::type_mismatch"
                && path == "document.classification.controlled_by")
    );

    let bad_dormant = codes(&doc(
        "classification:\n  value: UNCLASSIFIED\n  controlled_by: [1, 2]\n",
    ));
    assert!(
        !bad_dormant
            .iter()
            .any(|(code, _)| code == "validation::type_mismatch")
    );
}

/// `schema()` is the declaration view and emits what the author wrote, so a
/// round-trip through it re-loads.
#[test]
fn the_declaration_schema_round_trips_through_a_reload() {
    let emitted = config().schema();
    let reloaded = QuillConfig::from_yaml(
        &serde_json::to_string(&json!({
            "quill": {
                "name": "variant_probe",
                "version": "0.1.0",
                "backend": "typst",
                "description": "Enum variant probe",
            },
            "schema": emitted,
        }))
        .unwrap(),
    )
    .expect("the declaration view reloads");
    assert_eq!(reloaded.schema(), emitted);
}

/// A container-shaped `default:` is refused at load, and the diagnostic names
/// the discriminant spelling that works.
#[test]
fn a_container_shaped_schema_literal_is_a_load_error() {
    let yaml = concat!(
        "quill:\n",
        "  name: variant_literal\n",
        "  version: \"0.1.0\"\n",
        "  backend: typst\n",
        "  description: probe\n",
        "schema:\n",
        "  document:\n",
        "    fields:\n",
        "      classification:\n",
        "        type: enum\n",
        "        values: [UNCLASSIFIED, CUI]\n",
        "        default: { value: CUI, note: \"A **bold** note\" }\n",
        "        variants:\n",
        "          CUI:\n",
        "            note: { type: richtext, shape: blocks }\n",
    );
    let err = QuillConfig::from_yaml_with_warnings(yaml).unwrap_err();
    let diag = err
        .iter()
        .find(|d| d.code.as_deref() == Some("quill::default_type_mismatch"))
        .unwrap_or_else(|| panic!("a container-shaped `default:` is a load error, got: {err:?}"));
    assert!(
        diag.hint
            .as_deref()
            .is_some_and(|h| h.contains("default: UNCLASSIFIED")),
        "the hint names the discriminant spelling, got: {:?}",
        diag.hint
    );
}

/// A quill supplies no images, and one under `variants:` is no exception.
#[test]
fn a_literal_naming_an_image_under_a_variant_is_refused() {
    let refused = |seed: &str, example: &str| {
        let yaml = format!(
            r#"
quill: {{ name: pictured, version: 0.1.0, backend: typst, description: x }}
schema:
  entry:
{seed}    fields:
      kind:
        type: enum
        values: [A, B]
{example}        variants:
          A:
            photo: {{ type: image }}
"#
        );
        let errors = QuillConfig::from_yaml_with_warnings(&yaml).expect_err("refused at load");
        let codes = errors.into_iter().filter_map(|d| d.code);
        codes.collect::<Vec<_>>()
    };
    const NAMED: &str = "{ value: A, photo: a.png }";
    assert_eq!(
        refused(&format!("    seed: {{ kind: {NAMED} }}\n"), ""),
        ["quill::image_literal"]
    );
    assert_eq!(
        refused("", &format!("        example: {NAMED}\n")),
        ["quill::image_literal"]
    );
}
