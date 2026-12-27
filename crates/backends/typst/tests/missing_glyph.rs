//! Laid-out text no loaded font covers warns `typst::missing_glyph`, naming each
//! character once.

mod common;

fn missing(a: &str) -> Vec<String> {
    warnings("#set text(font: \"Roboto\")", a, "typst::missing_glyph")
}

fn warnings(preamble: &str, a: &str, code: &str) -> Vec<String> {
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  document:\n    fields:\n      a:\n        type: text\n"),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{preamble}\n#qm.data.a\n"),
    );
    let session = common::open(&quill, &serde_json::json!({ "a": a }));
    session
        .warnings()
        .iter()
        .filter(|d| d.code.as_deref() == Some(code))
        .map(|d| d.message.clone())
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
