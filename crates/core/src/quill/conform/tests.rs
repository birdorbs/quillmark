mod properties;
mod text_comments;

use serde_json::json;

use crate::document::StoredDocument;
use crate::quill::{quill_from_yaml, test_date};
use crate::{document::Document, quill::Quill, value::QuillValue};

const QUILL: &str = r#"
quill:
  name: conform_test
  version: "1.0.0"
  backend: typst
  description: Conform test
schema:
  document:
    body:
    fields:
      subject:
        type: richtext
      note:
        type: text
        shape: lines
      qty:
        type: integer
      tags:
        type: array
        items:
          type: richtext
          shape: blocks
      meta:
        type: object
        properties:
          label:
            type: text
            shape: lines
          blurb:
            type: richtext
            shape: blocks
      rows:
        type: array
        items:
          type: object
          properties:
            cell:
              type: richtext
              shape: blocks
  entry:
    body:
    fields:
      prose:
        type: richtext
        shape: blocks
      caption:
        type: text
        shape: lines
"#;

fn quill() -> Quill {
    quill_from_yaml(QUILL)
}

fn bytes(doc: &Document) -> String {
    serde_json::to_string(&StoredDocument::from(doc.clone())).expect("storage DTO serializes")
}

fn parse_bound(quill: &Quill, md: &str) -> (Document, Vec<crate::error::Diagnostic>) {
    let parsed = quill.parse(md).expect("the bound door parses");
    (parsed.document, parsed.warnings)
}

const MD: &str = "\
~~~yaml
$quill: conform_test@1.0.0
subject: Q3 **results**
note: a *literal* line
qty: 3
tags:
  - one **bold**
  - two
meta:
  label: keep *this*
  blurb: and **this**
rows:
  - cell: row **one**
~~~

Main body.

# entry ::

~~~yaml
prose: card **body**
caption: raw *text*
~~~

Entry body.
";

#[test]
fn rest_is_per_codec_at_every_depth() {
    let quill = quill();
    let (doc, _) = parse_bound(&quill, MD);
    let payload = doc.document_card().payload();

    assert!(payload.get("subject").unwrap().as_json().is_object());
    let note = payload.get("note").unwrap().as_json();
    assert_eq!(note["codec"], json!("plain"));
    assert_eq!(crate::quill::text_of(note), "a *literal* line");
    assert_eq!(payload.get("qty").unwrap().as_json(), &json!(3));

    let tags = payload.get("tags").unwrap().as_json();
    assert!(tags.as_array().unwrap().iter().all(|e| e.is_object()));
    let meta = payload.get("meta").unwrap().as_json();
    assert_eq!(
        crate::quill::text_of(meta.get("label").unwrap()),
        "keep *this*"
    );
    assert!(meta.get("blurb").unwrap().is_object());
    let rows = payload.get("rows").unwrap().as_json();
    assert!(rows[0]["cell"].is_object());

    let card = &doc.cards()[0];
    assert!(card.payload().get("prose").unwrap().as_json().is_object());
    assert_eq!(
        crate::quill::text_of(card.payload().get("caption").unwrap().as_json()),
        "raw *text*"
    );
}

#[test]
fn every_content_value_emits_its_source_and_the_bound_door_restores_it() {
    let quill = quill();
    let (doc, warnings) = parse_bound(&quill, MD);
    assert!(warnings.is_empty(), "{warnings:?}");

    let md = doc.to_markdown();
    for line in [
        "note: a *literal* line\n",
        "  - one **bold**\n",
        "  label: keep *this*\n",
        "  blurb: and **this**\n",
        "  - cell: row **one**\n",
    ] {
        assert!(md.contains(line), "missing {line:?}:\n{md}");
    }
    assert!(
        !md.contains("islands"),
        "a content tree reached the markdown:\n{md}"
    );

    let (back, warnings) = parse_bound(&quill, &md);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(bytes(&back), bytes(&doc));
}

#[test]
fn conform_preserves_comments_and_untouched_bytes() {
    let quill = quill();
    let md = "\
~~~yaml
$quill: conform_test@1.0.0
# a leading comment
note: plain text
meta:
  # a nested comment
  label: inner
~~~

Body.
";
    let (mut doc, _) = parse_bound(&quill, md);
    let before = bytes(&doc);
    let markdown_before = doc.to_markdown();
    assert!(
        markdown_before.contains("# a nested comment"),
        "comments survive the first conform: {markdown_before}"
    );
    quill.conform(&mut doc).expect("conform");
    assert_eq!(bytes(&doc), before);
    assert_eq!(doc.to_markdown(), markdown_before);
}

