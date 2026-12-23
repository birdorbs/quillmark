//! `min:` and `max:` on a number: part of the field's domain, so a value outside
//! them is refused wherever an enum's stray member is.

use super::*;
use serde_json::json;

fn load_error(field: &str) -> String {
    let yaml = with_header(&format!(
        "schema:\n  main:\n    fields:\n      f: {field}\n"
    ));
    let errors = QuillConfig::from_yaml_with_warnings(&yaml).expect_err(field);
    assert_eq!(errors.len(), 1, "{field}: {errors:?}");
    errors[0].code.clone().unwrap_or_default()
}

/// The verdict is the render door's too, on the value the floor builds: a
/// quoted number is judged as the number it reads as, at every depth.
#[test]
fn a_number_outside_its_bounds_is_refused_at_its_own_path() {
    let quill = quill_from_yaml(&with_header(
        r#"schema:
  main:
    fields:
      rate: { type: number, min: 0, max: 100 }
      low: { type: number, min: 0 }
      quoted: { type: integer, max: 5 }
      absent: { type: integer?, min: 1 }
      nulled: { type: integer, min: 1, default: 1 }
      big: { type: integer, max: 9007199254740992 }
      rows:
        type: array
        items:
          type: object
          properties:
            quantity: { type: integer, min: 1, default: 1 }
      status:
        type: enum
        values: [open, paid]
        variants:
          paid: { amount: { type: number, min: 0 } }
"#,
    ));
    let parse = |fields: &str| {
        Document::parse(&format!("~~~\n$quill: q@1.0\n$kind: main\n{fields}~~~\n"))
            .expect("parses")
            .document
    };

    let within = parse(
        "rate: 100\nlow: 0\nquoted: \"5\"\nnulled: null\nrows: [{ quantity: 1 }, {}]\n\
         status: { value: paid, amount: 0.0 }\n",
    );
    assert_eq!(quill.validate(&within), [], "each bound is allowed");
    quill
        .compile_data(&within, test_date())
        .expect("a document within its bounds renders");

    let outside = parse(
        "rate: 100.5\nlow: -50\nquoted: \"6\"\nbig: 9007199254740993\n\
         rows: [{ quantity: 1 }, { quantity: 0 }]\nstatus: { value: paid, amount: -1 }\n",
    );
    let refused = |diags: &[Diagnostic]| {
        let mut found: Vec<(String, serde_json::Value)> = diags
            .iter()
            .map(|d| {
                assert_eq!(d.code.as_deref(), Some("validation::out_of_range"));
                assert_eq!(d.severity, Severity::Error);
                (d.path.clone().unwrap_or_default(), json!(d.args))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    };
    let expected = [
        (
            "main.big",
            json!({ "value": 9007199254740993_i64, "max": 9007199254740992_i64 }),
        ),
        ("main.low", json!({ "value": -50, "min": 0 })),
        ("main.quoted", json!({ "value": 6, "max": 5 })),
        ("main.rate", json!({ "value": 100.5, "min": 0, "max": 100 })),
        ("main.rows[1].quantity", json!({ "value": 0, "min": 1 })),
        ("main.status.amount", json!({ "value": -1, "min": 0 })),
    ]
    .map(|(path, args)| (path.to_string(), args));
    assert_eq!(refused(&quill.validate(&outside)), expected);
    let render = quill
        .compile_data(&outside, test_date())
        .expect_err("the render door gives the same verdict");
    assert_eq!(refused(render.diagnostics()), expected);
}

/// Bounds are held to what the quill itself renders: its literals, and the `0`
/// an unanswered number falls to.
#[test]
fn a_quill_that_would_render_outside_its_own_bounds_fails_to_load() {
    for (field, code) in [
        (
            "{ type: number, max: 5, default: 6 }",
            "quill::default_out_of_range",
        ),
        (
            "{ type: number, max: 5, example: 6 }",
            "quill::example_out_of_range",
        ),
        (
            "{ type: array, default: [1, 6], items: { type: number, max: 5 } }",
            "quill::default_out_of_range",
        ),
        ("{ type: integer, min: 1 }", "quill::blank_out_of_range"),
        ("{ type: number, max: -1 }", "quill::blank_out_of_range"),
        (
            "{ type: matrix, members: { a: A }, properties: { n: { type: integer, min: 1 } } }",
            "quill::blank_out_of_range",
        ),
        (
            "{ type: integer, min: 3, max: 1 }",
            "quill::field_parse_error",
        ),
        ("{ type: integer, min: 0.5 }", "quill::field_parse_error"),
        ("{ type: number, min: low }", "quill::field_parse_error"),
    ] {
        assert_eq!(load_error(field), code, "{field}");
    }
}

/// The declaration view re-emits the bounds under the keys the author wrote, so
/// it loads again to the same field.
#[test]
fn bounds_round_trip_through_the_declaration_view() {
    let field = QuillValue::from_json(json!({
        "type": "number", "default": 1, "min": -0.5, "max": 10,
    }));
    let schema = FieldSchema::from_quill_value("f".into(), &field).expect("parses");
    assert_eq!(serde_json::to_value(&schema).unwrap(), *field.as_json());
}

/// A bound compares exactly past 2^53, where an `f64` rounds: an integer
/// against a float bound, and two integers past `i64`.
#[test]
fn a_bound_past_two_to_the_53_compares_exactly() {
    let number = |v: serde_json::Value| v.as_number().unwrap().clone();
    let range = |min: Option<serde_json::Value>, max: Option<serde_json::Value>| NumberRange {
        min: min.map(number),
        max: max.map(number),
    };
    let float_max = range(None, Some(json!(9007199254740992.0)));
    assert!(float_max.contains(&number(json!(9007199254740992_u64))));
    assert!(!float_max.contains(&number(json!(9007199254740993_u64))));
    let float_min = range(Some(json!(-9007199254740992.0)), None);
    assert!(!float_min.contains(&number(json!(-9007199254740993_i64))));
    let fraction = range(Some(json!(0.5)), Some(json!(1.5)));
    assert!(fraction.contains(&number(json!(1))));
    assert!(!fraction.contains(&number(json!(0))));
    assert!(!fraction.contains(&number(json!(2))));
    let int_max = range(None, Some(json!(u64::MAX - 1)));
    assert!(int_max.contains(&number(json!(u64::MAX - 1))));
    assert!(!int_max.contains(&number(json!(u64::MAX))));
    let float_value = range(Some(json!(9007199254740993_u64)), None);
    assert!(!float_value.contains(&number(json!(9007199254740992.0))));
    assert!(range(None, Some(json!(1e300))).contains(&number(json!(u64::MAX))));
    assert!(!range(Some(json!(1e300)), None).contains(&number(json!(u64::MAX))));
}
