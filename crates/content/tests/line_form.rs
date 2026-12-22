//! The line form's own properties: its mint's fixed point, its canonical
//! serialization, its decoder refusing rather than panicking, and its
//! migration to the content model, over the stored values of
//! `resources/v1/content.json`.

mod generate;

use generate::{alignment, cell_content, decode_json};
use proptest::prelude::*;
use quillmark_content::lines::model::{Content, Island, Line, LineKind, Lines, Mark, MarkKind};
use quillmark_content::lines::serial::from_canonical_value;
use quillmark_content::markdown;
use quillmark_content::migrate::from_lines;
use quillmark_content::model::{Content as V2, ISLAND_SLOT, IslandType};
use serde_json::{Value, json};

/// The v1 values a build that still wrote the line form stored: each entry
/// of `resources/v1/content.json` holds a markdown source and the canonical
/// line-form value its import lowered to.
fn corpus() -> Vec<(String, String, Value)> {
    let path = quillmark_fixtures::resource_path("v1/content.json");
    let entries: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the corpus reads"))
            .expect("the corpus is JSON");
    assert!(!entries.is_empty());
    entries
        .into_iter()
        .map(|e| {
            (
                e["name"].as_str().expect("a name").to_string(),
                e["markdown"].as_str().expect("a source").to_string(),
                e["v1"].clone(),
            )
        })
        .collect()
}

/// The mint's fixed point: normalizing again changes nothing.
///
/// Every repair [`Content::normalize`] performs is a strict rewrite — a kind
/// demoted, a flag cleared, a mark split at a line break, a zero-width mark
/// dropped, a row padded — so one
/// equality states the whole canonical form. Paired with `validate`, which
/// reports what the mint cannot repair, it is the oracle over an accepted op:
/// the two together cover the content's invariants.
fn renormalized(rt: &Lines) -> Content {
    let mut again = rt.clone().into_content();
    again.normalize();
    again
}

/// The *byte* fixed point and the *value* fixed point of the canonical
/// serialization. Bytes can hold while a value that encodes to some other
/// value's bytes loses the second.
#[test]
fn a_stored_value_reencodes_to_its_bytes() {
    for (name, _, v1) in corpus() {
        let json = v1.to_string();
        let rt = Content::from_canonical_json(&json).expect(&name);
        assert_eq!(rt.to_canonical_json(), json, "{name}");
        assert_eq!(&renormalized(&rt), &*rt, "{name}");
    }
}

/// Canonical bytes are insensitive to mark *discovery* order. Islands are
/// ordered by slot position, so only mark order is free.
#[test]
fn canonical_json_is_insensitive_to_mark_order() {
    for (name, _, v1) in corpus() {
        let rt = from_canonical_value(&v1).expect(&name);
        let mut shuffled = rt.clone().into_content();
        shuffled.marks.reverse();
        assert_eq!(
            rt.to_canonical_json(),
            shuffled.into_lines().to_canonical_json(),
            "{name}"
        );
    }
}

/// `c` with each equation in a table cell or a note its source text, which is
/// what the line form held of one.
fn as_the_line_form_held(mut c: V2) -> V2 {
    for slot in c.islands.iter_mut().flat_map(|i| i.slots.values_mut()) {
        for island in std::mem::take(&mut slot.islands) {
            let delim = ["$", "$$"][usize::from(island.props.get("display").is_some())];
            let source = format!("{delim}{}{delim}", island.props["tex"].as_str().unwrap());
            let at = slot.text.chars().position(|c| c == ISLAND_SLOT).unwrap();
            slot.text = slot.text.replacen(ISLAND_SLOT, &source, 1);
            let grown = source.chars().count() - 1;
            for m in &mut slot.marks {
                m.start += if m.start > at { grown } else { 0 };
                m.end += if m.end > at { grown } else { 0 };
            }
        }
    }
    c
}

/// A stored v1 value reads as the content its source imports to, but for an
/// equation in a cell, by either door, the same on every read.
#[test]
fn a_stored_value_migrates_to_what_its_source_imports_to() {
    for (name, md, v1) in corpus() {
        let rt = from_canonical_value(&v1).expect(&name);
        let v2 = from_lines(&rt);
        assert_eq!(v2.validate(), Ok(()), "{name}");
        assert_eq!(from_lines(&rt), v2, "{name}");
        assert_eq!(V2::from_json(&v1.to_string()).expect(&name), v2, "{name}");
        assert_eq!(
            as_the_line_form_held(markdown::from_markdown(&md).expect(&name).content),
            v2,
            "{name}"
        );
    }
}

