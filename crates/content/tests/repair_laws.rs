//! The repair law over generated merge states: repair is total, it repairs
//! the same state to the same value, and a valid value repairs to itself. The
//! rules whose value a peer can see have a case each.

use proptest::prelude::*;
use quillmark_content::change::{Assoc, Change, Mapping};
use quillmark_content::markdown::from_markdown;
use quillmark_content::model::IslandType;
use quillmark_content::model::Pos;
use quillmark_content::model::{
    Anchor, BlockKind, ContainerKind, Content, ISLAND_SLOT, Mark, MarkKind,
};
use quillmark_content::repair::{Raw, RawAnchor, RawIsland, Repair, repair};
use serde_json::json;
use std::collections::BTreeMap;

fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z]{1,5}",
        "[a-z]{1,4}".prop_map(|w| format!("**{w}**")),
        Just("$x^2$".to_string()),
        Just("[^n]".to_string()),
        Just("é😀".to_string()),
    ]
}

fn block() -> impl Strategy<Value = String> {
    let line = || prop::collection::vec(word(), 1..4).prop_map(|w| w.join(" "));
    prop_oneof![
        2 => line(),
        1 => line().prop_map(|l| format!("## {l}")),
        1 => prop::collection::vec(line(), 1..4).prop_map(|ls| ls.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")),
        1 => (line(), line()).prop_map(|(a, b)| format!("> {a}\n>\n> - {b}")),
        1 => ("[a-z]{1,4}", "[a-z]{1,4}", "[a-z]{1,4}", "[a-z]{1,4}")
            .prop_map(|(a, b, c, d)| format!("| {a} | {b} |\n| - | - |\n| {c} | {d} |")),
        1 => "[a-z]{1,6}".prop_map(|c| format!("```rust\n{c}\n```")),
        1 => (line(), line()).prop_map(|(a, b)| format!("![s](a.png)\n\n: {a} [@{b}] {{#fig:x}}")),
        1 => (line(), line(), line()).prop_map(|(a, b, c)| format!(
            "{a}\n\n{b}\n\n![s](a.png)\n\n: {c} [@k] {{#fig:x}}"
        )),
    ]
}

fn document() -> impl Strategy<Value = Content> {
    prop::collection::vec(block(), 1..6).prop_map(|bs| {
        let mut md = bs.join("\n\n");
        if md.contains("[^n]") {
            md.push_str("\n\n[^n]: a note");
        }
        let mut c = from_markdown(&md).unwrap().content;
        let len = c.len_scalars();
        if len > 3 {
            c.anchors.push(Anchor::new("c-0", 1, len.min(4)));
            c.anchors.push(Anchor::new("c-1", 2, 2));
        }
        c.normalize();
        c.validate().unwrap();
        c
    })
}

type Damage = (u8, usize, usize);

fn pick<T>(v: &[T], x: usize) -> Option<usize> {
    (!v.is_empty()).then(|| x % v.len())
}

fn char_offset(text: &str, x: usize) -> usize {
    x % (text.chars().count() + 1)
}

fn insert_at(text: &mut String, at: usize, s: &str) {
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    text.insert_str(byte, s);
}

/// One merge-shaped break: what two valid concurrent edits can leave, and a
/// few no merge can, to keep the repair total.
fn damage(raw: &mut Raw, (op, x, y): Damage) {
    match op % 18 {
        0 => {
            if let Some(k) = pick(&raw.containers, x) {
                raw.containers.remove(k);
            }
        }
        1 => {
            if let (Some(i), Some(j)) = (pick(&raw.blocks, x), pick(&raw.blocks, y)) {
                raw.blocks[i].path = raw.blocks[j].path.clone();
            }
        }
        2 => {
            if let Some(i) = pick(&raw.blocks, x) {
                raw.blocks[i].path.clear();
            }
        }
        3 => {
            if let Some(k) = pick(&raw.slot_ids, x) {
                raw.slot_ids[k] = None;
            }
        }
        4 => {
            if let Some(id) = raw
                .islands
                .keys()
                .nth(x % raw.islands.len().max(1))
                .cloned()
            {
                raw.islands.remove(&id);
            }
        }
        5 => {
            raw.islands.insert(
                "orphan".into(),
                RawIsland {
                    island_type: IslandType::Math,
                    props: json!({"tex": "x"}),
                    slots: BTreeMap::new(),
                },
            );
        }
        6 => {
            let slots: Vec<usize> = raw
                .text
                .chars()
                .enumerate()
                .filter(|(_, c)| *c == ISLAND_SLOT)
                .map(|(k, _)| k)
                .collect();
            if let Some(k) = pick(&slots, x) {
                insert_at(&mut raw.text, slots[k] + y % 2, "zz");
            }
        }
        7 => {
            if let Some(k) = pick(&raw.anchors, x) {
                let a = &mut raw.anchors[k].anchor;
                a.end = a.start;
            }
        }
        8 => {
            if let (Some(i), Some(j)) = (pick(&raw.blocks, x), pick(&raw.blocks, y)) {
                raw.blocks[i].id = raw.blocks[j].id.clone();
            }
        }
        9 => {
            let at = char_offset(&raw.text, x);
            insert_at(&mut raw.text, at, "\r\u{202E}");
        }
        10 => raw.marks.push(Mark::new(x % 50, y % 60, MarkKind::Strong)),
        11 => {
            if let (Some(i), Some(j)) = (pick(&raw.slot_ids, x), pick(&raw.slot_ids, y)) {
                raw.slot_ids[i] = raw.slot_ids[j].clone();
            }
        }
        12 => {
            if let Some(i) = pick(&raw.blocks, x) {
                raw.blocks[i].kind = match y % 3 {
                    0 => BlockKind::Rule,
                    1 => BlockKind::Caption,
                    _ => BlockKind::heading(2),
                };
            }
        }
        13 => {
            let at = char_offset(&raw.text, x);
            insert_at(
                &mut raw.text,
                at,
                if y % 2 == 0 { "\n" } else { "\u{2028}" },
            );
        }
        14 => {
            for island in raw.islands.values_mut() {
                if let Some(rows) = island.props.get_mut("rows").and_then(|r| r.as_array_mut()) {
                    let n = x % rows.len().max(1);
                    if let Some(cells) = rows.get_mut(n).and_then(|r| r.get_mut("cells")) {
                        if let Some(m) = cells.as_object_mut() {
                            let k = m.keys().nth(y % m.len().max(1)).cloned();
                            k.map(|k| m.remove(&k));
                        }
                    }
                }
            }
        }
        15 => {
            if let (Some(i), Some(j)) = (pick(&raw.blocks, x), pick(&raw.blocks, y)) {
                let path = &raw.blocks[j].path;
                raw.blocks[i].path = path[(y % 3).min(path.len())..].to_vec();
            }
        }
        16 => {
            if let Some(slot) = raw
                .islands
                .values_mut()
                .flat_map(|i| i.slots.values_mut())
                .nth(x % 4)
            {
                damage(slot, ((y % 251) as u8, x / 7, y / 3));
            }
        }
        _ => {
            if let Some(k) = pick(&raw.anchors, x) {
                raw.anchors.push(RawAnchor {
                    anchor: raw.anchors[k].anchor.clone(),
                    range: false,
                });
            }
        }
    }
}

fn damages() -> impl Strategy<Value = Vec<Damage>> {
    prop::collection::vec((any::<u8>(), any::<usize>(), any::<usize>()), 1..6)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn any_merge_state_repairs_to_a_valid_value(d in document(), ds in damages()) {
        let mut raw = Raw::from(&d);
        for x in &ds {
            damage(&mut raw, *x);
        }
        let (c, _, _) = repair(raw.clone());
        prop_assert_eq!(c.validate(), Ok(()));
        prop_assert_eq!(Content::from_value(&c.to_value()), Ok(c.clone()));
        prop_assert_eq!(repair(raw).0, c.clone());
        prop_assert_eq!(repair(Raw::from(&c)), (c, Vec::new(), Change::default()));
    }

    /// A position mapped through the change repair answers lands where
    /// repair puts an anchor there: a point as `apply` moves one, a range's
    /// edges inward, and a range whose edges cross is one repair dropped.
    #[test]
    fn repairs_change_maps_each_anchor_where_repair_puts_it(d in document(), ds in damages(), spread in 2usize..5) {
        let mut raw = Raw::from(&d);
        let len = d.len_scalars();
        for k in (0..len).step_by(spread) {
            let end = (k + spread).min(len);
            raw.anchors.push(RawAnchor { anchor: Anchor::new(format!("g-{k}"), k, end), range: k < end });
            raw.anchors.push(RawAnchor { anchor: Anchor::new(format!("p-{k}"), k, k), range: false });
        }
        for x in &ds {
            damage(&mut raw, *x);
        }
        let (c, _, change) = repair(raw.clone());
        let map = Mapping::from_change(&change).unwrap();
        let at = |p: Pos| match p {
            Pos::At(p) => p,
            p => panic!("{p:?}"),
        };
        let n = raw.text.chars().count();
        let mut seen = BTreeMap::new();
        raw.anchors.iter().for_each(|a| *seen.entry(a.anchor.id.clone()).or_insert(0) += 1);
        for RawAnchor { anchor: a, range } in &raw.anchors {
            if seen[&a.id] > 1 || a.end > n || a.start > a.end || (*range && a.start == a.end) {
                continue;
            }
            let held = c.anchor(&a.id);
            if !*range && a.start == a.end {
                let p = at(map.map_point(&Pos::At(a.start)).pos);
                prop_assert_eq!(held.map(|h| (h.start, h.end)), Some((p, p)), "{} in {:?}\n{:?}", a.id, raw.text, change);
            } else {
                let (s, e) = (at(map.map(&Pos::At(a.start), Assoc::After).pos), at(map.map(&Pos::At(a.end), Assoc::Before).pos));
                let want = (s < e).then_some((s, e));
                prop_assert_eq!(held.map(|h| (h.start, h.end)), want, "{} in {:?}\n{:?}", a.id, raw.text, change);
            }
        }
    }

    #[test]
    fn a_valid_value_repairs_to_itself(d in document()) {
        prop_assert_eq!(repair(Raw::from(&d)), (d.clone(), Vec::new(), Change::default()));
        prop_assert_eq!(repair(Raw::from_value(&d.to_value()).unwrap()), (d, Vec::new(), Change::default()));
    }
}

fn raw(v: serde_json::Value) -> Raw {
    Raw::from_value(&v).unwrap()
}

fn paths(c: &Content) -> Vec<Vec<&str>> {
    c.blocks
        .iter()
        .map(|b| b.path.iter().map(String::as_str).collect())
        .collect()
}

#[test]
fn a_path_naming_a_missing_container_loses_it() {
    let (c, repairs, _) = repair(raw(json!({
        "text": "a\nb",
        "blocks": [{"id": "b0", "kind": "para", "path": ["q0"]}, {"id": "b1", "kind": "para", "path": ["l0", "i5"]}],
        "containers": [{"id": "i5", "kind": "item"}]
    })));
    assert_eq!(paths(&c), [Vec::<&str>::new(), vec![]]);
    assert!(repairs.contains(&Repair::MissingContainer {
        block: "b0".into(),
        container: "q0".into()
    }));
    assert!(repairs.contains(&Repair::MissingContainer {
        block: "b1".into(),
        container: "l0".into()
    }));
}

/// Attributes nested too deep to store go, and nothing beside them.
#[test]
fn an_x_part_nested_too_deep_loses_its_attributes_alone() {
    let mut deep = json!(1);
    for _ in 0..quillmark_content::MAX_JSON_DEPTH {
        deep = json!([deep]);
    }
    let (c, repairs, _) = repair(raw(json!({
        "text": "Head\nnote",
        "blocks": [{"id": "b0", "kind": "heading", "attrs": {"level": 2}}, {"id": "b1", "kind": "x-note", "attrs": {"a": deep}}],
        "marks": [{"start": 0, "end": 4, "type": "strong"}, {"start": 5, "end": 9, "type": "x-hi", "attrs": {"a": deep}}]
    })));
    let kinds: Vec<&str> = c.blocks.iter().map(|b| b.kind.tag()).collect();
    assert_eq!(kinds, ["heading", "x-note"]);
    assert_eq!(c.marks.len(), 2);
    assert_eq!(repairs.len(), 2, "{repairs:?}");
}

#[test]
fn a_container_under_two_paths_takes_its_first_blocks() {
    let (c, repairs, _) = repair(raw(json!({
        "text": "a\nb",
        "blocks": [
            {"id": "b0", "kind": "para", "path": ["q0", "l0", "i0"]},
            {"id": "b1", "kind": "para", "path": ["l0", "i0"]}
        ],
        "containers": [
            {"id": "q0", "kind": "quote"},
            {"id": "l0", "kind": "list", "attrs": {"ordered": false, "start": 1}},
            {"id": "i0", "kind": "item"}
        ]
    })));
    assert_eq!(paths(&c), [vec!["q0", "l0", "i0"], vec!["q0", "l0", "i0"]]);
    assert_eq!(
        repairs,
        [Repair::TwoParents {
            container: "l0".into()
        }]
    );
}

#[test]
fn a_container_over_two_runs_splits_with_derived_ids() {
    let (c, repairs, _) = repair(raw(json!({
        "text": "a\nb\nc",
        "blocks": [
            {"id": "b0", "kind": "para", "path": ["l0", "i0"]},
            {"id": "b1", "kind": "para"},
            {"id": "b2", "kind": "para", "path": ["l0", "i1"]}
        ],
        "containers": [
            {"id": "l0", "kind": "list", "attrs": {"ordered": true, "start": 3}},
            {"id": "i0", "kind": "item"},
            {"id": "i1", "kind": "item", "attrs": {"checked": true}}
        ]
    })));
    assert_eq!(
        paths(&c),
        [vec!["l0", "i0"], vec![], vec!["l0-b2", "i1-b2"]]
    );
    assert_eq!(
        c.container("l0-b2").unwrap().kind,
        c.container("l0").unwrap().kind
    );
    assert_eq!(
        c.container("i1-b2").unwrap().kind,
        ContainerKind::Item {
            checked: Some(true)
        }
    );
    assert_eq!(
        repairs,
        [Repair::SplitRun {
            container: "l0".into(),
            fresh: "l0-b2".into()
        }]
    );
}

#[test]
fn a_slot_without_a_record_and_a_record_without_a_slot_both_go() {
    let (c, repairs, _) = repair(raw(json!({
        "text": "a\u{FFFC}b",
        "blocks": [{"id": "b0", "kind": "para"}],
        "marks": [{"start": 0, "end": 3, "type": "strong"}],
        "slot_ids": ["t9"],
        "islands": {"m0": {"type": "math", "props": {"tex": "x"}}}
    })));
    assert_eq!(c.text, "ab");
    assert!(c.islands.is_empty());
    assert_eq!(c.marks, [Mark::new(0, 2, MarkKind::Strong)]);
    assert_eq!(
        repairs,
        [
            Repair::OrphanSlot {
                island: Some("t9".into())
            },
            Repair::OrphanIsland {
                island: "m0".into()
            }
        ]
    );
}

#[test]
fn a_second_slot_naming_one_island_holds_a_copy() {
    let (c, repairs, _) = repair(raw(json!({
        "text": "\u{FFFC}\u{FFFC}",
        "blocks": [{"id": "b0", "kind": "para"}],
        "slot_ids": ["m0", "m0"],
        "islands": {"m0": {"type": "math", "props": {"tex": "x"}}}
    })));
    let ids: Vec<_> = c.islands.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["m0", "m0-2"]);
    assert_eq!(
        repairs,
        [Repair::SharedIsland {
            island: "m0".into(),
            fresh: "m0-2".into()
        }]
    );
}

