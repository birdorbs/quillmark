//! `Document`'s two doors over input it did not write: the JSON blob a restore
//! hands back, and the markdown a previous emission produced.
//!
//! The JSON side asserts refusal, never a panic: a panic traps the WASM module
//! and costs the document rather than the operation. The markdown side asserts
//! that an emission re-parses and that a second emission moves nothing —
//! richtext's markdown is a lossy projection, so the loop is a fixed point
//! after one pass rather than the identity. The shaped generators, whose bodies
//! survive the projection whole, take the identity.

use proptest::prelude::*;
use serde_json::{Value, json};

use crate::document::{Card, CardWire, Document};
use crate::value::QuillValue;

/// The keys the decoders dispatch on, so generated objects reach past the first
/// branch; the noise arm keeps the rest of the space.
const DISCRIMINATORS: &[&str] = &[
    "type",
    "kind",
    "key",
    "value",
    "fill",
    "schema",
    "document",
    "cards",
    "quill",
    "body",
    "payload",
    "payloadItems",
    "items",
    "text",
    "inline",
];

fn arb_key() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::sample::select(DISCRIMINATORS).prop_map(str::to_string),
        "\\PC{0,12}",
    ]
}

/// Arbitrary JSON, container-biased: the decoders branch on object keys and
/// array shapes, so a scalar-weighted generator would spend its budget failing
/// at the first `as_object()`.
fn arb_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>()
            .prop_filter("finite", |f| f.is_finite())
            .prop_map(Value::from),
        arb_key().prop_map(Value::from),
    ];
    leaf.prop_recursive(6, 96, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array),
            prop::collection::hash_map(arb_key(), inner, 0..6)
                .prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

/// One `payloadItems` entry, tagged so the envelope deserializes and the
/// generated value reaches the payload checks behind it.
fn arb_payload_item() -> impl Strategy<Value = Value> {
    prop_oneof![
        (arb_key(), arb_json()).prop_map(|(k, v)| json!({ "type": "field", "key": k, "value": v })),
        (arb_key(), any::<bool>())
            .prop_map(|(t, i)| json!({ "type": "comment", "text": t, "inline": i })),
        arb_json(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// A well-formed envelope with an arbitrary payload reaches past the
    /// `schema` discriminator, where the interesting decoding is.
    #[test]
    fn storage_decode_never_panics_past_the_tag(document_card in arb_json(), cards in arb_json()) {
        for schema in [
            "quillmark/document@0.131.0",
            "quillmark/document@0.129.0",
            "quillmark/document@0.124.0",
        ] {
            let blob = json!({ "schema": schema, "main": document_card, "cards": cards });
            let _ = serde_json::from_str::<Document>(&blob.to_string());
        }
    }

    /// `CardWire` denies unknown fields, so the envelope is spelled and only
    /// the values inside it are drawn: every case reaches `Card::try_from`,
    /// which is where the kind, duplicate, count and body checks live.
    #[test]
    fn card_wire_decode_never_panics_past_the_tag(
        kind in arb_key(),
        quill in prop::option::of(arb_key()),
        items in prop::collection::vec(arb_payload_item(), 0..6),
        body in arb_json(),
    ) {
        let blob = json!({
            "kind": kind,
            "quill": quill,
            "payloadItems": items,
            "body": body,
        });
        if let Ok(wire) = serde_json::from_value::<CardWire>(blob) {
            let _ = Card::try_from(wire);
        }
    }
}

fn parse_or_skip(src: &str) -> Option<Document> {
    Document::parse(src).ok().map(|p| p.document)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// A body of arbitrary text under a well-formed root block: `Document::parse`
    /// refuses anything without a `$quill` root, so the block is spelled and the
    /// body is what is drawn. U+FFFC is excluded, the island slot being dropped
    /// by both import codecs.
    #[test]
    fn the_markdown_loop_settles_on_an_arbitrary_body(body in "[\\PC--\u{FFFC}]{0,1000}") {
        let Some(doc) = parse_or_skip(&format!("~~~yaml\n$quill: q\n~~~\n\n{body}")) else {
            return Ok(());
        };

        let once = doc.to_markdown();
        let reparsed = Document::parse(&once).unwrap_or_else(|e| panic!(
            "re-parse of an emitted document failed.\nError: {}\nBody: {:.200}\nEmitted:\n{}",
            e, body, once
        )).document;

        prop_assert_eq!(&once, &reparsed.to_markdown(), "the loop did not settle");
    }
}

/// Multi-line text built from what a literal block must refuse or hold verbatim:
/// edge and line-end whitespace, YAML indicators, a fence, a comment-shaped
/// line, and the line breaks YAML reads that `\n` does not.
fn arb_lines() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            Just("a"),
            Just("# h"),
            Just("- "),
            Just("k: v"),
            Just("~~~"),
            Just("|"),
            Just("\""),
            Just("\\"),
            Just(" "),
            Just("\t"),
            Just("\n"),
            Just("\n\n"),
            Just("\r"),
            Just("\u{85}"),
            Just("\u{2028}"),
            Just("\u{FEFF}"),
        ],
        0..14,
    )
    .prop_map(|parts| parts.concat())
}

