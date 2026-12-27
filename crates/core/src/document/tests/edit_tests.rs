use crate::document::edit::EditError;
use crate::document::{Card, Document};
use crate::value::QuillValue;
use crate::version::QuillReference;
use std::str::FromStr;

fn make_doc() -> Document {
    Document::parse("# Hello\n\n~~~yaml\n$quill: test_quill\n~~~\n\nBody text.\n")
        .unwrap()
        .document
}

fn make_doc_with_cards() -> Document {
    Document::parse(
        "# Hello\n\n~~~yaml\n$quill: test_quill\n~~~\n\nBody.\n\n# note ::\n\n~~~yaml\nfoo: bar\n~~~\n\nCard body.\n\n# summary ::\n",
    )
    .unwrap()
    .document
}

fn qv(s: &str) -> QuillValue {
    QuillValue::from_json(serde_json::json!(s))
}

#[test]
fn test_document_store_field_rejects_invalid_names() {
    for name in ["$body", "$quill", "\u{212A}elvin", "e\u{0301}tat"] {
        let mut doc = make_doc();
        assert_eq!(
            doc.unchecked().store_field(None, name, qv("value")),
            Err(EditError::InvalidFieldName(name.to_string())),
            "expected InvalidFieldName for {:?}",
            name
        );
        doc.unchecked().store_field(None, "after", qv("w")).unwrap();
        assert_eq!(Document::parse(&doc.to_markdown()).unwrap().document, doc);
    }
}

#[test]
fn test_document_insert_and_remove_card() {
    let mut doc = make_doc_with_cards();
    doc.unchecked()
        .insert_card(Some(0), Card::new("intro").unwrap())
        .unwrap();
    doc.unchecked()
        .insert_card(Some(3), Card::new("footer").unwrap())
        .unwrap();
    let kinds: Vec<_> = doc.cards().iter().map(|c| c.kind()).collect();
    assert_eq!(
        kinds,
        [Some("intro"), Some("note"), Some("summary"), Some("footer")]
    );
    assert_eq!(
        doc.unchecked()
            .insert_card(Some(5), Card::new("note").unwrap()),
        Err(EditError::IndexOutOfRange { index: 5, len: 4 })
    );
    assert_eq!(doc.remove_card(0).unwrap().kind(), Some("intro"));
    assert_eq!(doc.cards().len(), 3);
    assert_eq!(doc.cards()[0].kind(), Some("note"));
}

/// An edit grows a document no further than the card count markdown parse
/// admits, so its markdown always parses back.
#[test]
fn test_placing_a_card_past_the_card_ceiling_is_refused() {
    use crate::error::MAX_CARD_COUNT;

    let mut doc = make_doc();
    for _ in 0..MAX_CARD_COUNT {
        doc.unchecked()
            .insert_card(None, Card::new("note").unwrap())
            .unwrap();
    }
    assert!(Document::parse(&doc.to_markdown()).is_ok());
    let full = EditError::TooManyCards {
        max: MAX_CARD_COUNT,
    };
    assert_eq!(
        doc.unchecked()
            .insert_card(None, Card::new("note").unwrap()),
        Err(full.clone())
    );
    assert_eq!(
        doc.unchecked()
            .insert_card(Some(0), Card::new("note").unwrap()),
        Err(full.clone())
    );
    assert_eq!(full.code(), "edit::too_many_cards");
    assert_eq!(doc.cards().len(), MAX_CARD_COUNT);
}

#[test]
fn test_move_card_reorders() {
    for (from, to, want) in [
        (0, 0, ["note", "summary"]), // no-op, same index
        (1, 0, ["summary", "note"]), // last to first
        (0, 1, ["summary", "note"]), // first to last
    ] {
        let mut doc = make_doc_with_cards();
        doc.move_card(from, to).unwrap();
        assert_eq!(doc.cards()[0].kind(), Some(want[0]));
        assert_eq!(doc.cards()[1].kind(), Some(want[1]));
    }
}