#[test]
fn text_beside_a_block_island_splits_into_its_own_blocks() {
    let cell = json!({"text": "", "blocks": [{"id": "b0", "kind": "para"}]});
    let (c, repairs, _) = repair(raw(json!({
        "text": "ab\u{FFFC}cd",
        "blocks": [{"id": "b0", "kind": "para"}],
        "anchors": [{"id": "c-1", "start": 0, "end": 2}, {"id": "c-2", "start": 2, "end": 5}],
        "slot_ids": ["t0"],
        "islands": {"t0": {
            "type": "table",
            "props": {"columns": ["k0"], "rows": [{"id": "r0", "cells": {"k0": "s0"}}]},
            "slots": {"s0": cell}
        }}
    })));
    assert_eq!(c.text, "ab\n\u{FFFC}\ncd");
    let ids: Vec<_> = c.blocks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["b0", "b0-t0", "b0-t0-2"]);
    assert_eq!(
        c.anchors,
        [Anchor::new("c-1", 0, 2), Anchor::new("c-2", 3, 7)]
    );
    assert_eq!(
        repairs,
        [
            Repair::SplitBlock {
                island: "t0".into(),
                block: "b0-t0".into()
            },
            Repair::SplitBlock {
                island: "t0".into(),
                block: "b0-t0-2".into()
            }
        ]
    );
}

