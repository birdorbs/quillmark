use quillmark_content::change::{AnchorStep, Change, Splice, Step, apply, invert};
use quillmark_content::model::{Anchor, Block, BlockKind};
use quillmark_content::structural::StructuralEdit;
use quillmark_content::units::{Units, Utf16};

use crate::document::{Document, Edit, EditError, Receipt, Target};

use super::parse;

const SOURCE: &str = "~~~yaml\n$quill: q\n~~~\n\nRevenue grew 12%.\n\nShip v2\n";

fn split_at(at: usize, id: &str) -> Change {
    Change::new(vec![Step::Splice(Splice {
        blocks: vec![Block::new(id.to_string(), BlockKind::Para)],
        ..Splice::new(at, " ".to_string(), "\n".to_string())
    })])
}

/// A split names the right half and the left keeps its record; the receipt's
/// hash is the next write's base, and its change undoes the write.
#[test]
fn apply_lands_a_change_and_answers_its_inverse() {
    let mut doc = parse(SOURCE);
    let before = doc.document_card().read(Target::Body).unwrap();
    let base = doc.document_card().hash_of(Target::Body).unwrap();
    let receipt = doc
        .document_card_mut()
        .apply(Target::Body, &split_at(12, "b9"), Some(base.as_str()))
        .unwrap();
    let body = doc.document_card().body();
    assert_eq!(body.text, "Revenue grew\n12%.\nShip v2");
    let ids: Vec<&str> = body.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["b0", "b9", "b1"]);
    assert_eq!(
        receipt.hash,
        doc.document_card().hash_of(Target::Body).unwrap()
    );

    assert_eq!(apply(body, &receipt.inverse).unwrap().content, before);
}

/// A base the value has moved on from refuses each verb with the hash now and
/// writes nothing, as does a change that does not apply; a write under the
/// hash now lands.
#[test]
fn a_stale_base_or_a_refused_change_writes_nothing() {
    let mut doc = parse(SOURCE);
    let base = doc.document_card().hash_of(Target::Body).unwrap();
    doc.document_card_mut()
        .apply(Target::Body, &split_at(12, "b9"), None)
        .unwrap();
    let held = doc.clone();
    let now = doc.document_card().hash_of(Target::Body).unwrap();
    let mine = quillmark_content::markdown::from_markdown("Revenue grew 14%.\n\nShip v2")
        .unwrap()
        .content;
    let errs = [
        doc.document_card_mut()
            .apply(Target::Body, &split_at(7, "b8"), Some(base.as_str()))
            .unwrap_err(),
        doc.document_card_mut()
            .revise(
                Target::Body,
                "Revenue grew 14%.\n\nShip v2",
                Some(base.as_str()),
            )
            .unwrap_err(),
        doc.document_card_mut()
            .replace(Target::Body, &mine, Some(base.as_str()))
            .unwrap_err(),
    ];
    for err in errs {
        assert_eq!(err.code(), "edit::stale_base");
        assert_eq!(err.args()["current"], serde_json::json!(now));
    }
    let err = doc
        .document_card_mut()
        .apply(Target::Body, &split_at(2, "b8"), None)
        .unwrap_err();
    assert!(matches!(err, EditError::Change(_)), "{err:?}");
    assert_eq!(doc, held);
    doc.document_card_mut()
        .apply(Target::Body, &split_at(7, "b8"), Some(now.as_str()))
        .unwrap();
    assert_eq!(
        doc.document_card().body().text,
        "Revenue\ngrew\n12%.\nShip v2"
    );
}

/// A replace carries each anchor the new value does not name onto the text
/// the diff keeps, and names the one whose text it deleted.
#[test]
fn replace_carries_the_anchors_it_does_not_name() {
    let mut doc = parse(SOURCE);
    let mut body = doc.document_card().read(Target::Body).unwrap();
    body.anchors.push(Anchor::new("kept".to_string(), 0, 7));
    body.anchors.push(Anchor::new("gone".to_string(), 23, 25));
    doc.document_card_mut()
        .replace(Target::Body, &body, None)
        .unwrap();
    let fresh = quillmark_content::markdown::from_markdown("Revenue grew 12%.\n\nShip")
        .unwrap()
        .content;
    let receipt = doc
        .document_card_mut()
        .replace(Target::Body, &fresh, None)
        .unwrap();
    let dropped: Vec<&str> = receipt
        .dropped_anchors
        .iter()
        .map(|a| a.context.id.as_str())
        .collect();
    assert_eq!(dropped, ["gone"]);
    assert_eq!(
        doc.document_card().body().anchors,
        [Anchor::new("kept".to_string(), 0, 7)]
    );
}

