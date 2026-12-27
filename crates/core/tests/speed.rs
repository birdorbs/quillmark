//! The interactive target's keystroke: one splice through `Card::write` on a
//! body of 100000 characters lands within [`BUDGET`] milliseconds, and a card
//! block of sixty nested long keys over a long flow list parses within
//! [`PARSE_BUDGET`], and five hundred rows of cells sixteen levels deep
//! validate within [`VALIDATE_BUDGET`], each checked at [`HEADROOM`] times
//! that for a CI runner.
//! Release-build timings, run by the `speed` job with `--ignored`.

use std::time::{Duration, Instant};

use quillmark_content::change::{Change, Splice, Step};
use quillmark_core::document::{Document, Target};
use quillmark_core::quill::{FileTreeNode, Quill};

const BUDGET: f64 = 5.0;

const HEADROOM: f64 = 2.0;

#[test]
#[ignore = "a release-build timing, run on its own"]
fn one_splice_writes_a_long_body_in_time() {
    let paragraphs: Vec<String> = (0..2000)
        .map(|i| format!("Paragraph {i:04} says what the forty-odd chars say."))
        .collect();
    let body = paragraphs.join("\n\n");
    assert!(
        body.chars().count() >= 100_000,
        "{} chars",
        body.chars().count()
    );
    let mut doc = Document::parse(&format!("~~~yaml\n$quill: q\n~~~\n\n{body}\n"))
        .unwrap()
        .document;
    let at = body.chars().count() / 2;
    let mut best = Duration::MAX;
    for _ in 0..20 {
        let key = Change::new(vec![Step::Splice(Splice::new(at, "", "x"))]);
        let t = Instant::now();
        doc.document_card_mut()
            .apply(Target::Body, &key, None)
            .unwrap();
        best = best.min(t.elapsed());
    }
    let ms = best.as_secs_f64() * 1000.0;
    println!(
        "  splice {ms:.2} ms at {} chars (target {BUDGET} ms)",
        body.chars().count()
    );
    assert!(
        ms <= BUDGET * HEADROOM,
        "{ms:.2} ms > {BUDGET} ms x {HEADROOM}"
    );
}

const PARSE_BUDGET: f64 = 400.0;

#[test]
#[ignore = "a release-build timing, run on its own"]
fn sixty_long_keys_deep_over_a_long_flow_list_parse_in_time() {
    let mut yaml = String::from("$quill: q\n");
    for depth in 0..60u8 {
        let key = char::from(b'a' + depth % 26).to_string().repeat(1000);
        yaml.push_str(&format!("{}{key}:\n", "  ".repeat(depth.into())));
    }
    let items = vec!["x"; 200_000].join(", ");
    yaml.push_str(&format!("{}v: [{items}]\n", "  ".repeat(60)));
    let md = format!("~~~\n{yaml}~~~\n");
    let t = Instant::now();
    let _ = Document::parse(&md).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "  parse {ms:.0} ms at {} bytes (target {PARSE_BUDGET} ms)",
        md.len()
    );
    assert!(
        ms <= PARSE_BUDGET * HEADROOM,
        "{ms:.0} ms > {PARSE_BUDGET} ms x {HEADROOM}"
    );
}

const VALIDATE_BUDGET: f64 = 200.0;

#[test]
#[ignore = "a release-build timing, run on its own"]
fn cells_sixteen_levels_deep_validate_in_time() {
    let mut items = "{ type: text }".to_string();
    let mut row = "x".to_string();
    for _ in 0..16 {
        items = format!("{{ type: object, properties: {{ a: {{ type: text }}, k: {items} }} }}");
        row = format!("{{ a: y, k: {row} }}");
    }
    let yaml = format!(
        "quill: {{ name: q, version: 0.1.0, backend: typst, description: d }}\n\
         schema:\n  document:\n    fields:\n      rows: {{ type: array, items: {items} }}\n"
    );
    let contents = yaml.into_bytes();
    let files = [("Quill.yaml".to_string(), FileTreeNode::File { contents })].into();
    let quill = Quill::from_tree(FileTreeNode::Directory { files }).unwrap();
    let rows = format!("  - {row}\n").repeat(500);
    let doc = Document::parse(&format!("~~~\n$quill: q\nrows:\n{rows}~~~\n"))
        .unwrap()
        .document;
    let mut best = Duration::MAX;
    for _ in 0..3 {
        let t = Instant::now();
        assert!(quill.validate(&doc).is_empty());
        best = best.min(t.elapsed());
    }
    let ms = best.as_secs_f64() * 1000.0;
    println!("  validate {ms:.0} ms (target {VALIDATE_BUDGET} ms)");
    assert!(
        ms <= VALIDATE_BUDGET * HEADROOM,
        "{ms:.0} ms > {VALIDATE_BUDGET} ms x {HEADROOM}"
    );
}