#[test]
fn wrong_quill_errors_before_any_mutation() {
    let quill = quill();
    let md = "~~~yaml\n$quill: other_quill\nsubject: hi\n~~~\n\nBody.";
    let mut doc = Document::parse(md).expect("transport parse").document;
    let before = bytes(&doc);
    let err = quill.conform(&mut doc).expect_err("name mismatch errors");
    assert_eq!(
        err.diagnostics()[0].code.as_deref(),
        Some("quill::name_mismatch")
    );
    assert_eq!(bytes(&doc), before, "the document is untouched");
    assert!(quill.parse(md).is_err(), "and the bound parse fails too");
}

#[test]
fn non_conforming_value_rests_authored_with_a_diagnostic() {
    let quill = quill();
    let md = "~~~yaml\n$quill: conform_test@1.0.0\nsubject: 42\n~~~\n\nBody.";
    let (doc, warnings) = parse_bound(&quill, md);
    let diag = warnings
        .iter()
        .find(|d| {
            d.code
                .as_deref()
                .is_some_and(|c| c.starts_with("conform::"))
        })
        .expect("a conform diagnostic");
    assert_eq!(diag.code.as_deref(), Some("conform::field_decode"));
    assert_eq!(diag.path.as_deref(), Some("document.subject"));
    assert_eq!(
        doc.document_card()
            .payload()
            .get("subject")
            .unwrap()
            .as_json(),
        &json!(42),
        "the value stays authored: no silent retype"
    );
    quill
        .compile_data(&doc, test_date())
        .expect("still renders");
    assert!(
        !quill
            .validate(&doc)
            .iter()
            .any(|d| d.severity == crate::error::Severity::Error),
        "and validates clean: the render floor accepts the scalar"
    );

    let mut legacy = doc;
    legacy
        .unchecked()
        .store_field(
            None,
            "subject",
            QuillValue::from_json(json!({ "prose": "older" })),
        )
        .unwrap();
    let before = bytes(&legacy);
    let diags = quill.conform(&mut legacy).expect("the quill matches");
    assert_eq!(diags[0].code.as_deref(), Some("conform::field_decode"));
    assert_eq!(
        bytes(&legacy),
        before,
        "the value is left exactly as stored"
    );
}

#[test]
fn a_0_124_0_row_migrates_then_converges() {
    let quill = quill();
    let line = |text: &str, marks: serde_json::Value| {
        json!({
            "islands": [],
            "lines": [{"containers": [], "kind": "para"}],
            "marks": marks,
            "text": text,
        })
    };
    let legacy = json!({
        "schema": "quillmark/document@0.124.0",
        "document": {
            "payload": { "items": [
                { "type": "quill", "value": "conform_test@1.0.0" },
                { "type": "kind", "value": "document" },
                { "type": "field", "key": "subject", "value": "Q3 **results**" },
                { "type": "field", "key": "note", "value": line("a *literal* line", json!([])) },
                { "type": "field", "key": "qty", "value": 3 },
            ]},
            "body": line("Main body.", json!([{"end": 9, "start": 5, "type": "strong"}]))
        },
        "cards": [{
            "payload": { "items": [
                { "type": "kind", "value": "entry" },
                { "type": "field", "key": "prose", "value": "card **body**" },
            ]},
            "body": line("Entry body.", json!([]))
        }]
    })
    .to_string();

    let mut doc = Document::try_from(
        serde_json::from_str::<StoredDocument>(&legacy).expect("a 0.124.0 blob still loads"),
    )
    .expect("and migrates forward");
    assert_eq!(doc.document_card().body_markdown(), "Main **body**.");
    assert!(
        doc.document_card()
            .payload()
            .get("subject")
            .unwrap()
            .as_json()
            .is_string()
    );

    let diags = quill.conform(&mut doc).expect("the quill matches");
    assert!(diags.is_empty(), "{diags:?}");

    let restored = bytes(&doc);
    let (authored, _) = parse_bound(
        &quill,
        "\
~~~yaml
$quill: conform_test@1.0.0
subject: Q3 **results**
note: a *literal* line
qty: 3
~~~

Main **body**.

# entry ::

~~~yaml
prose: card **body**
~~~

Entry body.
",
    );
    assert_eq!(
        restored,
        bytes(&authored),
        "one document, two ingress routes"
    );
}