#[test]
fn a_collapsed_range_anchor_is_dropped_and_a_point_kept() {
    let (c, repairs, _) = repair(raw(json!({
        "text": "abc",
        "blocks": [{"id": "b0", "kind": "para"}],
        "anchors": [
            {"id": "c-1", "start": 1, "end": 1, "range": true},
            {"id": "c-2", "start": 1, "end": 1},
            {"id": "c-3", "start": 2, "end": 1}
        ]
    })));
    assert_eq!(c.anchors, [Anchor::new("c-2", 1, 1)]);
    assert_eq!(
        repairs,
        [
            Repair::CollapsedAnchor { id: "c-1".into() },
            Repair::CollapsedAnchor { id: "c-3".into() }
        ]
    );
}

#[test]
fn a_table_row_missing_a_cell_gets_an_empty_slot() {
    let cell = |t: &str| json!({"text": t, "blocks": [{"id": "b0", "kind": "para"}]});
    let (c, repairs, _) = repair(raw(json!({
        "text": "\u{FFFC}",
        "blocks": [{"id": "b0", "kind": "para"}],
        "islands": [{
            "id": "t0", "type": "table",
            "props": {"columns": ["k0", "k1"], "rows": [
                {"id": "r0", "cells": {"k0": "s0", "k1": "s1"}},
                {"id": "r1", "cells": {"k0": "s2"}}
            ]},
            "slots": {"s0": cell("a"), "s1": cell("b"), "s2": cell("c")}
        }]
    })));
    let t = &c.islands[0];
    assert_eq!(
        t.props["rows"][1]["cells"],
        json!({"k0": "s2", "k1": "r1-k1"})
    );
    assert_eq!(t.slots["r1-k1"], Content::empty());
    let minted = Repair::EmptyCell {
        island: "t0".into(),
        slot: "r1-k1".into(),
    };
    assert!(repairs.contains(&minted));
    assert_eq!(minted.to_value()["inserts"], json!(true));
}

