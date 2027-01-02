//! The value step: turn a value-free [`BoundWidget`] plus the document's
//! [`Plate`] into a stamp-spine [`FieldSpec`]. Kind, options, tooltip
//! and geometry are already resolved by [`crate::bind`]; so is multiline, which
//! the value can only widen.
//!
//! An address the document does not fill, such as a row past the last or a
//! variant's field while another member is chosen, renders blank.

use quillmark_content::view::plaintext;
use quillmark_core::plate::{Field, Node, Plate, Value};
use quillmark_pdf::{CHECKBOX_ON_STATE, FieldSpec, FieldType};

use crate::bind::BoundWidget;

/// Build a [`FieldSpec`] for `widget`, reading its bound value from `plate`.
///
/// A text value holding a newline makes its widget multiline whatever the
/// schema said: an array, or a `text` of several lines. The
/// appearance stream stacks the lines, and a single-line widget shows a viewer
/// one, so the rule reads the string the widget draws. A value past the
/// widget's character cap stamps without `/MaxLen`, which would otherwise
/// leave a viewer to cut the value the document holds; the count is the
/// viewer's, UTF-16 units of the drawn string, since a non-ASCII `/V` is
/// UTF-16BE.
pub fn field_spec(widget: &BoundWidget, plate: &Plate<'_>) -> FieldSpec {
    let mut spec = FieldSpec::new(
        widget.name.clone(),
        widget.page,
        widget.rect,
        widget.field_type.clone(),
    );
    let bound = widget.schema_field.as_deref();
    spec.value = bound
        .and_then(|address| plate.node(address))
        .and_then(|node| widget_value(&widget.field_type, answer(node)));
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

/// What a widget can show of a plate value.
enum Answer<'p> {
    Unanswered,
    /// Typed text, empty for a blank value.
    Text(String),
    Tick(bool),
    /// An enum's member, `""` for the blank.
    Choice(&'p str),
}

fn answer<'p>(node: Node<'p, '_>) -> Answer<'p> {
    let field = match node {
        Node::Field(field) => field,
        Node::Chosen(member) => return Answer::Choice(member),
        // A matrix member binds its presence.
        Node::Member(member) => return Answer::Tick(member.held),
    };
    match &field.value {
        Value::None => Answer::Unanswered,
        // An island has no plain text, so its slot is stripped, and the
        // session's `backend::declined_construct` warning names it.
        Value::Text(content) | Value::RichText(content) => Answer::Text(plaintext(content)),
        Value::Integer(n) | Value::Number(n) => Answer::Text(number_to_string(n)),
        Value::Date(date) => Answer::Text(date.map(|d| d.to_string()).unwrap_or_default()),
        Value::Boolean(on) => Answer::Tick(*on),
        Value::Enum(member) => Answer::Choice(member),
        Value::Array(elements) => lines(elements),
        // `bind::project_kind` binds no widget to one.
        Value::DateTime(_)
        | Value::Image(_)
        | Value::Variant { .. }
        | Value::Object(_)
        | Value::Matrix(_) => Answer::Unanswered,
    }
}

/// An array's elements one per line, an empty one as an empty line. An array
/// of nothing but empty elements is blank.
fn lines(elements: &[Field<'_>]) -> Answer<'static> {
    let lines: Vec<String> = elements
        .iter()
        .filter_map(|element| match answer(Node::Field(element)) {
            Answer::Text(line) => Some(line),
            Answer::Unanswered | Answer::Tick(_) | Answer::Choice(_) => None,
        })
        .collect();
    if lines.iter().all(String::is_empty) {
        return Answer::Unanswered;
    }
    Answer::Text(lines.join("\n"))
}

/// The `/V` a widget of `field_type` holds, `None` for a blank one. A radio
/// button takes the enum's value whichever button it is, since every button of
/// the field holds the one value and is checked where it names it. A dropdown
/// lists the blank, so it holds `""` for one.
fn widget_value(field_type: &FieldType, answer: Answer<'_>) -> Option<String> {
    match (field_type, answer) {
        (FieldType::Text { .. }, Answer::Text(text)) => Some(text).filter(|t| !t.is_empty()),
        (FieldType::Checkbox, Answer::Tick(on)) => on.then(|| CHECKBOX_ON_STATE.to_string()),
        (FieldType::Radio { .. }, Answer::Choice(member)) => {
            (!member.is_empty()).then(|| member.to_string())
        }
        (FieldType::Choice { options }, Answer::Choice(member)) => options
            .iter()
            .any(|option| option == member)
            .then(|| member.to_string()),
        (
            FieldType::Text { .. }
            | FieldType::Checkbox
            | FieldType::Radio { .. }
            | FieldType::Choice { .. }
            | FieldType::Signature,
            _,
        ) => None,
    }
}

/// Print a number as the Typst producer does, so both backends bind
/// identical text. `Number::to_string` keeps the JSON literal form (`42.0` →
/// `"42.0"`), but Typst decodes to `Int`/`Float` and prints via Rust `Display`,
/// dropping the trailing `.0`; float-backed numbers take that path here.
fn number_to_string(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if n.is_f64() => f.to_string(),
        _ => n.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quillmark_core::document::Document;
    use quillmark_core::quill::{CalendarDate, FileTreeNode, Quill};

    const YAML: &str = "\
quill: { name: form, version: 0.1.0, backend: acroform, description: f }
schema:
  document:
    fields:
      name: { type: text }
      address: { type: text, shape: lines }
      comments: { type: array, items: { type: text } }
      rows:
        type: array
        items: { type: object, properties: { org: { type: text } } }
      score: { type: number }
      count: { type: 'integer?' }
      signed: { type: date }
      agree: { type: boolean }
      color: { type: enum, values: [red, green] }
      level:
        type: enum
        values: [LOW, HIGH]
        variants:
          HIGH: { poc: { type: text } }
      quals:
        type: matrix
        members: { flight_cc: Flight, dco: DCO, cyber: Cyber }
        properties: { detail: { type: text } }
";

    fn text() -> FieldType {
        FieldType::Text { multiline: false }
    }

    fn widget(schema_field: &str, field_type: FieldType) -> BoundWidget {
        BoundWidget {
            name: schema_field.to_uppercase(),
            schema_field: Some(schema_field.to_string()),
            page: 0,
            rect: [72.0, 700.0, 300.0, 720.0],
            field_type,
            tooltip: None,
            max_len: None,
        }
    }

    /// The spec of `widget` over a document whose fields are `fields`, as YAML.
    fn spec(widget: &BoundWidget, fields: &str) -> FieldSpec {
        let contents = YAML.as_bytes().to_vec();
        let yaml = ("Quill.yaml".to_string(), FileTreeNode::File { contents });
        let files = std::iter::once(yaml).collect();
        let quill = Quill::from_tree(FileTreeNode::Directory { files }).expect("a quill");
        let source = format!("~~~yaml\n$quill: form\n{fields}\n~~~\n");
        let doc = Document::parse(&source).expect("parses").document;
        let today = CalendarDate::new(2026, 3, 14).expect("a day");
        field_spec(widget, &quill.plate(&doc, today).expect("a plate"))
    }

    fn value(schema_field: &str, field_type: FieldType, fields: &str) -> Option<String> {
        spec(&widget(schema_field, field_type), fields).value
    }

    #[test]
    fn a_text_box_prints_each_typed_value_and_nothing_for_a_blank() {
        for (address, fields, printed) in [
            ("name", "name: Dwight *Space*", Some("Dwight *Space*")),
            ("name", "name: ''", None),
            ("name", "", None),
            ("signed", "signed: 2026-01-02", Some("2026-01-02")),
            ("signed", "", None),
            ("score", "score: 42.0", Some("42")),
            ("score", "score: 1e10", Some("10000000000")),
            ("score", "score: 42.5", Some("42.5")),
            ("count", "count: 7", Some("7")),
            ("count", "", None),
            ("comments.1", "comments: [one, two]", Some("two")),
            ("comments.9", "comments: [one, two]", None),
            ("rows.0.org", "rows: [{ org: AFRL }]", Some("AFRL")),
            ("rows.1.org", "rows: [{ org: AFRL }]", None),
            ("level.poc", "level: { value: HIGH, poc: Kim }", Some("Kim")),
            ("level.poc", "level: { value: LOW, poc: Kim }", None),
            (
                "quals.dco.detail",
                "quals: { dco: { detail: x } }",
                Some("x"),
            ),
            ("quals.cyber.detail", "quals: { dco: { detail: x } }", None),
        ] {
            let got = value(address, text(), fields);
            assert_eq!(got.as_deref(), printed, "{address} of `{fields}`");
        }
    }

    #[test]
    fn an_array_prints_one_element_a_line_and_an_empty_one_as_an_empty_line() {
        let comments = |list: &str| value("comments", text(), &format!("comments: {list}"));
        assert_eq!(comments("[a, '', b]").as_deref(), Some("a\n\nb"));
        assert_eq!(comments("['', '']"), None);
        assert_eq!(comments("[]"), None);
    }

    #[test]
    fn a_checkbox_reads_a_boolean_or_a_members_presence() {
        let fields = "agree: true\nquals: { flight_cc: { detail: x }, dco: true }";
        for (address, fields, checked) in [
            ("agree", fields, true),
            ("agree", "agree: false", false),
            ("agree", "", false),
            ("quals.flight_cc", fields, true),
            ("quals.dco", fields, true),
            ("quals.cyber", fields, false),
        ] {
            let got = value(address, FieldType::Checkbox, fields);
            assert_eq!(got.is_some(), checked, "{address} of `{fields}`");
        }
    }

    #[test]
    fn a_dropdown_holds_the_blank_and_a_radio_button_does_not() {
        let options = ["", "red", "green", "LOW", "HIGH"]
            .map(String::from)
            .to_vec();
        let dropdown = || FieldType::Choice {
            options: options.clone(),
        };
        let radio = || FieldType::Radio { on: "red".into() };
        for (address, fields, chosen) in [
            ("color", "color: green", "green"),
            ("level.value", "level: HIGH", "HIGH"),
        ] {
            assert_eq!(value(address, dropdown(), fields).as_deref(), Some(chosen));
            assert_eq!(value(address, radio(), fields).as_deref(), Some(chosen));
            assert_eq!(value(address, dropdown(), "").as_deref(), Some(""));
            assert_eq!(value(address, radio(), ""), None);
        }
    }

    #[test]
    fn a_value_carrying_a_newline_reaches_the_stamp_multiline() {
        let multiline = |field: &str, fields: &str| {
            matches!(
                spec(&widget(field, text()), fields).field_type,
                FieldType::Text { multiline: true }
            )
        };
        assert!(multiline("address", "address: \"1 Main St\\nSpringfield\""));
        assert!(multiline("comments", "comments: [a, b]"));
        assert!(!multiline("address", "address: 1 Main St"));
    }

    #[test]
    fn a_value_past_the_cap_stamps_without_max_len() {
        let capped = BoundWidget {
            max_len: Some(5),
            ..widget("name", text())
        };
        let max_len = |name: &str| spec(&capped, &format!("name: {name}")).max_len;
        assert_eq!(max_len("Pam"), Some(5));
        assert_eq!(max_len("Pam B"), Some(5), "at the cap");
        assert_eq!(
            max_len("Dwight Space"),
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