/// Markdown cannot spell an `x-` island, so a revise from a plain read, or a
/// replace from a model that holds none, refuses to remove one; a change of
/// its own through `apply` removes it.
#[test]
fn a_revise_or_replace_refuses_to_remove_an_x_island() {
    use quillmark_content::change::IslandStep;
    use quillmark_content::model::Island;
    use quillmark_content::model::IslandType;

    let mut doc = parse(SOURCE);
    let island = Island::new("isl-x", IslandType::Ext("x-chart".into()))
        .with_props(serde_json::json!({"series": [1]}));
    let insert = Change::new(vec![Step::Island(IslandStep::Insert {
        at: 7,
        island,
        block: None,
    })]);
    doc.document_card_mut()
        .apply(Target::Body, &insert, None)
        .unwrap();
    let held = doc.clone();
    let plain = quillmark_content::markdown::to_markdown(doc.document_card().body());
    let err = doc
        .document_card_mut()
        .revise(Target::Body, &plain, None)
        .unwrap_err();
    assert_eq!(err.code(), "edit::drops_ext_island");
    let without = quillmark_content::markdown::from_markdown(&plain)
        .unwrap()
        .content;
    let err = doc
        .document_card_mut()
        .replace(Target::Body, &without, None)
        .unwrap_err();
    assert_eq!(
        (err.code(), err.args()["island"].as_str()),
        ("edit::drops_ext_island", Some("isl-x"))
    );
    assert_eq!(doc, held);

    let removed = invert(
        &insert,
        &parse(SOURCE).document_card().read(Target::Body).unwrap(),
    )
    .unwrap();
    doc.document_card_mut()
        .apply(Target::Body, &removed, None)
        .unwrap();
    assert!(doc.document_card().body().islands.is_empty());
}

fn anchored(body: &str, anchors: &[(&str, &str)]) -> crate::document::Document {
    let mut doc = parse(&format!("~~~yaml\n$quill: q\n~~~\n\n{body}"));
    let text = doc.document_card().body().text.clone();
    let steps = anchors
        .iter()
        .map(|(id, quote)| {
            let start = text[..text.find(quote).unwrap()].chars().count();
            Step::Anchor(AnchorStep::Place {
                anchor: Anchor::new(*id, start, start + quote.chars().count()),
                quote: None,
            })
        })
        .collect();
    doc.document_card_mut()
        .apply(Target::Body, &Change::new(steps), None)
        .unwrap();
    doc
}

fn quote_of(doc: &crate::document::Document, id: &str) -> Option<String> {
    let body = doc.document_card().body();
    let chars: Vec<char> = body.text.chars().collect();
    body.anchors
        .iter()
        .find(|a| a.id == id)
        .map(|a| chars[a.start..a.end].iter().collect())
}

/// A revise and a replace carry an anchor through the one word diff: a word
/// rewritten under the anchor's end leaves the anchor on the words kept, and
/// a punctuation mark changed beside the anchored word leaves the word.
#[test]
fn a_revise_and_a_replace_carry_an_anchor_through_one_word_diff() {
    let doc = anchored(
        "The quick brown fox jumps over the lazy dog.\n",
        &[("c1", "brown fox"), ("c2", "dog")],
    );
    let md = "The quick brown wolf jumps over the lazy dog!";
    let mut revised = doc.clone();
    let receipt = revised
        .document_card_mut()
        .revise(Target::Body, md, None)
        .unwrap();
    let mut replaced = doc.clone();
    replaced
        .document_card_mut()
        .replace(
            Target::Body,
            &quillmark_content::markdown::from_markdown(md)
                .unwrap()
                .content,
            None,
        )
        .unwrap();
    assert_eq!(quote_of(&revised, "c1").as_deref(), Some("brown "));
    assert_eq!(quote_of(&revised, "c2").as_deref(), Some("dog"));
    assert_eq!(
        revised.document_card().body().anchors,
        replaced.document_card().body().anchors
    );
    let moved: Vec<_> = receipt
        .moved_anchors
        .iter()
        .map(|m| (m.id.as_str(), m.reason.name()))
        .collect();
    assert_eq!(moved, [("c1", "context"), ("c2", "context")]);
}

