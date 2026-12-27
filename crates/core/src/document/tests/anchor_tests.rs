use std::collections::HashMap;

use quillmark_content::model::{Anchor, Content};
use serde_json::{Value as JsonValue, json};

use crate::document::{AnchorSelector, Card, Codec, Document};
use crate::path::DocPath;
use crate::quill::{FieldSchema, FieldType};
use crate::value::QuillValue;

use super::parse;
use super::revise_tests::{anchor_ids, anchored};

const SOURCE: &str = "~~~yaml\n$quill: q\n~~~\n\nThe committee met on Monday to plan the roads budget.\n\n\
# note ::\n\nA note about apples and the orchard rows.\n";

/// [`SOURCE`] with an anchor in the document-card body, the note's body, and the second
/// item of the note's `items` list.
fn document() -> Document {
    let mut doc = parse(SOURCE);
    let body = anchored(doc.document_card().body(), "met on Monday", "m1");
    doc.document_card_mut().overwrite_body(body);
    let mut note = doc.card_mut(0).unwrap();
    let body = anchored(note.body(), "orchard rows", "n1");
    note.overwrite_body(body);
    let item = crate::document::import_body("an item worth a flag").unwrap();
    let items = json!([
        crate::document::stored_over(None, &crate::document::import_body("a plain item").unwrap()),
        crate::document::stored_over(None, &anchored(&item, "worth a flag", "i1")),
    ]);
    doc.unchecked()
        .store_field(Some(0), "items", QuillValue::from_json(items))
        .unwrap();
    doc
}