#[test]
fn revise_document_revises_then_conforms() {
    let quill = quill();
    let (mut doc, _) = parse_bound(&quill, MD);
    let mut body = doc.cards()[0]
        .field_content("prose", crate::document::Codec::Richtext)
        .unwrap()
        .unwrap();
    // 0..4 is "card".
    body.anchors
        .push(quillmark_content::model::Anchor::new("k", 0, 4));
    doc.card_mut(0)
        .unwrap()
        .overwrite_field("prose", body)
        .unwrap();

    let md = MD
        .replace("subject: Q3 **results**", "subject: Q4 **results**")
        .replace(
            "\n# entry ::\n",
            "\n# entry ::\n\n~~~yaml\nprose: a fresh card\n~~~\n\n# entry ::\n",
        );
    let stored_id = doc.cards()[0].id().unwrap().to_string();
    let receipt = quill.writer(&mut doc).revise_document(&md).expect("revise");
    let (expected, warnings) = parse_bound(&quill, &md);

    assert!(receipt.dropped_anchors.is_empty());
    assert_eq!(receipt.warnings, warnings);
    assert_eq!(
        doc.cards()[1].id(),
        Some(stored_id.as_str()),
        "the revised card keeps its id"
    );
    assert_ne!(doc.cards()[0].id(), Some(stored_id.as_str()));
    let without_ids = |doc: &Document| {
        let mut doc = doc.clone();
        for card in doc.cards_vec_mut() {
            card.payload_mut().remove_id();
        }
        doc.to_markdown()
    };
    assert_eq!(without_ids(&doc), without_ids(&expected));
    let anchored = doc.cards()[1]
        .field_content("prose", crate::document::Codec::Richtext)
        .unwrap()
        .unwrap();
    assert!(anchored.holds_anchor("k"));
    for name in ["subject", "note", "tags"] {
        assert_eq!(
            doc.document_card().payload().get(name),
            expected.document_card().payload().get(name),
            "{name} rests as the bound parse lands it"
        );
    }

    let before = bytes(&doc);
    let err = quill
        .writer(&mut doc)
        .revise_document(&md.replace("conform_test@1.0.0", "other@1.0.0"))
        .unwrap_err();
    assert!(matches!(err, crate::quill::BoundParseError::Mismatch(_)));
    assert_eq!(bytes(&doc), before);
}

/// A `richtext` field's markdown string reports what its import drops at the
/// string's path: at the bound door, whose conform lands it as content, and at
/// `validate` while the field still holds the string.
#[test]
fn a_richtext_string_reports_its_drops_where_it_imports() {
    let quill = quill();
    let md = "~~~yaml\n$quill: conform_test@1.0.0\nsubject: Q3 <span>results</span>\n\
              note: a <span>literal</span> line\ntags:\n  - one\n  - two <kbd>k</kbd>\n\
              meta:\n  blurb: and <em>this</em>\n~~~\n";
    let drops = |diags: &[crate::error::Diagnostic]| -> Vec<(String, String)> {
        diags
            .iter()
            .filter(|d| d.code.as_deref() == Some(crate::document::DROPPED_CONSTRUCT))
            .map(|d| {
                (
                    d.path.clone().unwrap_or_default(),
                    d.args["construct"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    let expected: Vec<(String, String)> = [
        ("document.subject", "span"),
        ("document.tags[1]", "kbd"),
        ("document.meta.blurb", "em"),
    ]
    .into_iter()
    .map(|(p, c)| (p.to_string(), c.to_string()))
    .collect();

    let (doc, warnings) = parse_bound(&quill, md);
    assert_eq!(drops(&warnings), expected);
    assert_eq!(
        drops(&quill.validate(&doc)),
        [],
        "a conformed field holds content"
    );

    let loaded = Document::parse(md).unwrap().document;
    let mut by_field = expected;
    by_field.sort();
    assert_eq!(
        drops(&quill.validate(&loaded)),
        by_field,
        "validate walks fields by name"
    );
}
