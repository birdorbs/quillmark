//! The line form's own properties: its mint's fixed point, its canonical
//! serialization, its decoder refusing rather than panicking, and its
//! migration to the content model, over the stored values of
//! `resources/v1/content.json`.

mod generate;

use generate::decode_json;
use proptest::prelude::*;
use quillmark_content::lines::model::{Content, Island, Line, LineKind, Lines, Mark, MarkKind};
use quillmark_content::lines::serial::from_canonical_value;
use quillmark_content::markdown;
use quillmark_content::migrate::from_lines;
use quillmark_content::model::{BlockKind, Content as V2, ISLAND_SLOT, IslandType};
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

/// The mint's fixed point: normalizing again changes nothing. Paired with
/// `validate`, which reports what the mint cannot repair, it covers the
/// content's invariants.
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

/// `c` with its heading levels counted from its highest, since the line form
/// counted a source's `#`s and an import counts a text with no plain `#` from
/// `##`.
fn from_its_highest_heading(mut c: V2) -> V2 {
    let mut levels: Vec<&mut u8> = c
        .blocks
        .iter_mut()
        .filter_map(|block| match &mut block.kind {
            BlockKind::Heading { level, .. } => Some(level),
            _ => None,
        })
        .collect();
    let highest = levels.iter().map(|level| **level).min().unwrap_or(1);
    levels.iter_mut().for_each(|level| **level -= highest - 1);
    c
}

/// A stored v1 value reads as the content its source imports to, but for an
/// equation in a cell and the level headings start at, by either door, the
/// same on every read.
#[test]
fn a_stored_value_migrates_to_what_its_source_imports_to() {
    for (name, md, v1) in corpus() {
        let rt = from_canonical_value(&v1).expect(&name);
        let v2 = from_lines(&rt);
        assert_eq!(v2.validate(), Ok(()), "{name}");
        assert_eq!(from_lines(&rt), v2, "{name}");
        assert_eq!(V2::from_json(&v1.to_string()).expect(&name), v2, "{name}");
        // A sixth level migrates to strong text, and its source reads as a fifth.
        let sixth = |line: &Value| line["attrs"]["level"] == 6;
        if v1["lines"].as_array().unwrap().iter().any(sixth) {
            continue;
        }
        let imported = markdown::from_markdown(&md).expect(&name).content;
        assert_eq!(
            from_its_highest_heading(as_the_line_form_held(imported)),
            from_its_highest_heading(v2),
            "{name}"
        );
    }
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
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// A bare value, and a line's containers inside an envelope that decodes
    /// up to them.
    #[test]
    fn decode_never_panics(v in decode_json(), containers in prop::collection::vec(decode_json(), 0..4)) {
        let _ = from_canonical_value(&v);
        let content = json!({
            "text": "a",
            "lines": [{"kind": "para", "containers": containers}],
            "marks": [],
            "islands": [],
        });
        let _ = from_canonical_value(&content);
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