#[test]
fn test_document_new_blank_canvas() {
    let mut doc = Document::new(QuillReference::from_str("test_quill").unwrap());
    assert_eq!(doc.quill_reference().to_string(), "test_quill");
    assert!(doc.cards().is_empty());
    assert_eq!(doc.document_card().body_markdown(), "");

    doc.root_mut().store_field("author", "Hello").unwrap();
    let mut card = Card::new("note").unwrap();
    card.store_field("qty", 3).unwrap();
    doc.unchecked().insert_card(None, card).unwrap();

    let reparsed = Document::parse(&doc.to_markdown()).unwrap().document;
    assert_eq!(doc, reparsed);
}

#[test]
fn test_card_remove_field_existing() {
    let mut doc = make_doc_with_cards();
    let mut card = doc.card_mut(0).unwrap();
    let removed = card.remove_field("foo").unwrap();
    assert_eq!(removed.unwrap().as_str(), Some("bar"));
    assert!(card.payload().get("foo").is_none());
}

/// Nests `{"a":…}` `depth` levels iteratively, so the test itself stays stack-safe.
fn deep_value(depth: usize) -> serde_json::Value {
    let mut v = serde_json::json!(1);
    for _ in 0..depth {
        let mut m = serde_json::Map::new();
        m.insert("a".to_string(), v);
        v = serde_json::Value::Object(m);
    }
    v
}

#[test]
fn store_field_rejects_value_past_depth_limit() {
    let mut doc = make_doc();
    let ok = QuillValue::from_json(deep_value(128));
    assert!(doc.unchecked().store_field(None, "x", ok).is_ok());

    let too_deep = QuillValue::from_json(deep_value(129));
    assert_eq!(
        doc.unchecked().store_field(None, "y", too_deep),
        Err(EditError::ValueTooDeep { max: 128 })
    );
}

/// The `$ext` map is itself a level, so its values carry `MAX_JSON_DEPTH - 1`.
#[test]
fn store_ext_charges_the_map_its_own_level() {
    let mut doc = make_doc();
    let map = |depth: usize| {
        let mut m = serde_json::Map::new();
        m.insert("a".to_string(), deep_value(depth));
        m
    };

    doc.document_card_mut()
        .store_ext(map(127))
        .expect("127 levels under a map is exactly the limit");
    let err = doc.document_card_mut().store_ext(map(128)).unwrap_err();
    assert_eq!(err, EditError::ValueTooDeep { max: 128 });
    assert_eq!(err.code(), "edit::value_too_deep");
    assert_eq!(
        doc.document_card().ext().and_then(|m| m.get("a")),
        Some(&deep_value(127)),
        "the refused map leaves the stored one untouched"
    );
}

#[test]
fn wire_card_rejects_value_past_depth_limit_and_bad_names() {
    let wire: crate::document::CardWire = serde_json::from_value(serde_json::json!({
        "kind": "note",
        "payloadItems": [
            {"type": "field", "key": "x", "value": deep_value(150)}
        ],
        "body": ""
    }))
    .unwrap();
    let err = crate::document::Card::try_from(wire).unwrap_err();
    assert_eq!(err.code(), "edit::value_too_deep");

    let wire: crate::document::CardWire = serde_json::from_value(serde_json::json!({
        "kind": "note",
        "payloadItems": [
            {"type": "field", "key": "Bad Name", "value": 1}
        ],
        "body": ""
    }))
    .unwrap();
    let err = crate::document::Card::try_from(wire).unwrap_err();
    assert_eq!(err.code(), "edit::invalid_field_name");
}

