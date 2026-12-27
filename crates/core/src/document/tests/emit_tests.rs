//! Emission: the fixed points the codecs claim, over the fixture corpus and
//! over the shapes no fixture carries.

use crate::document::Document;
use crate::document::tests::{collect_md_files, fixtures_root};

/// Every fixture document, through the three fixed points at once.
#[test]
fn every_fixture_document_holds_the_codecs_fixed_points() {
    let mut paths = Vec::new();
    collect_md_files(&fixtures_root(), &mut paths);
    assert!(!paths.is_empty(), "no fixture documents found");

    let mut checked = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for path in &paths {
        let label = path.display().to_string();
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
        };
        // A bundled README carries no root fields block, so it is not a
        // document and has nothing to hold.
        let Ok(a) = Document::parse(&src).map(|p| p.document) else {
            continue;
        };

        let emitted = a.to_markdown();
        let b = match Document::parse(&emitted) {
            Ok(p) => p.document,
            Err(e) => {
                failures.push(format!(
                    "{label}: the emission does not parse: {e}\n{emitted}"
                ));
                continue;
            }
        };
        if a != b {
            failures.push(format!(
                "{label}: emit∘parse is not the identity\n{emitted}"
            ));
        }
        if b.to_markdown() != emitted {
            failures.push(format!("{label}: a second emission differs\n{emitted}"));
        }

        let json = serde_json::to_string(&a).expect("a document serializes");
        let restored: Document = serde_json::from_str(&json).expect("and deserializes");
        if restored.to_markdown() != emitted {
            failures.push(format!(
                "{label}: the storage DTO round trip emits different markdown\n{emitted}"
            ));
        }
        checked += 1;
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    assert!(checked > 0, "every fixture was skipped");
}

/// A document whose root carries `fields` in order, stored as given.
fn doc_with(fields: &[(&str, serde_json::Value)]) -> Document {
    let mut doc = Document::new("test".parse().unwrap());
    for (key, value) in fields {
        doc.unchecked()
            .store_field(
                None,
                key,
                crate::value::QuillValue::from_json(value.clone()),
            )
            .unwrap();
    }
    doc
}

/// Emit projects a canonical content object through the markdown exporter, so an
/// indented plaintext sample survives the re-parse only if the projection escapes
/// what markdown strips at a line's edges.
#[test]
fn an_indented_text_field_survives_emit_and_reparse() {
    let text = "    indented\nplain\ntrailing   ";
    let content = quillmark_content::markdown::from_plaintext(text);
    let md = doc_with(&[("sample", content.to_value())]).to_markdown();
    let back = Document::parse(&md).expect("re-parses").document;
    let projected = back
        .document_card()
        .payload()
        .get("sample")
        .and_then(|v| v.as_str())
        .expect("the field projected to a markdown string");
    assert_eq!(
        quillmark_content::view::plaintext(
            &quillmark_content::markdown::from_markdown(projected)
                .expect("the projection re-imports")
                .content
        ),
        text,
        "indented plaintext lost in emit:\n{md}"
    );
}

/// A nested content cell emits its projected scalar. `$ext` is no field value:
/// nothing converts a projection there back, so its content stays structural.
#[test]
fn a_nested_content_cell_projects_and_ext_content_does_not() {
    use crate::value::QuillValue;

    let content = quillmark_content::markdown::from_markdown("and **this**")
        .unwrap()
        .content
        .to_value();
    let meta = QuillValue::from_json(serde_json::json!({ "blurb": content.clone() }));

    let mut doc = Document::new("q@1.0.0".parse().expect("reference"));
    doc.unchecked()
        .store_field(None, "meta", meta)
        .expect("stores");
    let mut ext = serde_json::Map::new();
    ext.insert("host".to_string(), content.clone());
    doc.document_card_mut().store_ext(ext).expect("ext stores");

    let md = doc.to_markdown();
    assert!(md.contains("  blurb: and **this**\n"), "{md}");
    let back = Document::parse(&md).expect("re-parses").document;
    assert_eq!(back.document_card().ext().unwrap()["host"], content, "{md}");
}
