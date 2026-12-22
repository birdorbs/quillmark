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

/// Two rows raising one Typst warning are one diagnostic, counted once.
#[test]
fn the_example_heading_counts_the_diagnostics_listed_under_it() {
    let yaml = QUILL.replace(
        "    fields:\n",
        "    body:\n      example: \"- one\\n\\nafter\\n\\n- two\\n\"\n    fields:\n",
    );
    let plate = "#import \"@local/quillmark-helper:0.2.0\" as qm\n#par(qm.data.at(\"$body\", default: \"\"))\n";
    let quill = common::quill_from_files(&[("Quill.yaml", &yaml), ("plate.typ", plate)]);
    let check = Engine::new().check(&quill, common::test_date());
    let at = check
        .diagnostics
        .iter()
        .position(|d| d.code.as_deref() == Some("check::example_not_clean"))
        .expect("the example is not clean");
    let listed = check.diagnostics.len() - at - 1;
    assert!(listed > 0);
    assert!(
        check.diagnostics[at]
            .message
            .contains(&format!(" {listed} diagnostic")),
        "{:?}",
        check.diagnostics
    );
}

#[test]
fn a_typst_workspace_holds_the_plate_and_a_standalone_one_its_files() {
    let quill = common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", "Hello")]);
    let doc = quill.seed_document();
    let engine = Engine::new();
    let date = common::test_date();
    let ws = quillmark::typst::workspace(&engine, &quill, &doc, date, &Default::default(), false)
        .expect("workspace");
    assert_eq!(ws.plate_file, "plate.typ");
    let standalone =
        quillmark::typst::workspace(&engine, &quill, &doc, date, &Default::default(), true)
            .expect("standalone");
    assert!(
        standalone
            .files
            .iter()
            .any(|(path, _)| path.ends_with("plate.typ")),
        "{:?}",
        standalone.files.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );
}