/// `$quill` and `$seed` bind the document root. Placing a card that carries
/// either is refused, so the emitted markdown stays parseable — the invariant
/// `from_parts` asserts, enforced where a card is placed.
#[test]
fn test_insert_card_refuses_root_only_entries() {
    use crate::document::CardWire;

    let placed = |mutate: &dyn Fn(&mut CardWire)| {
        let mut wire = CardWire::new("note".to_string(), serde_json::Value::Null);
        mutate(&mut wire);
        let card = Card::try_from(wire).expect("the wire stays permissive on placement metadata");
        let mut doc = make_doc();
        doc.unchecked()
            .insert_card(None, card.clone())
            .map(|_| doc)
            .map_err(|e| {
                let mut doc = make_doc();
                assert_eq!(
                    doc.unchecked().insert_card(Some(0), card),
                    Err(e.clone()),
                    "push and insert agree"
                );
                e
            })
    };

    assert_eq!(
        placed(&|w| w.quill = Some("memo@1.0.0".to_string())).unwrap_err(),
        EditError::RootOnlyEntry {
            key: "$quill".to_string()
        }
    );
    assert_eq!(
        placed(&|w| w.seed = Some(serde_json::json!({"note": {}}).as_object().unwrap().clone()))
            .unwrap_err(),
        EditError::RootOnlyEntry {
            key: "$seed".to_string()
        }
    );

    // `$ext` is not root-only: it rides any card.
    let doc = placed(&|w| w.ext = Some(serde_json::json!({"ns": {}}).as_object().unwrap().clone()))
        .expect("$ext is allowed on a composable card");
    let _ = Document::parse(&doc.to_markdown()).expect("emit reparses");

    // The same wire is how the document card is read back, so refusing `$quill` at
    // placement must not cost that round trip.
    let document_card = CardWire::from(make_doc().document_card());
    assert!(document_card.quill.is_some());
    Card::try_from(document_card).expect("the document card still crosses the wire");
}

#[test]
fn test_wire_refuses_payload_level_violations() {
    use crate::document::edit::PayloadViolation;
    use crate::document::wire::{CardWire, PayloadItemWire, WireError};

    let violation = |err: &WireError| match err {
        WireError::Edit(EditError::InvalidPayload(v)) => {
            assert_eq!(err.code(), "edit::invalid_payload");
            v.clone()
        }
        other => panic!("{other:?}"),
    };
    let built = |items: Vec<PayloadItemWire>| {
        let mut wire = CardWire::new("note".to_string(), serde_json::Value::Null);
        wire.payload_items = items;
        Card::try_from(wire)
    };
    let field = |key: &str| PayloadItemWire::Field {
        key: key.to_string(),
        value: serde_json::json!(1),
    };

    let dup = built(vec![field("title"), field("title")]).unwrap_err();
    assert!(
        matches!(violation(&dup), PayloadViolation::DuplicateField { key } if key == "title"),
        "{dup:?}"
    );

    let too_many = built(
        (0..=crate::error::MAX_FIELD_COUNT)
            .map(|i| field(&format!("f{i}")))
            .collect(),
    )
    .unwrap_err();
    assert!(
        matches!(violation(&too_many), PayloadViolation::TooManyFields { .. }),
        "{too_many:?}"
    );

    // A comment spanning lines emits bare YAML after the first line: the one
    // violation whose markdown re-reads *cleanly*, as fields no one wrote.
    let injected = built(vec![PayloadItemWire::Comment {
        text: "hi\ninjected: pwned".to_string(),
        inline: false,
    }])
    .unwrap_err();
    assert!(
        matches!(violation(&injected), PayloadViolation::MultiLineComment),
        "{injected:?}"
    );

    built(vec![field("title"), field("subject")]).expect("distinct keys cross");
}

