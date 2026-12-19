#![cfg(feature = "typst")]
use quillmark::{Document, Engine};
mod common;

#[test]
fn caption_click() {
    let dir = "/home/claude/spike/quills/report";
    let files: Vec<(String, String)> = ["Quill.yaml", "plate.typ"]
        .iter()
        .map(|f| (f.to_string(), std::fs::read_to_string(format!("{dir}/{f}")).unwrap()))
        .collect();
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let quill = common::quill_from_files(&refs);
    let md = std::fs::read_to_string("/home/claude/spike/docs/click.md").unwrap();
    let doc = Document::parse(&md).expect("parse").document;
    let session = Engine::new().open(&quill, &doc, common::test_date()).expect("open");
    for r in session.regions() {
        println!("region {} page {} rect {:?} span {:?}", r.field, r.page, r.rect, r.span);
    }
    for (what, x, y) in [("Before", 88.1, 695.7), ("Dead cell", 294.3, 651.9), ("caption 'Table' number", 225.2, 631.9),
        ("caption word", 284.0, 631.9), ("caption ref", 377.3, 631.9), ("ref in prose", 187.7, 695.7), ("After", 84.1, 610.9)] {
        println!("{what:>24}: {:?}", session.position_at(0, x, y, 2.0));
    }
    let body = &doc.main().body().text;
    println!("body text: {:?}", body);
}
