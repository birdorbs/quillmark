//! `Engine::check`, the one verdict every shell that checks a quill reports, and
//! `quillmark::typst::workspace`, the export the CLI shells hand a Typst user.

#![cfg(feature = "typst")]

use quillmark::{Engine, Severity};

mod common;

const QUILL: &str = "quill:\n  name: letter\n  version: 0.1.0\n  backend: typst\n  description: A letter\ntypst:\n  plate_file: plate.typ\nschema:\n  main:\n    fields:\n      to:\n        type: text\n        example: Ada\n        description: Who it is to\n";

fn codes(check: &quillmark::QuillCheck) -> Vec<&str> {
    check
        .diagnostics
        .iter()
        .filter_map(|d| d.code.as_deref())
        .collect()
}

#[test]
fn a_sound_quill_covers_its_three_documents_and_passes() {
    let quill = common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", "Hello")]);
    let check = Engine::new().check(&quill, common::test_date());
    assert_eq!(check.covered, ["empty", "blank", "example"]);
    assert!(check.passes(true), "{:?}", check.diagnostics);
}

#[test]
fn a_plate_that_fails_fails_each_canonical_document() {
    let quill = common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", "#panic(\"no\")")]);
    let check = Engine::new().check(&quill, common::test_date());
    assert!(check.covered.is_empty());
    assert!(codes(&check).contains(&"check::document_failed"));
    assert!(!check.passes(false));
}

#[test]
fn a_root_example_file_warns_and_fails_only_under_strict() {
    let quill = common::quill_from_files(&[
        ("Quill.yaml", QUILL),
        ("plate.typ", "Hello"),
        ("example.md", "---\nQUILL: letter\n---\n"),
    ]);
    let check = Engine::new().check(&quill, common::test_date());
    let ignored = check
        .diagnostics
        .iter()
        .find(|d| d.code.as_deref() == Some("check::example_file_ignored"))
        .expect("the root example.md is named");
    assert_eq!(ignored.severity, Severity::Warning);
    assert!(check.passes(false));
    assert!(!check.passes(true));
}

#[test]
fn a_pdf_ua_shortfall_on_the_example_stays_a_warning() {
    let plate = "#import \"@local/quillmark-helper:0.2.0\" as qm\n#if qm.str(qm.data.to) != \"\" { image(\"dot.svg\") }";
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\"/></svg>";
    let quill = common::quill_from_files(&[
        ("Quill.yaml", QUILL),
        ("plate.typ", plate),
        ("dot.svg", svg),
    ]);
    let check = Engine::new().check(&quill, common::test_date());
    let ua = check
        .diagnostics
        .iter()
        .find(|d| d.code.as_deref() == Some("typst::pdf_ua"))
        .expect("the example's image has no alt text");
    assert_eq!(ua.severity, Severity::Warning);
    assert!(!codes(&check).contains(&"check::example_not_clean"));
    assert!(check.passes(false), "{:?}", check.diagnostics);
    assert!(!check.passes(true));
}

#[test]
fn a_typst_workspace_holds_the_plate_and_a_standalone_one_its_files() {
    let quill = common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", "Hello")]);
    let doc = quill.seed_document();
    let engine = Engine::new();
    let date = common::test_date();
    let ws = quillmark::typst::workspace(&engine, &quill, &doc, date, false).expect("workspace");
    assert_eq!(ws.plate_file, "plate.typ");
    let standalone =
        quillmark::typst::workspace(&engine, &quill, &doc, date, true).expect("standalone");
    assert!(
        standalone
            .files
            .iter()
            .any(|(path, _)| path.ends_with("plate.typ")),
        "{:?}",
        standalone.files.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );
}