/// Text from the characters the offsets in UTF-16 split or the model treats
/// apart: astral, a break, a slot, a line separator.
fn json_text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(&["a", "😀", "\n", "\u{FFFC}", "\u{2028}", " ", "é"][..]),
        0..8,
    )
    .prop_map(|v| v.concat())
}

fn json_offset() -> impl Strategy<Value = serde_json::Value> {
    prop_oneof![0u64..12, Just(u32::MAX as u64), Just(u64::MAX)].prop_map(serde_json::Value::from)
}

fn json_block() -> impl Strategy<Value = serde_json::Value> {
    (
        prop::sample::select(&["b0", "b1", "b2", ""][..]),
        prop::sample::select(&["para", "heading", "rule", "code", "x-a"][..]),
        prop::collection::vec(prop::sample::select(&["l0", "i0", "q0", "zz"][..]), 0..3),
    )
        .prop_map(
            |(id, kind, path)| json!({"id": id, "kind": kind, "attrs": {"level": 2}, "path": path}),
        )
}

fn json_island() -> impl Strategy<Value = serde_json::Value> {
    (
        prop::sample::select(&["t0", "f0", "isl-0"][..]),
        prop::sample::select(&["table", "footnote", "math", "image", "x-c"][..]),
        json_text(),
    )
        .prop_map(|(id, ty, t)| {
            let slot = json!({"text": t, "blocks": [{"id": "b0", "kind": "para"}], "anchors": [{"id": "c9", "start": 0, "end": 3, "range": true}]});
            json!({"id": id, "type": ty,
                "props": {"columns": ["k0"], "rows": [{"id": "r0", "cells": {"k0": "s0"}}], "tex": "x", "src": "u"},
                "slots": {"s0": slot.clone(), "note": slot}})
        })
}