/// A replaced run's lines pair by best similarity, so a paragraph the writer
/// inserts that resembles the one it edited takes neither that paragraph's
/// id nor its anchor.
#[test]
fn an_inserted_look_alike_paragraph_takes_no_id_or_anchor_from_the_edited_one() {
    let mut doc = anchored(
        "Intro.\n\nThe meeting is on Monday at noon.\n\nOther text here.\n",
        &[("c1", "The meeting")],
    );
    let edited = doc.document_card().body().blocks[1].id.clone();
    let md = "Intro.\n\nThe meeting room is on floor three.\n\nThe meeting is on Tuesday at noon.\n\nOther text here.";
    doc.document_card_mut()
        .revise(Target::Body, md, None)
        .unwrap();
    let body = doc.document_card().body();
    assert_eq!(body.blocks[2].id, edited, "{:?}", body.blocks);
    assert_eq!(body.block_at(body.anchors[0].start), 2);
}

/// A write past an input bound refuses under the bound's code before any of
/// it runs, and writes nothing: markdown past 10 MiB, a change past
/// `MAX_CHANGE_STEPS`.
#[test]
fn a_write_past_an_input_bound_refuses_under_its_code() {
    let mut doc = parse(SOURCE);
    let held = doc.clone();
    let huge = "a".repeat(quillmark_content::MAX_MARKDOWN_SIZE + 1);
    let err = doc
        .document_card_mut()
        .revise(Target::Body, &huge, None)
        .unwrap_err();
    assert_eq!(err.code(), "edit::input_too_large");
    let steps = (0..=crate::document::MAX_CHANGE_STEPS)
        .map(|_| Step::Splice(Splice::new(0, String::new(), "x".to_string())));
    let err = doc
        .document_card_mut()
        .apply(Target::Body, &Change::new(steps.collect()), None)
        .unwrap_err();
    assert_eq!(err.code(), "edit::too_many_steps");
    assert_eq!(doc, held);
}

/// The hash a write leaves is the one the next write reads, and a write
/// around the content lane, to the body or a field, leaves none behind: the
/// hash read after it is the value's own.
#[test]
fn a_remembered_hash_is_the_values_own() {
    use crate::document::base::content_hash;
    let mut doc = parse(SOURCE);
    let notes = Target::Field("notes");
    for target in [Target::Body, notes] {
        let receipt = doc
            .document_card_mut()
            .apply(
                target,
                &Change::new(vec![Step::Splice(Splice::new(
                    0,
                    String::new(),
                    "x".to_string(),
                ))]),
                None,
            )
            .unwrap();
        assert_eq!(
            receipt.hash,
            content_hash(&doc.document_card().read(target).unwrap())
        );
    }
    doc.unchecked()
        .store_field(
            None,
            "notes",
            crate::value::QuillValue::from_json(serde_json::json!("plain")),
        )
        .unwrap();
    doc.document_card_mut()
        .revise(crate::document::Target::Body, "Fresh body.", None)
        .unwrap();
    for target in [Target::Body, notes] {
        assert_eq!(
            doc.document_card().hash_of(target).unwrap(),
            content_hash(&doc.document_card().read(target).unwrap())
        );
    }
}

