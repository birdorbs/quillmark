//! How long the content engine takes on long values, in a release build:
//! `cargo test --release -p quillmark-content --test speed -- --ignored
//! --nocapture`. A long change is a document of 4000 paragraphs of about 72
//! characters and a change of one step per paragraph. A long value is 20000
//! list items, quotes and paragraphs nested in containers, with `x-` marks and
//! anchors. The interactive target is a field of 20000 blocks or 500000
//! characters. Import, decode and repair stay linear on each shape that would
//! make a pass over the whole text per construct quadratic.

use quillmark_content::change::{AnchorStep, Change, MarkStep, Splice, Step, apply, invert};
use quillmark_content::diff::{diff, replace, revise};
use quillmark_content::markdown::{from_markdown, to_markdown, to_markdown_annotated};
use quillmark_content::model::{Anchor, Block, BlockKind, Content, ISLAND_SLOT, Mark, MarkKind};
use quillmark_content::repair::{Raw, repair};
use quillmark_content::table::Table;
use quillmark_content::units::{Utf16, change_from_scalars, change_to_scalars};
use serde_json::{Map, Value, json};
use std::hint::black_box;
use std::time::Instant;

const PARA: &str =
    "holds **some bold words**, _a few italic ones_, and a [link](https://x.io) to end it.";

fn document(n: usize) -> Content {
    let md: Vec<String> = (0..n)
        .map(|i| match i % 25 {
            0 => format!("## Section {i:05} holds the end of a part"),
            _ => format!("Para {i:05} {PARA}"),
        })
        .collect();
    let mut c = quillmark_content::markdown::from_markdown(&md.join("\n\n"))
        .unwrap()
        .content;
    let anchors: Vec<Anchor> = c
        .block_ranges()
        .iter()
        .enumerate()
        .filter(|(k, _)| k % 10 == 3)
        .map(|(k, &(s, _))| Anchor::new(format!("c-{k}"), s + 5, s + 10))
        .collect();
    c.anchors = anchors;
    c.normalize();
    c.validate().unwrap();
    c
}

/// One step per block, front to back, each at an offset the steps before it
/// moved: `word` rewritten in most, and a mark, an anchor or a split in the
/// rest.
fn change(d: &Content, word: &str, to: &str, tag: &str) -> Change {
    let texts = d.block_texts();
    let mut shift = 0isize;
    let mut steps = Vec::new();
    for (k, &(start, _)) in d.block_ranges().iter().enumerate() {
        let text = &texts[k];
        let Some(byte) = text.find(word) else {
            continue;
        };
        let at = (start + text[..byte].chars().count()).wrapping_add_signed(shift);
        let len = word.chars().count();
        steps.push(match k % 10 {
            7 => Step::Mark(MarkStep::Add {
                mark: Mark::new(at, at + len, MarkKind::Strong),
                quote: None,
            }),
            8 => Step::Anchor(AnchorStep::Place {
                anchor: Anchor::new(format!("{tag}-{k}"), at, at + len),
                quote: None,
            }),
            9 => {
                shift += 1;
                let block = Block::new(format!("{tag}{k}"), BlockKind::Para);
                Step::Splice(Splice {
                    blocks: vec![block],
                    ..Splice::new(at + len, "", "\n")
                })
            }
            _ => {
                shift += to.chars().count() as isize - len as isize;
                Step::Splice(Splice::new(at, word, to))
            }
        });
    }
    Change::new(steps)
}

/// The best of three runs, in milliseconds.
fn time<T>(f: impl Fn() -> T) -> f64 {
    (0..3)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::MAX, f64::min)
}

/// Prints each measure beside its limit and fails on those past it.
fn gate(limits: &[(&str, f64)], took: &[f64]) {
    assert_eq!(limits.len(), took.len());
    let mut over = Vec::new();
    for ((what, limit), t) in limits.iter().zip(took) {
        println!("{what}: {t:.2} of {limit}");
        if t > limit {
            over.push(format!("{what} {t:.2} > {limit}"));
        }
    }
    assert!(over.is_empty(), "past budget: {}", over.join(", "));
}

/// The 288k-character case's limits in milliseconds: five times the targets
/// of 100 to apply and 200 to invert, and about ten times what a laptop takes
/// for the rest, which a pass that walks the whole text per step overruns.
const BUDGET: [(&str, f64); 4] = [
    ("apply", 500.0),
    ("invert", 1000.0),
    ("diff", 1500.0),
    ("utf16", 500.0),
];

#[test]
#[ignore = "a release-build timing, run on its own"]
fn a_long_change_applies_inverts_and_diffs_in_time() {
    let d = document(4000);
    let mine = change(&d, "holds", "carries", "m");
    let after = apply(&d, &mine).unwrap().content;
    let took = [
        time(|| apply(&d, &mine).unwrap()),
        time(|| invert(&mine, &d).unwrap()),
        time(|| apply(&d, &diff(&d, &after).unwrap()).unwrap()),
        time(|| {
            change_to_scalars(&change_from_scalars(&mine, &d, Utf16).unwrap(), &d, Utf16).unwrap()
        }),
    ];
    gate(&BUDGET, &took);
}

