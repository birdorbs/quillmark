//! `bibliography:` on `document`, the slot every card's citations read.
use super::*;
use crate::document::Document;
use serde_json::json;

const DECLARED: &str = r#"
schema:
  document:
    bibliography:
      description: The works cited.
      example: "@book{kepler1619, title={Harmonices Mundi}}"
    fields:
      subject: { type: text }
"#;

const UNDECLARED: &str = "\nschema:\n  document:\n    fields:\n      subject: { type: text }\n";

const CITING: &str = "~~~yaml\n$quill: q@1.0\n$bibliography: \"@book{a, title={A}}\"\n~~~\n";
const PLAIN: &str = "~~~yaml\n$quill: q@1.0\n~~~\n";

fn quill(schema: &str) -> Quill {
    quill_from_yaml(&with_header(schema))
}

fn parsed(markdown: &str) -> Document {
    Document::parse(markdown).unwrap().document
}

#[test]
fn the_plate_reads_it_where_the_quill_declares_it() {
    let today = crate::quill::CalendarDate::new(2026, 1, 1).unwrap();
    let plate = |schema: &str, markdown: &str| {
        quill(schema)
            .config()
            .compile_data(&parsed(markdown), today)
            .unwrap()
    };
    assert_eq!(
        plate(DECLARED, CITING)["$bibliography"],
        "@book{a, title={A}}"
    );
    assert_eq!(
        plate(DECLARED, PLAIN).get("$bibliography"),
        Some(&json!(null))
    );
    assert_eq!(plate(UNDECLARED, CITING).get("$bibliography"), None);
}

#[test]
fn one_the_quill_does_not_declare_is_kept_and_warned_of() {
    let quill = quill(UNDECLARED);
    let mut doc = parsed(CITING);
    let warned: Vec<_> = quill
        .validate(&doc)
        .into_iter()
        .map(|d| (d.code.unwrap(), d.path.unwrap()))
        .collect();
    assert_eq!(
        warned,
        [(
            "validation::bibliography_disabled".to_string(),
            "document.bibliography".to_string()
        )]
    );
    quill.conform(&mut doc).unwrap();
    assert_eq!(doc, parsed(CITING));
    assert!(quill.validate(&parsed(PLAIN)).is_empty());
}

#[test]
fn a_key_without_its_dollar_is_pointed_at_the_slot() {
    let hint = |schema: &str, fields: &str| {
        let doc = parsed(&format!("~~~yaml\n$quill: q@1.0\n{fields}~~~\n"));
        let warned = quill(schema).validate(&doc);
        assert_eq!(warned.len(), 1, "{warned:?}");
        assert_eq!(warned[0].code.as_deref(), Some("validation::unknown_field"));
        warned[0].hint.clone().unwrap()
    };
    let bare = "bibliography: \"@book{a, title={A}}\"\n";
    assert!(hint(DECLARED, bare).contains("`$bibliography`"));
    assert!(!hint(UNDECLARED, bare).contains("`$bibliography`"));
    assert!(!hint(DECLARED, "bibliografy: x\n").contains("`$bibliography`"));
}

#[test]
fn it_is_the_documents_alone() {
    let errors = QuillConfig::from_yaml_with_warnings(&with_header(
        "\nschema:\n  document:\n    fields: {}\n  note:\n    bibliography:\n    fields: {}\n",
    ))
    .expect_err("a card kind declares one");
    assert!(
        has_code(&errors, "quill::invalid_card_schema"),
        "{errors:?}"
    );
}

#[test]
fn the_old_field_type_is_refused_with_the_slot() {
    for token in ["bibliography", "bibliography?"] {
        let errors =
            quill_with_field(&format!("    refs: {{ type: {token} }}\n")).expect_err("no type");
        assert!(errors[0].message.contains("on `document`"), "{errors:?}");
    }
}

#[test]
fn the_example_document_holds_the_example() {
    let doc = quill(DECLARED).example_document().expect("an example");
    assert_eq!(
        doc.bibliography(),
        Some("@book{kepler1619, title={Harmonices Mundi}}")
    );
    assert_eq!(quill(DECLARED).seed_document().bibliography(), None);
}

#[test]
fn an_authoring_document_carries_it_and_its_schema_describes_it() {
    let quill = quill(DECLARED);
    let doc = parsed(CITING);
    let authored = quill.to_authoring(&doc);
    assert_eq!(authored["bibliography"], "@book{a, title={A}}");
    assert_eq!(quill.from_authoring(&authored).unwrap().document, doc);
    let refused = quill
        .from_authoring(&json!({ "bibliography": [] }))
        .expect_err("not text");
    assert!(refused[0].message.contains("BibTeX"), "{refused:?}");

    let slot = &quill.config().authoring_schema()["properties"]["bibliography"];
    assert_eq!(slot["description"], "The works cited.");
    let none = self::quill(UNDECLARED).config().authoring_schema();
    assert_eq!(none["properties"]["bibliography"]["maxLength"], 0);

    let declared = &quill.config().schema()["document"]["bibliography"];
    assert_eq!(declared["description"], "The works cited.");
    let undeclared = self::quill(UNDECLARED).config().schema();
    assert!(undeclared["document"].get("bibliography").is_none());
}
