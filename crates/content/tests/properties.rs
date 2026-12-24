//! The content property suite: the exact round-trip
//! (`import(export(rt)) == rt`), canonical serialization, and the JSON doors refusing
//! rather than panicking on what a caller hands them.

mod generate;

use generate::{decode_json, delimiter_run, document, grid_props};
use proptest::prelude::*;
use quillmark_content::change::{Change, apply};
use quillmark_content::markdown::{from_markdown, to_markdown, to_markdown_annotated};
use quillmark_content::model::{Anchor, Content, HARD_BREAK, Island, IslandType, Mark, MarkKind};
use quillmark_content::table::Table;
use quillmark_content::view::{self, Cell};
use serde_json::{Value, json};

/// The mint's fixed point: normalizing again changes nothing. Paired with
/// `validate`, which reports what the mint cannot repair, it is the oracle
/// over a built content.
fn renormalized(c: &Content) -> Content {
    let mut again = c.clone();
    again.normalize();
    again
}

/// One paragraph holding `text`, each `\n` in it a hard break, under `marks`
/// and holding `islands`, as the mint settles it.
fn paragraph(text: &str, marks: Vec<Mark>, islands: Vec<Island>) -> Content {
    let mut c = Content::empty();
    c.text = text.replace('\n', &HARD_BREAK.to_string());
    c.marks = marks;
    c.islands = islands;
    c.normalize();
    c
}

/// The slot of the first body cell of the content's first table.
fn body_slot(c: &Content) -> String {
    let table = Table::read(&c.islands[0].props).unwrap();
    table.slot(1, 0).unwrap().to_string()
}

fn body_cell(c: &Content) -> Cell {
    view::cell(&c.islands[0].slots[&body_slot(c)])
}

/// A table of one header cell over one body cell, the body cell holding
/// `text` under `marks`.
fn one_cell_table(text: &str, marks: Vec<Mark>) -> Content {
    let mut c = from_markdown("| h |\n| --- |\n| x |").unwrap().content;
    let slot = body_slot(&c);
    c.islands[0]
        .slots
        .insert(slot, paragraph(text, marks, Vec::new()));
    c.normalize();
    c
}

/// The formatting kinds an editor can lay over a span, two font families
/// included.
const OV_KINDS: u8 = 6;

