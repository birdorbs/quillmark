//! Region coverage on `sample_memo`, whose vendored package rebuilds body
//! paragraphs and inks the date itself: the glyphs' own origins keep each
//! address clickable.

use std::collections::HashSet;

use quillmark::{OutputFormat, RenderOptions};

use crate::common;

#[test]
fn regions_reach_the_body_the_cards_and_the_vendored_date() {
    let (engine, quill, mut doc) = common::seeded_memo();
    let mut writer = quill.writer(&mut doc);
    writer.set("date", "2026-01-02").expect("a date");
    writer
        .set("references", serde_json::json!(["AFI 33-360"]))
        .expect("references");
    let _ = writer
        .card(0)
        .expect("the indorsement card")
        .revise(
            quillmark::Target::Body,
            "The indorsement **body**, rebuilt by render-body.",
            None,
        )
        .expect("set the card body");
    let session = engine
        .open(quill, &doc, common::test_date())
        .expect("opens");

    let regions = session.regions();
    let fields: HashSet<&str> = regions.iter().map(|r| r.field.as_str()).collect();
    for expected in [
        "$body",
        "references.0",
        "signature_block",
        "$cards.indorsement.0.signature_block",
        "$cards.indorsement.0.$body",
    ] {
        assert!(fields.contains(expected), "no {expected:?} in {fields:?}");
    }

    for field in ["$body", "date"] {
        let region = regions
            .iter()
            .find(|r| r.field == field)
            .unwrap_or_else(|| panic!("no {field:?} in {fields:?}"));
        let cx = (region.rect[0] + region.rect[2]) / 2.0;
        let cy = (region.rect[1] + region.rect[3]) / 2.0;
        assert_eq!(
            session.field_at(region.page, cx, cy, 0.0).as_deref(),
            Some(field)
        );
    }

    let pdf = RenderOptions::default().with_output_format(OutputFormat::PDF);
    let render = |opts: &RenderOptions| {
        engine
            .render(quill, &doc, common::test_date(), opts)
            .expect("renders")
            .regions
    };
    assert_eq!(render(&pdf.clone().with_regions(true)), regions);
    assert!(render(&pdf).is_empty(), "the sidecar is opt-in");
}