/// A merge state as collab hands it over, offsets in UTF-16: its islands as
/// an array or keyed by id beside `slot_ids`.
fn raw_json() -> impl Strategy<Value = serde_json::Value> {
    (
        json_text(),
        prop::collection::vec(json_block(), 0..4),
        prop::collection::vec((json_offset(), json_offset()), 0..3),
        prop::collection::vec((json_offset(), json_offset(), any::<bool>()), 0..3),
        prop::collection::vec(json_island(), 0..3),
        any::<bool>(),
    )
        .prop_map(|(text, blocks, marks, anchors, islands, keyed)| {
            let marks: Vec<serde_json::Value> = marks.into_iter().map(|(s, e)| json!({"start": s, "end": e, "type": "strong"})).collect();
            let anchors: Vec<serde_json::Value> =
                anchors.into_iter().enumerate().map(|(k, (s, e, r))| json!({"id": format!("a{k}"), "start": s, "end": e, "range": r})).collect();
            let mut v = json!({"text": text, "blocks": blocks, "marks": marks, "anchors": anchors,
                "containers": [{"id": "l0", "kind": "list"}, {"id": "i0", "kind": "item"}, {"id": "q0", "kind": "quote"}]});
            if keyed {
                let ids: Vec<serde_json::Value> = islands.iter().map(|i| i["id"].clone()).collect();
                let map: serde_json::Map<String, serde_json::Value> =
                    islands.into_iter().map(|i| (i["id"].as_str().unwrap().to_string(), i)).collect();
                v["islands"] = serde_json::Value::Object(map);
                v["slot_ids"] = serde_json::Value::Array(ids);
            } else {
                v["islands"] = serde_json::Value::Array(islands);
            }
            v
        })
}