fn ext(name: &str, n: usize) -> MarkKind {
    let mut attrs = Map::new();
    attrs.insert("n".into(), n.into());
    MarkKind::Ext {
        name: format!("x-{name}"),
        attrs,
    }
}

/// `n` items: runs of a nested bullet list, an ordered list and a quote
/// between paragraphs, with an `x-` mark on one item in three and an anchor on
/// one in seven.
fn long_value(n: usize) -> (String, Content) {
    let md: Vec<String> = (0..n)
        .map(|i| match i % 40 {
            0 => format!("\n## Part {i:05}\n"),
            1..=19 if i % 5 == 3 => format!("  - nested {i:05} item with *one* word"),
            1..=19 => format!("- item {i:05} carries a word"),
            20 => format!("\nThe paragraph {i:05} sits between lists.\n"),
            21..=34 => format!("{}. step {i:05} carries a word", i - 20),
            _ => format!("\n> quoted {i:05} carries a word"),
        })
        .collect();
    let md = md.join("\n");
    let mut c = from_markdown(&md).unwrap().content;
    let ranges = c.block_ranges();
    c.marks.extend(
        ranges
            .iter()
            .enumerate()
            .filter(|(k, _)| k % 3 == 1)
            .map(|(k, &(s, e))| Mark::new(s, e.min(s + 6), ext("tag", k % 4))),
    );
    c.anchors = ranges
        .iter()
        .enumerate()
        .filter(|(k, _)| k % 7 == 2)
        .map(|(k, &(s, _))| Anchor::new(format!("a-{k}"), s + 2, s + 4))
        .collect();
    c.normalize();
    c.validate().unwrap();
    assert!(
        !c.containers.is_empty()
            && c.marks
                .iter()
                .any(|m| matches!(m.kind, MarkKind::Ext { .. }))
    );
    (md, c)
}

/// A value whose one `x-` mark per line would be cut at every break of the
/// text it spans: refused at decode, before it multiplies.
fn multiplying_value(n: usize) -> Value {
    let text = vec!["ab"; n].join("\n");
    let len = text.chars().count();
    let blocks: Vec<Value> = (0..n)
        .map(|i| json!({"id": format!("b{i}"), "kind": "para"}))
        .collect();
    let marks: Vec<Value> = (0..n)
        .map(|i| json!({"start": 0, "end": len, "type": "x-a", "attrs": {"n": i}}))
        .collect();
    json!({"text": text, "blocks": blocks, "marks": marks})
}

/// The 20000-item value's limits in milliseconds, about five times what a
/// loaded laptop takes: a lookup by scan per block overruns revise and
/// replace, a walk per repaired container overruns repair, and a mark cut at
/// every break before it is counted overruns refuse.
const VALUE_BUDGET: [(&str, f64); 7] = [
    ("splice", 600.0),
    ("revise", 2500.0),
    ("replace", 1500.0),
    ("repair", 1000.0),
    ("import", 600.0),
    ("decode", 600.0),
    ("refuse", 100.0),
];

#[test]
#[ignore = "a release-build timing, run on its own"]
fn a_long_value_writes_revises_repairs_and_decodes_in_time() {
    let (md, d) = long_value(20000);
    let middle = d.block_ranges()[d.blocks.len() / 2].0;
    let one = Change::new(vec![Step::Splice(Splice::new(middle, "", "new "))]);
    let after = apply(&d, &one).unwrap().content;
    let revised = one_word(&d);
    let value = d.to_value();
    let multiplying = multiplying_value(2000);
    let took = [
        time(|| apply(&d, &one).unwrap()),
        time(|| revise(&d, &revised).unwrap()),
        time(|| replace(&d, &after).unwrap()),
        time(|| repair(Raw::from(&d))),
        time(|| from_markdown(&md).unwrap()),
        time(|| Content::from_value(&value).unwrap()),
        time(|| Content::from_value(&multiplying).unwrap_err()),
    ];
    gate(&VALUE_BUDGET, &took);
}

/// The interactive target in milliseconds, a one-word revise and a replace of
/// a 20000-item list and a repair of a valid 10000-item one, each at the twice
/// itself a CI runner may take beyond a laptop.
const TARGET: [(&str, f64); 3] = [
    ("revise", 2.0 * 300.0),
    ("replace", 2.0 * 300.0),
    ("repair", 2.0 * 50.0),
];

/// The most a linear pass may grow over two doublings: four times, and the
/// allocator's and caches' share past it, under the 16 of a quadratic pass.
/// Over one, a runner's noise and the step where a text outgrows a cache read
/// as growth.
const LINEAR: f64 = 9.0;