/// A nested key built from what decides whether a plain key opens and where it
/// ends: an inner `:`, a leading `-`, `?` or `$`, a space, a `#`.
fn arb_nested_key() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(&["a", "og", ":", "-", "?", "$", " ", "#", "/"][..]),
        1..6,
    )
    .prop_map(|parts| parts.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Every position a scalar is written at: a top-level field, a nested key,
    /// a sequence item, a sequence item's dash-line key and its next key, the
    /// containers under those two, `$ext` and `$bibliography`. `k`, a generated
    /// key, fills each nested key position.
    #[test]
    fn a_multi_line_string_round_trips_at_every_depth(
        text in arb_lines(),
        k in arb_nested_key()
    ) {
        let mut doc = parse_or_skip("~~~yaml\n$quill: q\n~~~\n").expect("a root");
        let fields = [
            ("top", json!(text)),
            ("map", json!({ k.clone(): text })),
            ("seq", json!([text])),
            (
                "rows",
                json!([{ k.clone(): text, "next": text }, { "first": text, k.clone(): text }]),
            ),
            ("nest", json!([{ "first": { k.clone(): text }, k.clone(): [text] }])),
        ];
        for (key, value) in fields {
            doc.unchecked().store_field(None, key, QuillValue::from_json(value)).expect("stored");
        }
        let ext = json!({ "meta": { k.clone(): text } });
        doc.document_card_mut().payload_mut().set_ext(ext.as_object().unwrap().clone());
        doc.set_bibliography(Some(&text), None).expect("no base to refuse");

        let emitted = doc.to_markdown();
        let back = Document::parse(&emitted)
            .unwrap_or_else(|e| panic!("re-parse failed: {e}\nEmitted:\n{emitted}"))
            .document;
        prop_assert_eq!(&doc, &back, "Emitted:\n{}", emitted);
        prop_assert_eq!(&emitted, &back.to_markdown(), "emit not idempotent");
    }
}

#[derive(Debug, Clone, Copy)]
enum Fate {
    Keep,
    Edit,
    Delete,
}

fn arb_fate() -> impl Strategy<Value = Fate> {
    prop_oneof![Just(Fate::Keep), Just(Fate::Edit), Just(Fate::Delete)]
}

fn arb_card() -> impl Strategy<Value = (&'static str, String)> {
    (
        prop::sample::select(&["note", "memo"][..]),
        "[a-z]{1,8}( [a-z]{1,8}){0,4}",
    )
}

