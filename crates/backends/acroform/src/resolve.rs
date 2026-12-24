//! The value step: turn a value-free [`BoundWidget`] plus the document's
//! [`PlateData`] into a stamp-spine [`FieldSpec`]. Kind, options, tooltip and
//! geometry are already resolved by [`crate::bind`]; so is multiline, which the
//! value can only widen.
//!
//! A widget binds the field a plate address names (`field`, `field.0`,
//! `field.sub`) or the tick a matrix member's address names. An address the
//! document does not fill renders blank.

use quillmark_core::plate::{PlateData, PlateValue};
use quillmark_pdf::{CHECKBOX_ON_STATE, FieldSpec, FieldType};

use crate::bind::BoundWidget;

/// Build a [`FieldSpec`] for `widget`, resolving its bound value from `data`.
///
/// A text value holding a newline makes its widget multiline whatever the
/// schema said: a richtext of two paragraphs, an array, a block scalar. The
/// appearance stream stacks the lines, and a single-line widget shows a viewer
/// one, so the rule reads the string the widget draws. A value past the
/// widget's character cap stamps without `/MaxLen`, which would otherwise
/// leave a viewer to cut the value the document holds; the count is the
/// viewer's, UTF-16 units of the drawn string, since a non-ASCII `/V` is
/// UTF-16BE.
pub fn field_spec(widget: &BoundWidget, data: &PlateData<'_>) -> FieldSpec {
    let mut spec = FieldSpec::new(
        widget.name.clone(),
        widget.page,
        widget.rect,
        widget.field_type.clone(),
    );
    spec.value = resolve_value(&widget.field_type, widget.schema_field.as_deref(), data);
    if let (FieldType::Text { multiline }, Some(value)) = (&mut spec.field_type, &spec.value)
        && value.contains('\n')
    {
        *multiline = true;
    }
    spec.max_len = widget.max_len.filter(|max| {
        spec.value
            .as_deref()
            .is_none_or(|v| v.encode_utf16().count() <= *max as usize)
    });
    spec.schema_field = widget.schema_field.clone();
    spec.tooltip = widget.tooltip.clone();
    spec
}

/// `None` renders a blank widget: unbound, absent/null, signature, empty text,
/// unchecked checkbox, or a choice value matching no option. A radio button
/// takes the enum's value whichever button it is, since every button of the
/// field holds the one value and is checked where it names it.
fn resolve_value(
    field_type: &FieldType,
    schema_field: Option<&str>,
    data: &PlateData<'_>,
) -> Option<String> {
    let address = schema_field?;
    let value = data.field(address).map(|field| &field.value);
    match field_type {
        FieldType::Text { .. } => typed_text(value?),
        FieldType::Checkbox => match value {
            Some(value) => *value == PlateValue::Boolean(true),
            None => member_held(address, data),
        }
        .then(|| CHECKBOX_ON_STATE.to_string()),
        FieldType::Radio { .. } => typed_text(value?),
        // A choice binds only a value that is one of its options.
        FieldType::Choice { options } => {
            element_text(value?).filter(|text| options.iter().any(|option| option == text))
        }
        FieldType::Signature => None,
    }
}

/// Whether `address` names a matrix member the document ticks.
fn member_held(address: &str, data: &PlateData<'_>) -> bool {
    let matrix = address
        .rsplit_once('.')
        .and_then(|(matrix, _)| data.field(matrix));
    match matrix.map(|field| &field.value) {
        Some(PlateValue::Matrix(members)) => members.iter().any(|m| m.held && m.address == address),
        _ => false,
    }
}

/// Stringify a number as the Typst producer does, so both backends bind
/// identical text. `Number::to_string` keeps the JSON literal form (`42.0` →
/// `"42.0"`), but Typst decodes to `Int`/`Float` and prints via Rust `Display`,
/// dropping the trailing `.0`; float-backed numbers take that path here.
fn number_to_string(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if n.is_f64() => f.to_string(),
        _ => n.to_string(),
    }
}