/// The storage DTO is a hand-craftable ingress, so it owns the invariants the
/// parser enforces on source. Each refused payload differs from a loading one
/// by one item.
#[test]
fn storage_dto_refuses_what_the_parser_refuses() {
    let load = |items: serde_json::Value| {
        serde_json::from_value::<crate::document::Document>(serde_json::json!({
            "schema": "quillmark/document@0.129.0",
            "document": {"payload": {"items": items}, "body": {"islands": [], "lines": [{"containers": [], "kind": "para"}], "marks": [], "text": ""}},
            "cards": []
        }))
    };
    let quill = serde_json::json!({"type": "quill", "value": "q@1.0"});
    let kind = |v: &str| serde_json::json!({"type": "kind", "value": v});
    let field = |key: &str, value: serde_json::Value| serde_json::json!({"type": "field", "key": key, "value": value});
    let serde_json::Value::Object(deep_map) = deep_value(150) else {
        unreachable!()
    };

    let doc = load(serde_json::json!([quill, field("x", deep_value(50))]))
        .expect("an absent root kind loads");
    assert_eq!(doc.document_card().kind(), Some("document"));
    assert_eq!(
        Document::parse(&doc.to_markdown())
            .expect("emit reparses")
            .document,
        doc
    );

    for (label, items) in [
        (
            "deep field",
            serde_json::json!([quill, kind("document"), field("x", deep_value(150))]),
        ),
        (
            "deep $ext",
            serde_json::json!([quill, kind("document"), {"type": "ext", "value": deep_map}]),
        ),
        (
            "bad field name",
            serde_json::json!([quill, kind("document"), field("bad name", "v".into())]),
        ),
        (
            "multi-line comment",
            serde_json::json!([quill, kind("document"), {"type": "comment", "text": "hi\ninjected: pwned", "inline": false}]),
        ),
        (
            "non-main root kind",
            serde_json::json!([quill, kind("note")]),
        ),
        (
            "repeated $quill",
            serde_json::json!([quill, kind("document"), quill]),
        ),
        (
            "repeated $kind",
            serde_json::json!([quill, kind("document"), kind("document")]),
        ),
    ] {
        assert!(load(items).is_err(), "{label} loaded");
    }
}

/// The §8 field count is the payload's own invariant, so the write doors hold
/// it where a caller holding one `(name, value)` pair cannot: a card filled to
/// the cap refuses a new field at the call, and what it already carries still
/// passes the exits that would have reported it.
#[test]
fn a_field_write_past_the_count_is_refused_at_the_write() {
    use crate::document::edit::{PayloadViolation, validate_payload};
    use quillmark_content::model::Content;

    let max = crate::error::MAX_FIELD_COUNT;
    let names: Vec<String> = (0..max).map(|i| format!("f{i}")).collect();
    let mut doc = Document::new(QuillReference::from_str("test_quill").unwrap());
    for n in &names {
        doc.root_mut()
            .store_field(n, qv("v"))
            .expect("a card fills exactly to the cap");
    }
    assert_eq!(doc.document_card().payload().len(), max);

    doc.unchecked()
        .store_field(None, "f0", qv("replaced"))
        .expect("a replace is not a growth");

    let mut refused = Vec::new();
    refused.push(
        doc.unchecked()
            .store_field(None, "late", qv("v"))
            .unwrap_err(),
    );
    refused.push(
        doc.document_card_mut()
            .revise(crate::document::Target::from("late"), "text", None)
            .unwrap_err(),
    );
    refused.push(
        doc.document_card_mut()
            .overwrite_field("late", Content::empty())
            .unwrap_err(),
    );
    for err in refused {
        assert_eq!(err.code(), "edit::invalid_payload");
        assert!(
            matches!(
                err,
                EditError::InvalidPayload(PayloadViolation::TooManyFields { count, max: m })
                    if count == max + 1 && m == max
            ),
            "{err:?}"
        );
    }

    assert_eq!(doc.document_card().payload().len(), max);
    validate_payload(doc.document_card().payload())
        .expect("the storage exits take what the writes built");
    let _ = Document::parse(&doc.to_markdown()).expect("the markdown it emits reparses");
}

fn stored(doc: &Document) -> String {
    serde_json::to_string(&crate::document::dto::StoredDocument::from(doc.clone())).unwrap()
}