fn plain_list(n: usize) -> Content {
    let md: Vec<String> = (0..n)
        .map(|i| format!("- item {i:05} carries a word"))
        .collect();
    from_markdown(&md.join("\n")).unwrap().content
}

/// `d`'s markdown with one word near its middle rewritten.
fn one_word(d: &Content) -> String {
    let written = to_markdown(d);
    let at = written.len() / 2 + written[written.len() / 2..].find("word").unwrap();
    format!("{}phrase{}", &written[..at], &written[at + 4..])
}

#[test]
#[ignore = "a release-build timing, run on its own"]
fn the_interactive_target_holds_its_budgets() {
    let list = plain_list(20000);
    let revised = one_word(&list);
    let after = revise(&list, &revised).unwrap().content;
    let half = plain_list(10000);
    let took = [
        time(|| revise(&list, &revised).unwrap()),
        time(|| replace(&list, &after).unwrap()),
        time(|| repair(Raw::from(&half))),
    ];
    gate(&TARGET, &took);
}

/// Markdown whose shape makes a pass over the whole text per construct a
/// quadratic one, each of `n` constructs.
const SHAPES: [(&str, fn(usize) -> String); 4] = [
    ("paragraphs of nothing", |n| "*a*\n\n[](x)\n\n".repeat(n)),
    ("a cell's `<p>`s", |n| {
        let (tags, space) = ("a<p>".repeat(n), " ".repeat(4 * n));
        format!("<table><td>{tags}{space}</td></table>")
    }),
    ("tables on a line", |n| {
        format!("{}{}", "<table></table>".repeat(n), " ".repeat(8 * n))
    }),
    ("references to a note that drops", |n| {
        format!("{}\n\n[^b]: x\n\n    > [^a]: y\n", "[^a]".repeat(n))
    }),
];

#[test]
#[ignore = "a release-build timing, run on its own"]
fn no_shape_makes_import_decode_or_repair_quadratic() {
    let ((md_small, small), (md_large, large)) = (long_value(5000), long_value(20000));
    let import = |md: &str| time(|| from_markdown(md).unwrap());
    let decode = |v: Value| time(|| Content::from_value(&v).unwrap());
    let mut growth = vec![
        ("an import of lists", import(&md_large) / import(&md_small)),
        (
            "a decode of lists",
            decode(large.to_value()) / decode(small.to_value()),
        ),
    ];
    growth.extend(
        SHAPES
            .iter()
            .map(|(what, shape)| (*what, import(&shape(80_000)) / import(&shape(20_000)))),
    );
    let orphans = |n| Raw {
        text: "a\u{FFFC}b\r".repeat(n),
        ..Raw::from(&Content::empty())
    };
    let took = |n| time(|| repair(orphans(n)));
    growth.push(("a repair of orphans", took(80_000) / took(20_000)));
    let (what, ratios): (Vec<_>, Vec<_>) = growth.into_iter().unzip();
    gate(
        &what.into_iter().map(|w| (w, LINEAR)).collect::<Vec<_>>(),
        &ratios,
    );
}

/// Two tables each under the cell limit pass the import's budget for a
/// document's tables together; a revise with the read keeps every row of the
/// second, as it does an edit beside them.
#[test]
#[ignore = "a hundred thousand cells, a minute in a debug build: run with --release"]
fn a_revise_keeps_the_rows_of_tables_past_the_import_budget() {
    let rows = quillmark_content::MAX_TABLE_CELLS / 4;
    let table = |tag: &str| {
        let body: String = (0..rows).map(|r| format!("| {tag}{r} | x |\n")).collect();
        from_markdown(&format!("| a | b |\n| - | - |\n{body}"))
            .unwrap()
            .content
    };
    let (one, two) = (table("p"), table("q"));
    let mut second = two.islands[0].clone();
    second.id = "isl-1".into();
    let c = Content {
        text: format!("{ISLAND_SLOT}\n{ISLAND_SLOT}\nTail."),
        blocks: vec![
            one.blocks[0].clone(),
            Block::new("b1", BlockKind::Para),
            Block::new("b2", BlockKind::Para),
        ],
        islands: vec![one.islands[0].clone(), second],
        ..Content::empty()
    };
    assert_eq!(c.validate(), Ok(()));
    let read = to_markdown_annotated(&c).markdown;
    let rows_of = |c: &Content| {
        c.islands
            .iter()
            .map(|i| Table::read(&i.props).unwrap().rows.len())
            .collect::<Vec<_>>()
    };
    let cut = from_markdown(&read).unwrap().content;
    assert!(
        rows_of(&cut)[1] < rows + 1,
        "a cold import cuts the second table"
    );
    let done = apply(
        &c,
        &revise(&c, &read.replace("Tail.", "Tail, edited."))
            .unwrap()
            .change,
    )
    .unwrap()
    .content;
    assert_eq!(rows_of(&done), [rows + 1, rows + 1]);
    assert_eq!(done.islands, c.islands);
}