/// The text a box shows for `value`. An empty array element joins as an empty
/// line; a value with no text at all becomes `None`, so the widget carries no
/// `/V`.
fn typed_text(value: &PlateValue<'_>) -> Option<String> {
    match value {
        PlateValue::Array(elements) => {
            let lines: Vec<String> = elements
                .iter()
                .filter_map(|element| element_text(&element.value))
                .collect();
            lines
                .iter()
                .any(|l| !l.is_empty())
                .then(|| lines.join("\n"))
        }
        _ => element_text(value).filter(|s| !s.is_empty()),
    }
}

/// Display text for one scalar. An empty string survives here and is blanked by
/// the caller, which also handles array elements.
fn element_text(value: &PlateValue<'_>) -> Option<String> {
    match value {
        PlateValue::Content(content) => Some(quillmark_content::view::plaintext(content)),
        PlateValue::Number(n) => Some(number_to_string(n)),
        PlateValue::Boolean(b) => Some(b.to_string()),
        PlateValue::Enum(member) => Some(member.clone()),
        PlateValue::Date(date) => Some(date.map(|d| d.to_string()).unwrap_or_default()),
        // A container's cells bind at their own addresses, and an acroform quill
        // declares none of the other types.
        PlateValue::Unanswered
        | PlateValue::Array(_)
        | PlateValue::Object(_)
        | PlateValue::Variant { .. }
        | PlateValue::Matrix(_)
        | PlateValue::DateTime(_)
        | PlateValue::Image(_)
        | PlateValue::Bibliography(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quillmark_core::quill::QuillConfig;
    use serde_json::{Value, json};

    const QUILL: &str = "\
quill: { name: t, version: 0.1.0, backend: acroform, description: t }
schema:
  main:
    fields:
      full_name: { type: text }
      address: { type: text, shape: lines }
      comments: { type: array, items: { type: text } }
      agree: { type: boolean }
      decline: { type: boolean }
      color: { type: enum, values: [red, green, purple] }
      score: { type: number }
      signed: { type: date }
      quals:
        type: matrix
        members: { flight_cc: Flight CC, dco: DCO, cyber: Cyber }
        properties: { detail: { type: text } }
";

    /// `read` over the data of a document answering `data`.
    fn over<T>(data: Value, read: impl FnOnce(&PlateData<'_>) -> T) -> T {
        let (config, _) = QuillConfig::from_yaml_with_warnings(QUILL).expect("loads");
        read(&config.plate_data_from_json(&data).expect("typed"))
    }

    fn resolved(field_type: FieldType, field: &str, data: Value) -> Option<String> {
        over(data, |data| resolve_value(&field_type, Some(field), data))
    }

    fn text(field: &str, data: Value) -> Option<String> {
        resolved(FieldType::Text { multiline: false }, field, data)
    }

    #[test]
    fn text_binds_a_scalar_an_element_and_the_lines_of_an_array() {
        let comments = json!({ "comments": ["line one", "", "line two"] });
        assert_eq!(
            text("comments", comments.clone()).as_deref(),
            Some("line one\n\nline two")
        );
        assert_eq!(
            text("comments.2", comments.clone()).as_deref(),
            Some("line two")
        );
        assert_eq!(text("comments.9", comments), None);
        assert_eq!(
            text("full_name", json!({ "full_name": "Ada" })).as_deref(),
            Some("Ada")
        );
        assert_eq!(
            text("signed", json!({ "signed": "2026-07-03" })).as_deref(),
            Some("2026-07-03")
        );
    }

    #[test]
    fn number_stringification_matches_typst_producer() {
        for (score, printed) in [
            (json!(42), "42"),
            (json!(42.0), "42"),
            (json!(42.5), "42.5"),
            (json!(1e10), "10000000000"),
        ] {
            assert_eq!(
                text("score", json!({ "score": score })).as_deref(),
                Some(printed)
            );
        }
    }

    #[test]
    fn empty_and_absent_are_blank() {
        assert_eq!(text("full_name", json!({ "full_name": "" })), None);
        assert_eq!(text("comments", json!({ "comments": ["", ""] })), None);
        assert_eq!(text("comments", json!({ "comments": [] })), None);
        assert_eq!(text("signed", json!({ "signed": "" })), None);
        assert_eq!(text("full_name", json!({})), None);
    }

    #[test]
    fn unbound_and_signature_widgets_are_blank() {
        let data = json!({ "full_name": "Ada" });
        assert_eq!(
            resolved(FieldType::Signature, "full_name", data.clone()),
            None
        );
        over(data, |data| {
            let unbound = FieldType::Text { multiline: false };
            assert_eq!(resolve_value(&unbound, None, data), None);
        });
    }

    #[test]
    fn checkbox_reads_a_bool_or_a_members_presence() {
        let data = json!({
            "agree": true,
            "decline": false,
            "quals": { "flight_cc": { "detail": "x" }, "dco": {} },
        });
        for (field, checked) in [
            ("agree", true),
            ("decline", false),
            ("missing", false),
            ("quals.flight_cc", true),
            ("quals.dco", true),
            ("quals.cyber", false),
        ] {
            let on = resolved(FieldType::Checkbox, field, data.clone());
            assert_eq!(on.is_some(), checked, "{field}");
        }
    }

    #[test]
    fn choice_must_match_option() {
        let pick = |color: &str| {
            let options = vec!["red".to_string(), "green".to_string()];
            resolved(
                FieldType::Choice { options },
                "color",
                json!({ "color": color }),
            )
        };
        assert_eq!(pick("green").as_deref(), Some("green"));
        assert_eq!(pick("purple"), None);
    }

    fn text_widget(schema_field: &str) -> BoundWidget {
        BoundWidget {
            name: schema_field.to_uppercase(),
            schema_field: Some(schema_field.to_string()),
            page: 0,
            rect: [72.0, 700.0, 300.0, 720.0],
            field_type: FieldType::Text { multiline: false },
            tooltip: None,
            max_len: None,
        }
    }

    #[test]
    fn a_value_carrying_a_newline_reaches_the_stamp_multiline() {
        let data = json!({ "address": "1 Main St\nSpringfield", "full_name": "Ada Lovelace" });
        let multiline = |field: &str| {
            let spec = over(data.clone(), |data| field_spec(&text_widget(field), data));
            match spec.field_type {
                FieldType::Text { multiline } => multiline,
                other => panic!("{field}: {other:?}"),
            }
        };
        assert!(multiline("address"), "block scalar");
        assert!(
            !multiline("full_name"),
            "one line keeps the schema's answer"
        );
    }

    #[test]
    fn a_radio_button_is_checked_by_its_value_alone() {
        let button = |option: &str| BoundWidget {
            field_type: FieldType::Radio { on: option.into() },
            ..text_widget("color")
        };
        let checked = |option: &str, data: Value| {
            over(data, |data| field_spec(&button(option), data).is_checked())
        };
        assert!(checked("green", json!({ "color": "green" })));
        assert!(!checked("red", json!({ "color": "green" })));
        assert!(!checked("green", json!({ "color": "" })));
        assert!(!checked("green", json!({})));
    }

    #[test]
    fn a_value_past_the_cap_stamps_without_max_len() {
        let capped = BoundWidget {
            max_len: Some(5),
            ..text_widget("full_name")
        };
        let max_len = |name: &str| {
            over(json!({ "full_name": name }), |data| {
                field_spec(&capped, data).max_len
            })
        };
        assert_eq!(max_len("Ada"), Some(5));
        assert_eq!(max_len("Ada L"), Some(5), "at the cap");
        assert_eq!(
            max_len("Ada Lovelace"),
            None,
            "a viewer would cut the value"
        );
        assert_eq!(
            max_len("abcd\u{1F600}"),
            None,
            "a viewer counts UTF-16 units"
        );
    }
}
