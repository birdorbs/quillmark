//! [`quillmark::Quill::validate`], the editor-facing validation surface.

use quillmark::{Document, Quill, Severity};

mod common;

fn quill_from_yaml(yaml: &str) -> Quill {
    common::quill_from_files(&[("Quill.yaml", yaml)])
}

const SIMPLE: &str = r#"
quill:
  name: validate_test
  version: "1.0.0"
  backend: typst
  description: Validate surface test

schema:
  main:
    fields:
      title:
        type: text

  note:
    fields:
      label:
        type: text
"#;

#[test]
fn validate_warns_on_unknown_card_kind_naming_the_declared_ones() {
    let quill = quill_from_yaml(SIMPLE);
    let md = "~~~card-yaml\n$quill: validate_test\n$kind: main\ntitle: \"T\"\n~~~\n\n\
              ~~~card-yaml\n$kind: ghost\nbody: \"B\"\n~~~\n";
    let doc = Document::parse(md).unwrap().document;

    let diags = quill.validate(&doc);
    let diag = diags
        .iter()
        .find(|d| d.code.as_deref() == Some("validation::unknown_card"))
        .expect("expected validation::unknown_card");
    assert_eq!(diag.severity, Severity::Warning);
    assert_eq!(diag.path.as_deref(), Some("cards[0]"));
    assert_eq!(diag.args.get("card"), Some(&serde_json::json!("ghost")));
    assert_eq!(diag.args.get("allowed"), Some(&serde_json::json!(["note"])));
}

/// The render floor's leniencies, one per row of the type table. A value the
/// floor adopts is valid; `validate` and the render door give one verdict.
const LENIENT: &str = r#"
quill:
  name: lenient
  version: "1.0.0"
  backend: typst
  description: Render-floor leniencies

schema:
  main:
    fields:
      caption:
        type: array
        items:
          type: text
      verified:
        type: boolean
      count:
        type: integer
      ratio:
        type: number
      heading:
        type: text
      grade:
        type: enum
        values: [alpha, beta]
      signed_on:
        type: date
      prose:
        type: richtext
        shape: blocks
      literal:
        type: text
        shape: lines
"#;

fn lenient_doc(fields: &str) -> Document {
    let md = format!("~~~card-yaml\n$quill: lenient\n$kind: main\n{fields}~~~\n");
    Document::parse(&md).unwrap().document
}

#[test]
fn validate_accepts_every_value_the_render_floor_adopts() {
    let quill = quill_from_yaml(LENIENT);
    let doc = lenient_doc(
        "caption: DEPARTMENT OF THE AIR FORCE\n\
         verified: 1\n\
         count: \"3\"\n\
         ratio: \"1.5\"\n\
         heading: [ONE LINE]\n\
         grade: alpha\n\
         signed_on: [\"2026-08-25\"]\n\
         prose: 7\n\
         literal: true\n",
    );

    let diags = quill.validate(&doc);
    assert!(
        diags.is_empty(),
        "every value here is one the render floor adopts; got: {:?}",
        diags.iter().map(|d| (&d.code, &d.path)).collect::<Vec<_>>()
    );
    assert!(quill.dry_run(&doc).is_ok(), "and the render door agrees");
}

#[test]
fn validate_refuses_what_the_render_floor_refuses() {
    let quill = quill_from_yaml(LENIENT);
    for (field, authored) in [
        ("count", "count: not-a-number\n"),
        // A content field rests in an object and an `integer` in an integer
        // literal, so only the floor's conformance separates these from valid
        // values.
        ("prose", "prose:\n  prose: older\n"),
        ("literal", "literal:\n  prose: older\n"),
        ("count", "count: 18446744073709551615\n"),
    ] {
        let doc = lenient_doc(authored);
        let diags = quill.validate(&doc);
        let path = format!("main.{field}");
        assert!(
            diags.iter().any(|d| {
                d.code.as_deref() == Some("validation::type_mismatch")
                    && d.path.as_deref() == Some(&path[..])
            }),
            "{authored:?}: {diags:?}"
        );
        assert!(quill.dry_run(&doc).is_err(), "{authored:?} does not render");
    }
}