fn step_json() -> impl Strategy<Value = serde_json::Value> {
    (json_offset(), json_offset(), json_text(), json_text(), 0u8..5).prop_map(|(a, b, del, ins, k)| match k {
        0 => json!({"splice": {"at": a, "delete": del, "insert": ins, "marks": [{"start": a, "end": b, "type": "emph"}]}}),
        1 => json!({"mark": {"start": a, "end": b, "type": "strong", "add": true, "quote": del}}),
        2 => json!({"anchor": {"id": "c1", "start": a, "end": b}}),
        3 => json!({"nested": {"island": "t0", "slot": "s0", "change": {"steps": [{"splice": {"at": a, "delete": del, "insert": ins}}]}}}),
        _ => json!({"island": {"at": a, "island": {"id": "m9", "type": "math", "props": {"tex": "y"}}, "block": "b0"}}),
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// The JSON door collab feeds, in UTF-16: a merge state decodes or
    /// refuses, and what decodes repairs as a struct does.
    #[test]
    fn a_raw_value_in_utf16_repairs_or_refuses(v in raw_json()) {
        use quillmark_content::units::Utf16;
        if let Ok(r) = Raw::from_value_in(&v, Utf16) {
            let (c, _, _) = repair(r.clone());
            prop_assert_eq!(c.validate(), Ok(()));
            prop_assert_eq!(repair(r).0, c.clone());
            prop_assert_eq!(repair(Raw::from(&c)), (c, Vec::new(), Change::default()));
        }
    }

    /// A binding's change door, in UTF-16: a change decodes, converts to
    /// scalars and applies, or refuses, and what applies is valid.
    #[test]
    fn a_change_in_utf16_applies_or_refuses(v in raw_json(), steps in prop::collection::vec(step_json(), 1..4)) {
        use quillmark_content::change::{Change, apply};
        use quillmark_content::units::{Utf16, change_to_scalars};
        let base = Raw::from_value_in(&v, Utf16).map(|r| repair(r).0).unwrap_or_else(|_| Content::empty());
        if let Ok(c) = Change::from_value_in(&json!({"steps": steps}), Utf16)
            && let Ok(c) = change_to_scalars(&c, &base, Utf16)
            && let Ok(done) = apply(&base, &c)
        {
            prop_assert_eq!(done.content.validate(), Ok(()));
        }
    }
}