/// Structural edits made in turn, each from the hash the last receipt
/// answered, each answer their receipt and mint past every id the value
/// holds; one from a stale hash writes nothing. A placeholder in an apply is
/// filled past the value it lands on and named in `minted`.
#[test]
fn structural_edits_and_placeholders_mint_past_the_value() {
    use quillmark_content::structural::Wrap;
    let mut doc = parse("~~~yaml\n$quill: q\n~~~\n\nalpha\n\nbravo\n\ncharlie\n");
    let base = doc.document_card().hash_of(Target::Body).unwrap();
    let quoted = doc
        .document_card_mut()
        .wrap(Target::Body, "b0", "b1", Wrap::Quote, Some(base.as_str()))
        .unwrap();
    assert_eq!(quoted.minted.get("?0").map(String::as_str), Some("q0"));
    let held = doc.clone();
    let err = doc
        .document_card_mut()
        .split_block(Target::Body, 14, None, Some(base.as_str()))
        .unwrap_err();
    assert_eq!(err.code(), "edit::stale_base");
    assert_eq!(doc, held);
    let split = doc
        .document_card_mut()
        .split_block(Target::Body, 14, None, Some(quoted.hash.as_str()))
        .unwrap();
    let right = split.minted["?0"].clone();
    assert!(right.starts_with('b') && right[1..].parse::<u64>().is_err());
    let listed = doc
        .document_card_mut()
        .wrap(
            Target::Body,
            "b2",
            "b2",
            Wrap::List {
                ordered: true,
                checked: None,
            },
            Some(split.hash.as_str()),
        )
        .unwrap();
    assert_eq!(
        listed
            .minted
            .values()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["l0", "i0"]
    );
    let body = doc.document_card().body();
    let ids: Vec<&str> = body.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["b0", "b1", "b2", right.as_str()]);
    assert_eq!(body.blocks[2].path, ["l0", "i0"]);
    let located = doc.document_card().block_at(Target::Body, 7).unwrap();
    assert_eq!(
        (located.id.as_str(), located.index, located.path.as_slice()),
        ("b1", 1, &["q0".to_string()][..])
    );

    let insert = Change::new(vec![
        Step::Splice(Splice {
            blocks: vec![Block::new("?p".to_string(), BlockKind::Para)],
            ..Splice::new(20, "", "\nnew")
        }),
        Step::SetBlock(quillmark_content::change::SetBlock {
            id: "?p".into(),
            kind: Some("heading".into()),
            attrs: serde_json::json!({"level": 2}).as_object().cloned(),
            path: None,
        }),
    ]);
    let filled = doc
        .document_card_mut()
        .apply(Target::Body, &insert, Some(listed.hash.as_str()))
        .unwrap();
    let new = filled.minted["?p"].clone();
    assert!(
        doc.document_card()
            .body()
            .blocks
            .iter()
            .any(|b| b.id == new && matches!(b.kind, BlockKind::Heading { level: 2, .. }))
    );
}

/// Lands `edit`, then its receipt's inverse, then that receipt's: each at the
/// hash the write before it answered, the first back to the value read and the
/// second to the one written.
fn undoes_and_redoes(
    doc: &mut Document,
    target: Target<'_>,
    edit: Edit<'_>,
    u: impl Units,
) -> (Receipt, Receipt) {
    let read = |doc: &Document| doc.document_card().read(target).unwrap();
    let back = |doc: &mut Document, receipt: &Receipt| {
        let undo = Edit::Apply(receipt.inverse.clone());
        doc.document_card_mut()
            .write_in(target, undo, Some(receipt.hash.as_str()), u)
            .unwrap()
    };
    let before = read(doc);
    let done = doc
        .document_card_mut()
        .write_in(target, edit, None, u)
        .unwrap();
    let after = read(doc);
    assert_ne!(after, before);
    let undone = back(doc, &done);
    assert_eq!(read(doc), before);
    let redone = back(doc, &undone);
    assert_eq!(read(doc), after);
    assert_eq!(redone.hash, done.hash);
    (done, redone)
}

/// Every kind of edit answers its inverse, in the units of its write, and a
/// block a write minted returns under the id it had.
#[test]
fn a_receipts_inverse_undoes_and_redoes_each_kind_of_edit() {
    let body = "😀 *one* 😀 two\n\n- 😀 three\n\n| a😀 | b |\n| - | - |\n| c | d |\n";
    let source = format!("~~~yaml\n$quill: q\n~~~\n\n{body}");
    let other = quillmark_content::markdown::from_markdown("two 😀\n\n> 😀 **three** and *four*")
        .unwrap()
        .content;
    let edits = [
        Edit::Apply(Change::new(vec![Step::Splice(Splice::new(
            3, "one", "1😀",
        ))])),
        Edit::Structural(StructuralEdit::SplitBlock { at: 7, id: None }),
        Edit::Revise("😀 one, *two* 😀\n\n1. 😀 three\n2. four\n"),
        Edit::Replace(other),
    ];
    for edit in edits {
        let mut doc = parse(&source);
        let c1 = Step::Anchor(AnchorStep::Place {
            anchor: Anchor::new("c1", 2, 5),
            quote: None,
        });
        doc.document_card_mut()
            .apply(Target::Body, &Change::new(vec![c1]), None)
            .unwrap();
        let mints = matches!(edit, Edit::Structural(_));
        let (done, redone) = undoes_and_redoes(&mut doc, Target::Body, edit.clone(), Utf16);
        assert_eq!(done.minted.len(), usize::from(mints));
        assert!(redone.minted.is_empty());
    }

    let mut doc = parse(&source);
    let same = doc.document_card().body().clone();
    let receipt = doc
        .document_card_mut()
        .replace(Target::Body, &same, None)
        .unwrap();
    assert!(receipt.inverse.is_empty());
}
