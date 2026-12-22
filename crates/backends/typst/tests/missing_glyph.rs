//! Laid-out text no loaded font covers warns `typst::missing_glyph`, naming each
//! character once.

use quillmark_core::backend::Backend;
use quillmark_typst::TypstBackend;

mod common;

fn missing(a: &str) -> Vec<String> {
    warnings("#set text(font: \"Roboto\")", a, "typst::missing_glyph")
}

fn warnings(preamble: &str, a: &str, code: &str) -> Vec<String> {
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  main:\n    fields:\n      a:\n        type: text\n"),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{preamble}\n#qm.data.a\n"),
    );
    let session = TypstBackend::default()
        .open(
            &quill,
            &serde_json::json!({ "a": a }),
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("the plate compiles");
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

/// Typst has no face to draw a box from where a text's families are all
/// missing, and its own default family is one no quill has to ship.
#[test]
fn a_plate_naming_no_family_the_quill_holds_draws_the_box_too() {
    let libertinus = "#set text(font: \"Libertinus Serif\")";
    for preamble in ["", libertinus] {
        let boxed = warnings(preamble, "中 ok", "typst::missing_glyph");
        assert_eq!(boxed.len(), 1, "{preamble}: {boxed:?}");
    }
    assert_eq!(
        warnings(libertinus, "ok", "typst::compile"),
        ["unknown font family: libertinus serif"]
    );
}

#[test]
fn an_emoji_sequence_names_its_pictographs_alone() {
    let warnings = missing("👍🏽 ❤️");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(!warnings[0].contains("U+FE0F"), "{}", warnings[0]);
}

/// One unbroken word lays out as one text item, whose glyph ranges saturate
/// at `u16::MAX` bytes, inside a two-byte character here.
#[test]
fn a_word_past_64_kib_of_uncovered_text_warns() {
    let warnings = missing(&"ա".repeat(33_000));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("U+0561"), "{}", warnings[0]);
}

#[test]
fn covered_text_warns_nothing() {
    assert!(missing("plain text, ünïcödé").is_empty());
}

#[test]
fn text_the_page_never_draws_warns_nothing() {
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  main:\n    fields:\n      a:\n        type: text\n"),
        "#set text(font: \"Roboto\")\n#link(\"https://例え.jp/パス\")[idn]\n",
    );
    let session = TypstBackend::default()
        .open(
            &quill,
            &serde_json::json!({ "a": "中文" }),
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("the plate compiles");
    assert!(
        session
            .warnings()
            .iter()
            .all(|d| d.code.as_deref() != Some("typst::missing_glyph"))
    );
}