fn card_block(kind: &str, body: &str) -> String {
    format!("\n# {kind} ::\n\n{body}\n")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// A whole-document revise over cards each anchored at its leading word:
    /// with other cards inserted, deleted, edited and every card reordered, an
    /// unchanged card keeps its anchor and aligns to its stored self, a stored
    /// card aligns to at most one card and only of its kind, an anchor rests
    /// only on the card its stored card aligned to, and the receipt names
    /// exactly the anchors the revised document no longer holds. The
    /// annotated read revises the stored document to itself.
    #[test]
    fn an_unchanged_card_keeps_its_anchor_through_a_whole_document_revise(
        stored in prop::collection::vec((arb_card(), arb_fate()), 1..7),
        inserted in prop::collection::vec(arb_card(), 0..4),
        order in prop::collection::vec(any::<u32>(), 12),
    ) {
        let mut src = "~~~yaml\n$quill: q\n~~~\n\nMain.\n".to_string();
        for (i, ((kind, words), _)) in stored.iter().enumerate() {
            src.push_str(&card_block(kind, &format!("card{i} {words}")));
        }
        let mut doc = parse_or_skip(&src).expect("a generated document parses");
        for i in 0..stored.len() {
            let mut card = doc.card_mut(i).unwrap();
            let body = super::revise_tests::anchored(card.body(), &format!("card{i}"), &format!("c{i}"));
            card.overwrite_body(body);
        }

        let mut reread = doc.clone();
        let read = doc.to_markdown_annotated().markdown;
        let receipt = reread.revise(&read).expect("the annotated read parses");
        prop_assert!(receipt.dropped_anchors.is_empty(), "{:?}", receipt.dropped_anchors);
        prop_assert_eq!(&reread, &doc, "the annotated read revises to itself:\n{}", read);

        // (stored index if kept unchanged, kind, body)
        let mut incoming: Vec<(Option<usize>, &str, String)> = Vec::new();
        for (i, ((kind, words), fate)) in stored.iter().enumerate() {
            match fate {
                Fate::Keep => incoming.push((Some(i), kind, format!("card{i} {words}"))),
                Fate::Edit => incoming.push((None, kind, format!("card{i} {words} and more"))),
                Fate::Delete => {}
            }
        }
        for (j, (kind, words)) in inserted.iter().enumerate() {
            incoming.push((None, kind, format!("fresh{j} {words}")));
        }
        let mut keyed: Vec<_> = incoming.into_iter().enumerate().collect();
        keyed.sort_by_key(|(n, _)| order[*n]);
        let incoming: Vec<_> = keyed.into_iter().map(|(_, c)| c).collect();

        let mut md = "~~~yaml\n$quill: q\n~~~\n\nMain.\n".to_string();
        for (_, kind, body) in &incoming {
            md.push_str(&card_block(kind, body));
        }
        let receipt = doc.revise(&md).expect("the incoming document parses");
        let alignment = &receipt.from;
        prop_assert_eq!(alignment.len(), doc.cards().len());
        let mut named: Vec<usize> = alignment.iter().flatten().copied().collect();
        named.sort_unstable();
        named.dedup();
        prop_assert_eq!(named.len(), alignment.iter().flatten().count(), "a stored card revises at most once");
        for (p, i) in alignment.iter().enumerate() {
            if let Some(i) = i {
                prop_assert_eq!(doc.cards()[p].kind(), Some(stored[*i].0 .0));
            }
        }

        let held: Vec<Vec<String>> = doc
            .cards()
            .iter()
            .map(|c| super::revise_tests::anchor_ids(c.body()))
            .collect();
        for (p, (kept, _, _)) in incoming.iter().enumerate() {
            if let Some(i) = kept {
                prop_assert_eq!(alignment[p], Some(*i));
                prop_assert_eq!(&held[p], &vec![format!("c{i}")]);
            }
            for id in &held[p] {
                prop_assert_eq!(Some(id.clone()), alignment[p].map(|i| format!("c{i}")));
            }
        }
        let mut dropped: Vec<String> = receipt.dropped_anchors.iter().map(|d| d.id.clone()).collect();
        dropped.sort();
        let mut lost: Vec<String> = (0..stored.len())
            .map(|i| format!("c{i}"))
            .filter(|id| !held.iter().flatten().any(|h| h == id))
            .collect();
        lost.sort();
        prop_assert_eq!(dropped, lost);
        for d in &receipt.dropped_anchors {
            let i: usize = d.id[1..].parse().unwrap();
            let kind = stored[i].0 .0;
            prop_assert_eq!(d.path.to_string(), format!("cards.{kind}[{i}].body"));
        }
    }
}

/// A finite float, weighted to the exponent spellings the emitter writes with
/// a `.0` mantissa (`1.0e-7`) that `serde_json` writes without.
fn arb_finite_number() -> impl Strategy<Value = Value> {
    prop_oneof![
        prop::sample::select(&[1e-7, 0.000001, 1e16, 1e21, 5e-324, -1e-10, 1.5e-7][..])
            .prop_map(Value::from),
        any::<f64>()
            .prop_filter("finite", |f| f.is_finite())
            .prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// A number the document holds reads back from its own emission as that
    /// number, not as the text the emitter spelled it with.
    #[test]
    fn an_emitted_number_reads_back_as_the_number(n in arb_finite_number()) {
        let mut doc = Document::new("q".parse().unwrap());
        doc.unchecked()
            .store_field(None, "n", QuillValue::from_json(n.clone()))
            .unwrap();
        let md = doc.to_markdown();
        let back = Document::parse(&md).unwrap().document;
        prop_assert_eq!(&doc, &back, "emitted:\n{}", md);
    }
}