/// One canonical `{text, marks}` cell per content: its text literal, no marks.
fn literal_row(contents: &[String]) -> Vec<Value> {
    contents
        .iter()
        .map(|text| json!({"marks": [], "text": text}))
        .collect()
}

/// A single-table content with the given (possibly ill-shaped) props. `id` is the
/// first-island id import mints (`isl-0`), so a re-imported table compares equal.
fn table_content(aligns: Vec<&str>, header: Vec<Value>, rows: Vec<Vec<Value>>) -> Content {
    Content::new("\u{FFFC}".into(), vec![Line::new(LineKind::Para)]).with_islands(vec![
        Island::new("isl-0".into(), IslandType::Table)
            .with_props(json!({ "aligns": aligns, "header": header, "rows": rows })),
    ])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// An ill-shaped table island normalizes to a valid content that is a fixed
    /// point of export∘import.
    #[test]
    fn table_island_normalizes_and_round_trips(
        header in prop::collection::vec(cell_content(), 0..4),
        rows in prop::collection::vec(prop::collection::vec(cell_content(), 0..4), 0..4),
        aligns in prop::collection::vec(alignment(), 0..5),
    ) {
        let header_cells = if header.is_empty() { vec![] } else { literal_row(&header) };
        let row_cells: Vec<Vec<Value>> = rows
            .iter()
            .map(|r| if r.is_empty() { vec![] } else { literal_row(r) })
            .collect();

        // The widest column count drives normalization. A fully empty table has
        // no markdown projection, so it is outside the fixed-point contract.
        let cols = header_cells.len()
            .max(aligns.len())
            .max(row_cells.iter().map(Vec::len).max().unwrap_or(0));
        prop_assume!(cols >= 1);

        let rt = table_content(aligns.clone(), header_cells, row_cells).into_lines();
        prop_assert_eq!(rt.validate(), Ok(()), "normalized table invalid");
        prop_assert_eq!(&renormalized(&rt), &*rt, "the table mint is not a fixed point");

        let props = &rt.islands[0].props;
        prop_assert_eq!(props["header"].as_array().unwrap().len(), cols);
        prop_assert_eq!(props["aligns"].as_array().unwrap().len(), cols);
        for row in props["rows"].as_array().unwrap() {
            prop_assert_eq!(row.as_array().unwrap().len(), cols);
        }

        let c = quillmark_content::migrate::from_lines(&rt);
        let md = quillmark_content::markdown::to_markdown(&c);
        let back = markdown::from_markdown(&md).unwrap().content;
        prop_assert_eq!(&c, &back, "table not a fixed point.\n  md: {:?}", md);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// The `install` lane.
    #[test]
    fn canonical_decode_never_panics(v in decode_json()) {
        let _ = quillmark_content::lines::serial::from_canonical_value(&v);
    }

    /// A line's containers inside an envelope that decodes up to them.
    #[test]
    fn container_decode_never_panics(containers in prop::collection::vec(decode_json(), 0..4)) {
        let content = serde_json::json!({
            "text": "a",
            "lines": [{"kind": "para", "containers": containers}],
            "marks": [],
            "islands": [],
        });
        let _ = quillmark_content::lines::serial::from_canonical_value(&content);
    }
}

/// Line-form shapes the model refuses migrate to the nearest it holds: a
/// table sharing its line takes a block of its own, and an anchor id held
/// twice keeps its first holder.
#[test]
fn a_shape_the_model_refuses_migrates_valid() {
    let mut rt = table_content(
        vec!["none"],
        vec![json!({"marks": [], "text": "a"})],
        vec![],
    );
    rt.text = "before\u{FFFC}after".into();
    rt.marks
        .push(Mark::new(0, 6, MarkKind::Anchor { id: "c1".into() }));
    rt.marks
        .push(Mark::new(7, 12, MarkKind::Anchor { id: "c1".into() }));
    let v2 = from_lines(&rt.into_lines());
    assert_eq!(v2.validate(), Ok(()));
    assert_eq!(v2.text, "before\n\u{FFFC}\nafter");
    assert_eq!(v2.anchors.len(), 1);
    assert_eq!((v2.anchors[0].start, v2.anchors[0].end), (0, 6));
}