/// `doc` with every prose anchor taken out, through the stored form.
fn without_anchors(doc: &Document) -> Document {
    fn strip(value: &mut JsonValue) {
        match value {
            JsonValue::Object(map) => {
                map.remove("anchors");
                if let Some(JsonValue::Array(marks)) = map.get_mut("marks") {
                    marks.retain(|m| m["type"] != "anchor");
                }
                map.values_mut().for_each(strip);
            }
            JsonValue::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut stored = serde_json::to_value(doc).unwrap();
    strip(&mut stored);
    serde_json::from_value(stored).unwrap()
}

#[test]
fn contexts_then_reattach_is_the_identity_and_restores_what_a_store_lost() {
    let doc = document();
    let selectors = doc.anchor_contexts();

    let mut same = doc.clone();
    let out = same.reattach(&selectors, &HashMap::new());
    assert_eq!(same, doc, "a live anchor is not written");
    assert_eq!(out.reattached, selectors);
    assert!(out.orphaned.is_empty());

    let mut bare = without_anchors(&doc);
    assert!(bare.anchor_contexts().is_empty());
    let again = AnchorSelector {
        path: DocPath::document_body(),
        ..selectors[2].clone()
    };
    let out = bare.reattach(&[selectors.clone(), vec![again]].concat(), &HashMap::new());
    assert!(
        out.orphaned.is_empty(),
        "an id repeated is answered once: {out:?}"
    );
    assert_eq!(out.reattached, selectors);
    assert_eq!(bare, doc);
}

#[test]
fn a_path_naming_no_body_or_content_value_orphans_its_selector() {
    let doc = document();
    let n1 = doc.anchor_context("n1").unwrap();
    let mut bare = without_anchors(&doc);
    let elsewhere = |path: &str| AnchorSelector {
        id: path.into(),
        path: path.parse().unwrap(),
        card_id: None,
        ..n1.clone()
    };
    let selectors = [
        elsewhere("cards.memo[0].body"),
        elsewhere("cards.note[3].body"),
        elsewhere("cards.note[0].items[7]"),
        elsewhere("cards.note[0].missing"),
        elsewhere("document.body"),
    ];
    let out = bare.reattach(&selectors, &HashMap::new());
    assert_eq!(out.orphaned, selectors);
    assert_eq!(bare, without_anchors(&doc));
}

#[test]
fn an_id_live_anywhere_is_answered_and_not_written() {
    let mut doc = document();
    let mut table =
        crate::document::import_body("Lead line.\n\n| a | b |\n|---|---|\n| 1 | 2 |").unwrap();
    anchor_cell(&mut table, "1", Anchor::new("cell1", 0, 1));
    doc.document_card_mut()
        .overwrite_field("grid", table)
        .unwrap();
    let held = doc.clone();

    let cell = AnchorSelector::new(
        "cell1",
        DocPath::document_body(),
        "met on Monday",
        "The committee ",
        " to plan the roads",
    );
    let elsewhere = AnchorSelector {
        path: DocPath::document_body(),
        ..doc.anchor_context("n1").unwrap()
    };
    let out = doc.reattach(&[cell, elsewhere], &HashMap::new());
    assert_eq!(doc, held);
    let live = AnchorSelector::new("cell1", "document.grid".parse().unwrap(), "1", "", "");
    assert_eq!(doc.anchor_context("cell1"), Some(live.clone()));
    assert_eq!(out.reattached, [live, doc.anchor_context("n1").unwrap()]);
}

/// Every rung that revises one body or field names the anchor it drops, with
/// the text it held.
#[test]
fn every_field_revise_names_the_anchor_it_drops() {
    let base = crate::document::import_body("Keep this line.\n\nDrop this anchored line.").unwrap();
    let base = anchored(&base, "anchored", "c1");
    let next = crate::document::import_body("Keep this line.").unwrap();
    let schema = FieldSchema::new(
        "f".to_string(),
        FieldType::RichText {
            shape: crate::quill::Shape::Blocks,
        },
        None,
    );
    let fresh = || {
        let mut card = Card::new("note").unwrap();
        card.overwrite_body(base.clone());
        card.overwrite_field("f", base.clone()).unwrap();
        card
    };
    type Rung = fn(&mut Card, &Content, &FieldSchema) -> crate::document::Receipt;
    let rungs: [(&str, Rung); 5] = [
        ("revise_body", |c, _, _| {
            c.revise_body("Keep this line.").unwrap()
        }),
        ("revise_field", |c, _, _| {
            c.revise(crate::document::Target::from("f"), "Keep this line.", None)
                .unwrap()
        }),
        ("replace body", |c, n, _| {
            c.replace(crate::document::Target::Body, n, None).unwrap()
        }),
        ("replace field", |c, n, _| {
            c.replace(crate::document::Target::Field("f"), n, None)
                .unwrap()
        }),
        ("revise_field_checked", |c, _, s| {
            c.revise_field_checked("f", "Keep this line.", s).unwrap()
        }),
    ];
    for (rung, revise) in rungs {
        let mut card = fresh();
        let revised = revise(&mut card, &next, &schema);
        let dropped: Vec<(&str, &str)> = revised
            .dropped_anchors
            .iter()
            .map(|a| (a.context.id.as_str(), a.context.quote.as_str()))
            .collect();
        assert_eq!(dropped, [("c1", "anchored")], "{rung}");
    }

    let mut card = fresh();
    let kept = card
        .revise(
            crate::document::Target::from("f"),
            "Keep this line.\n\nDrop this anchored line, edited.",
            None,
        )
        .unwrap();
    assert!(kept.dropped_anchors.is_empty(), "{kept:?}");
    let read = card.field_content("f", Codec::Richtext).unwrap().unwrap();
    assert!(read.holds_anchor("c1"));
}

/// A selector naming its card's `$id` finds the card wherever it moved, and
/// orphans where no card of its kind holds the id.
#[test]
fn a_selector_resolves_its_card_by_id() {
    let doc = document();
    let n1 = doc.anchor_context("n1").unwrap();
    let id = doc.cards()[0].id().unwrap().to_string();
    assert_eq!(n1.card_id.as_deref(), Some(id.as_str()));
    assert_eq!(
        doc.to_markdown_annotated()
            .anchors
            .iter()
            .map(|a| a.card_id.as_deref())
            .collect::<Vec<_>>(),
        [None, Some(id.as_str()), Some(id.as_str())]
    );

    let moved = without_anchors(&doc).to_markdown().replacen(
        "# note ::",
        "# note ::\n\nAn earlier note.\n\n# note ::",
        1,
    );
    let mut reopened = parse(&moved);
    assert_eq!(reopened.cards()[1].id(), Some(id.as_str()));
    let out = reopened.reattach(&[n1.clone()], &HashMap::new());
    assert_eq!(out.reattached[0].path.to_string(), "cards.note[1].body");
    assert_eq!(anchor_ids(reopened.cards()[1].body()), ["n1"]);

    let gone = AnchorSelector {
        card_id: Some("nobody".into()),
        ..n1.clone()
    };
    let other_kind = AnchorSelector {
        path: "cards.memo[0].body".parse().unwrap(),
        ..n1
    };
    for selector in [gone, other_kind] {
        let out = without_anchors(&doc).reattach(&[selector.clone()], &HashMap::new());
        assert_eq!(out.orphaned, [selector]);
    }
}

/// Places `anchor` in the cell of `table`'s first island reading `text`.
fn anchor_cell(table: &mut Content, text: &str, anchor: Anchor) {
    let cell = table.islands[0]
        .slots
        .values_mut()
        .find(|slot| slot.text == text)
        .expect("a cell reading the text");
    cell.anchors.push(anchor);
}