fn ov_kind(i: u8) -> MarkKind {
    match i % OV_KINDS {
        0 => MarkKind::Strong,
        1 => MarkKind::Emph,
        2 => MarkKind::Strike,
        3 => MarkKind::Underline,
        4 => MarkKind::FontFamily {
            name: "Carlito".into(),
        },
        _ => MarkKind::FontFamily {
            name: "Noto Serif".into(),
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Export∘import is the identity, and every imported content
    /// satisfies its invariants.
    #[test]
    fn content_round_trip_and_invariants(md in document()) {
        let rt = from_markdown(&md).unwrap().content;
        prop_assert_eq!(rt.validate(), Ok(()), "invariants for {:?}", md);
        prop_assert_eq!(&renormalized(&rt), &rt, "import is not the mint's fixed point for {:?}", md);

        let md2 = to_markdown(&rt);
        let rt2 = from_markdown(&md2).unwrap().content;
        prop_assert_eq!(&rt, &rt2, "not a fixed point.\n in:  {:?}\n out: {:?}", md, md2);
        prop_assert_eq!(Content::from_value(&rt.to_value()), Ok(rt));
    }

    /// The line edges `document()` cannot reach. Markdown mints no
    /// line leading or trailing with whitespace, and `plain_word` pins its first
    /// char alphanumeric so no block marker leads a token; an editor's change
    /// and `from_plaintext` mint both freely.
    #[test]
    fn edge_whitespace_and_block_markers_round_trip(
        lead in prop::collection::vec(prop::sample::select(vec![' ', '\t']), 0..5),
        body in prop::sample::select(vec![
            "foo", "- item", "# h", "1. x", "> q", "===", "+ p", "***", "a b", ": d", ":",
        ]),
        trail in prop::collection::vec(prop::sample::select(vec![' ', '\t']), 0..5),
        second in prop::option::of(prop::sample::select(vec!["===", "---", "  x", "y  ", ": d", "1. x", "> q", "a_b_c"])),
    ) {
        let mut text: String = lead.into_iter().collect();
        text.push_str(body);
        text.extend(trail);
        if let Some(s) = &second {
            text.push('\n');
            text.push_str(s);
        }
        let rt = paragraph(&text, Vec::new(), Vec::new());
        prop_assume!(rt.validate().is_ok());

        let md = to_markdown(&rt);
        let rt2 = from_markdown(&md).unwrap().content;
        prop_assert_eq!(&rt2.text, &rt.text,
            "text drifted.\n in:  {:?}\n md:   {:?}\n out: {:?}", rt.text, md, rt2.text);
        prop_assert_eq!(&rt, &rt2, "not a fixed point: {:?}", md);
    }

    /// Editor marks over *mixed* text stay text-safe: the punctuation, symbol,
    /// emoji, and whitespace. A mark whose edge
    /// falls between a word char and a punctuation/symbol/whitespace char is not
    /// representable under CommonMark flanking, so the verify-and-drop net drops
    /// it rather than leak a delimiter. Formatting may be lost; the text is not.
    #[test]
    fn editor_marks_over_mixed_text_are_text_safe(
        mid in prop::collection::vec(
            prop::sample::select(vec![
                'a', 'b', '9', '你', '.', ',', '#', '_', '*', '~', '✓', '€', '😀', ' ',
            ]),
            2..10,
        ),
        specs in prop::collection::vec((0usize..64, 0usize..64, 0u8..OV_KINDS), 0..4),
    ) {
        // Word-char edges keep the mark-free baseline a round-trip fixed point;
        // the mixed chars live in the interior, where marks clash with flanking
        // anyway.
        let text: String = std::iter::once('a')
            .chain(mid)
            .chain(std::iter::once('a'))
            .collect();
        let n = text.chars().count();
        let plain = paragraph(&text, Vec::new(), Vec::new());
        prop_assume!(plain.validate().is_ok());
        prop_assume!(plain.len_scalars() == n);
        // Require the mark-free text to be a fixed point already, so a later
        // mismatch is mark-induced rather than an orthogonal markdown limit.
        prop_assume!(from_markdown(&to_markdown(&plain)).unwrap().content.text == plain.text);

        let marks: Vec<Mark> = specs
            .iter()
            .map(|&(a, b, k)| {
                let (s, e) = (a % (n + 1), b % (n + 1));
                Mark::new(s.min(e), s.max(e), ov_kind(k))
            })
            .filter(|m| m.start < m.end)
            .collect();
        let rt = paragraph(&text, marks, Vec::new());
        prop_assert_eq!(rt.validate(), Ok(()), "editor marks left content invalid");
        prop_assert_eq!(&renormalized(&rt), &rt, "editor marks left a repairable shape");

        let md = to_markdown(&rt);
        let rt2 = from_markdown(&md).unwrap().content;
        // No clipped or dropped mark leaks a delimiter into the text. Mark
        // fidelity is not promised, only that the text survives.
        prop_assert_eq!(&rt2.text, &rt.text,
            "editor mark corrupted text.\n text: {:?}\n md:   {:?}\n out:  {:?}",
            rt.text, md, rt2.text);
        prop_assert_eq!(&from_markdown(&to_markdown(&rt2)).unwrap().content.text, &rt.text,
            "text drifted on the second cycle: {:?}", md);
    }

    /// The marks here are the *parser's* own matches, so a run reaches the
    /// nestings (`*¡*0*౸*0` is emphasis inside emphasis) and `***`
    /// re-segmentations the editor ops above cannot mint. Same-kind marks
    /// union, so a nested pair collapses to one span and the emission spells
    /// fewer delimiters than the source did: markdown source moves under the
    /// projection. The text under it does not, and the emission is its own
    /// fixed point — the net returns a rendering whose marks re-import where it
    /// put them, so what the second pass reads is what the first pass wrote.
    #[test]
    fn a_delimiter_run_keeps_its_text(src in delimiter_run()) {
        let once = from_markdown(&src).unwrap().content;
        let md = to_markdown(&once);
        let twice = from_markdown(&md).unwrap().content;
        prop_assert_eq!(&twice.text, &once.text,
            "text drifted.\n in:  {:?}\n md:  {:?}\n out: {:?}", src, md, twice.text);

        prop_assert_eq!(&to_markdown(&twice), &md,
            "the emission is not a fixed point.\n in:  {:?}\n md:  {:?}", src, md);
    }

    /// Image alt and image/link URLs carry the markup- and
    /// destination-terminating specials the codec must escape for the
    /// island/link to survive export∘import. Built directly in the shape import
    /// produces, so the escaper is hit without fighting source-level quirks.
    #[test]
    fn image_and_link_specials_round_trip(
        alt in r"[a-z0-9\]\[\\&<>*_~#().+ -]{0,10}",
        img_url in r"[a-z0-9 ()&<>\\]{0,10}",
        link_url in r"[a-z0-9 ()&<>\\]{0,10}",
    ) {
        // Import trims alt, so match that to stay in the fixed-point domain.
        let alt = alt.trim().to_string();
        let text = "lnk\u{FFFC}".to_string(); // link over "lnk", image slot after
        let rt = paragraph(
            &text,
            vec![Mark::new(0, 3, MarkKind::Link { url: link_url })],
            // The id import mints for the first island, so re-import compares equal.
            vec![Island::new("isl-0", IslandType::Image)
                .with_props(json!({ "alt": alt, "src": img_url }))],
        );
        prop_assert_eq!(rt.validate(), Ok(()), "hand-built content invalid");
        prop_assert_eq!(&renormalized(&rt), &rt, "the mint left a repairable shape");
        let md = to_markdown(&rt);
        let rt2 = from_markdown(&md).unwrap().content;
        prop_assert_eq!(&rt, &rt2, "alt/url specials not a fixed point.\n  md: {:?}", md);
    }

    /// The annotated read of an imported content spells no island token,
    /// imports as the plain projection does, and lists every prose anchor
    /// once, in `(start, id)` order.
    #[test]
    fn the_annotated_read_imports_as_the_plain_one(
        md in prop_oneof![document(), delimiter_run()],
        spans in prop::collection::vec((0usize..4096, 0usize..8, any::<bool>()), 1..5),
    ) {
        let mut rt = from_markdown(&md).unwrap().content;
        let len = rt.len_scalars();
        for (k, &(at, width, zero_width)) in spans.iter().enumerate() {
            let start = at % (len + 1);
            let end = if zero_width { start } else { (start + width).min(len) };
            rt.anchors.push(Anchor::new(format!("{k}\"&<b>"), start, end));
        }
        rt.normalize();
        prop_assert_eq!(rt.validate(), Ok(()), "anchored content invalid for {:?}", md);

        let plain = to_markdown(&rt);
        let read = to_markdown_annotated(&rt);
        prop_assert!(!read.markdown.contains("<qm-island"), "a generated island has no markdown: {:?}", read.markdown);
        prop_assert_eq!(
            from_markdown(&read.markdown).unwrap().content,
            from_markdown(&plain).unwrap().content,
            "the read imports apart from the plain projection.\n read:  {:?}\n plain: {:?}",
            read.markdown, plain
        );
        let mut want: Vec<(usize, &str)> = rt.anchors.iter().map(|a| (a.start, a.id.as_str())).collect();
        want.sort_unstable();
        let got: Vec<&str> = read.anchors.iter().map(|a| a.id.as_str()).collect();
        prop_assert_eq!(got, want.into_iter().map(|(_, id)| id).collect::<Vec<_>>());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Editor marks over a cell holding `\n`: the shapes import never mints, a
    /// mark edge on a break and a code span across one, read as the content
    /// model holds the cell, its marks parted at each break. The text and the
    /// row survive whatever the marks.
    #[test]
    fn editor_marks_over_a_cell_break_are_text_safe(
        chars in prop::collection::vec(
            prop::sample::select(vec!['a', 'b', '9', '\n', ' ']),
            1..10,
        ),
        specs in prop::collection::vec((0usize..64, 0usize..64, 0u8..=OV_KINDS), 0..4),
    ) {
        let text: String = chars.into_iter().collect();
        let n = text.chars().count();
        let marks: Vec<Mark> = specs
            .iter()
            .map(|&(a, b, k)| {
                let (s, e) = (a % (n + 1), b % (n + 1));
                let kind = if k == OV_KINDS { MarkKind::Code } else { ov_kind(k) };
                Mark::new(s.min(e), s.max(e), kind)
            })
            .collect();
        let rt = one_cell_table(&text, marks);
        prop_assert_eq!(rt.validate(), Ok(()), "normalized table invalid");
        prop_assert_eq!(&renormalized(&rt), &rt, "the table mint is not a fixed point");

        let held = body_cell(&rt);
        prop_assert_eq!(&held.text, &text);
        let md = to_markdown(&rt);
        let rt2 = from_markdown(&md).unwrap().content;
        let rows = rt2.islands.first().and_then(|i| Table::read(&i.props)).map(|t| t.rows.len());
        prop_assert_eq!(rows, Some(2), "the row split: {:?}", md);
        prop_assert_eq!(&body_cell(&rt2).text, &text, "cell text drifted: {:?}", md);
        prop_assert_eq!(&from_markdown(&to_markdown(&rt2)).unwrap().content, &rt2,
            "the re-import is not a fixed point: {:?}", md);

    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// The model's door: a value shaped as content around one island of each
    /// type, its props generated, decodes or refuses, renders if it decodes,
    /// and an island insert carrying it applies or refuses.
    #[test]
    fn model_decode_never_panics(
        island_type in prop::sample::select(&["table", "footnote", "image", "math", "x-a"][..]),
        props in prop_oneof![grid_props(), decode_json()],
        slots in prop::collection::vec("s[0-3]|note", 0..3),
    ) {
        let slots: serde_json::Map<String, Value> =
            slots.into_iter().map(|s| (s, json!({"text": "a", "blocks": [{"id": "b0", "kind": "para"}]}))).collect();
        let island = json!({"id": "t0", "type": island_type, "props": props, "slots": slots});
        let value = json!({"text": "\u{FFFC}", "blocks": [{"id": "b0", "kind": "para"}], "islands": [island.clone()]});
        if let Ok(c) = Content::from_value(&value) {
            let _ = view::View::of(&c);
            let _ = to_markdown(&c);
        }
        let insert = json!({"steps": [{"island": {"at": 0, "island": island}}]});
        if let Ok(change) = Change::from_value(&insert) {
            let _ = apply(&Content::empty(), &change);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn decode_never_panics(v in decode_json()) {
        let _ = Content::from_value(&v);
    }
}