/// A content value keyed in reverse of its canonical order: equal JSON, other
/// bytes.
fn reversed_keys(v: &serde_json::Value) -> serde_json::Value {
    let map = v.as_object().unwrap();
    serde_json::Value::Object(
        map.iter()
            .rev()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

/// A field's content holds as a body's does: stored in its canonical form,
/// so equal documents store equal bytes and the markdown export projects it,
/// its anchors dropped; and one that does not decode is refused at the
/// write, the wire and the load.
#[test]
fn a_field_write_holds_its_content_as_a_body_write_does() {
    let mut content = quillmark_content::markdown::from_markdown("Hello *world*")
        .unwrap()
        .content;
    content
        .anchors
        .push(quillmark_content::model::Anchor::new("a1", 0, 5));
    let canonical = content.to_value();
    let shuffled = reversed_keys(&canonical);
    assert_ne!(
        serde_json::to_string(&shuffled).unwrap(),
        serde_json::to_string(&canonical).unwrap()
    );

    let mut a = make_doc();
    a.unchecked()
        .store_field(None, "f", QuillValue::from_json(shuffled.clone()))
        .unwrap();
    let mut b = make_doc();
    b.unchecked()
        .store_field(None, "f", QuillValue::from_json(canonical.clone()))
        .unwrap();
    assert_eq!(a, b);
    assert_eq!(stored(&a), stored(&b));
    assert!(
        a.to_markdown().contains("f: Hello *world*"),
        "{}",
        a.to_markdown()
    );
    assert!(!a.to_markdown().contains("a1"));

    let mut nested = make_doc();
    nested
        .unchecked()
        .store_field(
            None,
            "rows",
            QuillValue::from_json(serde_json::json!([{ "f": shuffled }])),
        )
        .unwrap();
    assert_eq!(
        nested
            .document_card()
            .payload()
            .get("rows")
            .unwrap()
            .as_json(),
        &serde_json::json!([{ "f": canonical }])
    );

    let mut bad = canonical.clone();
    bad["anchors"][0]["end"] = 99.into();
    let refused = make_doc()
        .unchecked()
        .store_field(None, "f", QuillValue::from_json(bad.clone()))
        .unwrap_err();
    assert_eq!(refused.code(), "edit::field_decode");
    let refused = make_doc()
        .unchecked()
        .store_field(
            None,
            "rows",
            QuillValue::from_json(serde_json::json!([{ "f": bad }])),
        )
        .unwrap_err();
    assert!(
        matches!(&refused, EditError::FieldDecode { at, .. } if at.len() == 2),
        "{refused:?}"
    );

    let mut wire = crate::document::CardWire::new("note".to_string(), serde_json::Value::Null);
    wire.payload_items
        .push(crate::document::PayloadItemWire::Field {
            key: "f".into(),
            value: bad.clone(),
        });
    assert_eq!(
        Card::try_from(wire).unwrap_err().code(),
        "edit::field_decode"
    );

    let row = stored(&b).replace(
        &serde_json::to_string(&canonical).unwrap(),
        &serde_json::to_string(&bad).unwrap(),
    );
    let read = Document::from_stored(&row).unwrap().document;
    assert_eq!(
        read.document_card().payload().get("f").unwrap().as_json(),
        &bad,
        "a load, which knows no field's type, keeps the value for conform to report"
    );
}

/// A card a write adds with no `$id`, by an insert or a revise, takes none a
/// removed card held, and the same writes over equal documents mint the same
/// ids; a card spelling an id keeps it.
#[test]
fn a_new_card_takes_no_removed_cards_id_or_keeps_its_own() {
    let ids = |doc: &Document| -> Vec<String> {
        doc.cards()
            .iter()
            .map(|c| c.id().unwrap().to_string())
            .collect()
    };
    let write = || {
        let mut doc =
            Document::parse("~~~yaml\n$quill: q\n~~~\n\n# note ::\n\nOne.\n\n# note ::\n\nTwo.\n")
                .unwrap()
                .document;
        let mut seen = ids(&doc);
        for body in ["Three.", "Four."] {
            doc.remove_card(0).unwrap();
            let mut card = Card::new("note").unwrap();
            card.revise_body(body).unwrap();
            seen.push(doc.unchecked().insert_card(None, card).unwrap());
        }
        doc.remove_card(0).unwrap();
        let markdown = format!("{}\n# note ::\n\nFive.\n", doc.to_markdown());
        let receipt = doc.revise(&markdown).unwrap();
        assert_eq!(receipt.from, [Some(0), None]);
        seen.push(ids(&doc)[1].clone());
        seen
    };
    let seen = write();
    let distinct: std::collections::HashSet<&String> = seen.iter().collect();
    assert_eq!(distinct.len(), 5, "{seen:?}");
    assert_eq!(write(), seen);

    let mut doc = make_doc();
    let mut spelled = Card::new("note").unwrap();
    spelled.payload_mut().set_id("kept");
    assert_eq!(doc.unchecked().insert_card(None, spelled).unwrap(), "kept");
}
