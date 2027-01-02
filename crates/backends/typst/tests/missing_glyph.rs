//! Laid-out text no loaded font covers warns `typst::missing_glyph`, naming each
//! character once.

mod common;

fn missing(a: &str) -> Vec<String> {
    warnings("#set text(font: \"Roboto\")", a, "typst::missing_glyph")
}

fn warnings(preamble: &str, a: &str, code: &str) -> Vec<String> {
    raised(preamble, a, code)
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn raised(preamble: &str, a: &str, code: &str) -> Vec<quillmark_core::error::Diagnostic> {
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  document:\n    fields:\n      a:\n        type: text\n"),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{preamble}\n#qm.data.a\n"),
    );
    let session = common::open(&quill, &serde_json::json!({ "a": a }));
    session
        .warnings()
        .iter()
        .filter(|d| d.code.as_deref() == Some(code))
        .cloned()
        .collect()
}

#[test]
fn a_character_no_font_covers_warns_once() {
    let warnings = missing("中文 中 ok");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(
        warnings[0],
        "no loaded font has a glyph for `中` (U+4E2D), `文` (U+6587); \
         the page draws an empty box in its place"
    );
}

#[test]
fn an_emoji_sequence_names_its_pictographs_alone() {
    let warnings = missing("👍🏽 ❤️");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!warnings[0].contains("U+FE0F"), "{}", warnings[0]);
}

/// The plate's own text and each field warn apart, a field at its address.
#[test]
fn a_missing_glyph_names_the_field_that_prints_it() {
    let raised = raised("中", "文", "typst::missing_glyph");
    let at: Vec<_> = raised
        .iter()
        .map(|d| (d.path.as_deref(), d.message.contains('文')))
        .collect();
    assert_eq!(at, [(None, false), (Some("document.a"), true)]);
}

/// The quill's one font is Latin, and the math face the engine carries has the
/// plain Greek letters without the accented one, so a word that holds both
/// prints boxes for letters it has.
#[test]
fn a_letter_some_loaded_font_has_is_not_named() {
    let font = std::fs::read(
        quillmark_fixtures::quills_path("invoice").join("assets/fonts/Figtree-Regular.ttf"),
    )
    .expect("read Figtree");
    let plate = "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.data.a\n";
    let quill = common::quill(
        &common::yaml("schema:\n  document:\n    fields:\n      a: { type: text }\n"),
        &[
            ("plate.typ", plate.as_bytes()),
            ("assets/fonts/Figtree-Regular.ttf", &font),
        ],
    );
    let session = common::open(&quill, &serde_json::json!({ "a": "Κτίριο όροφοι" }));
    let missing: Vec<_> = session
        .warnings()
        .iter()
        .filter(|d| d.code.as_deref() == Some("typst::missing_glyph"))
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!(missing[0].contains('ό'), "{}", missing[0]);
    assert!(!missing[0].contains('φ'), "{}", missing[0]);
}
