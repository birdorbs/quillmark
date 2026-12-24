//! `sample_memo` rebuilds its body, buffering a heading and prepending it to
//! the next element, so a block can be dropped or drawn twice. The oracle is
//! `regions()`: text that never reached the page has no span covering it.

use quillmark::Document;

use crate::common;

/// `$body` regions as (content span, top edge) pairs in content order.
fn body_regions(body: &str) -> Vec<([usize; 2], f32)> {
    let markdown = format!("~~~card-yaml\n$quill: sample_memo\n$kind: main\n~~~\n\n{body}\n");
    let (engine, quill) = common::memo();
    let parsed = Document::parse(&markdown).expect("parses").document;
    let session = engine
        .open(quill, &parsed, common::test_date())
        .expect("opens");
    let mut regions: Vec<_> = session
        .regions()
        .iter()
        .filter(|r| r.field == "$body")
        .filter_map(|r| r.span.map(|s| (s, r.rect[1])))
        .collect();
    regions.sort_by_key(|(span, _)| *span);
    regions
}

#[test]
fn every_heading_reaches_the_page() {
    for (body, want) in [
        ("one\n\n# Trailing", vec![[0, 3], [4, 12]]),
        ("- one\n- # Absorbed", vec![[0, 3], [4, 12]]),
        ("# Only", vec![[0, 4]]),
        (
            "# First\n\n# Second\n\ntext",
            vec![[0, 5], [6, 12], [13, 17]],
        ),
    ] {
        let spans: Vec<_> = body_regions(body).into_iter().map(|(s, _)| s).collect();
        assert_eq!(spans, want, "{body:?}");
    }
}

/// `show par` sees neither block, so each is collected by its own rule.
#[test]
fn a_display_equation_and_a_code_block_reach_the_page() {
    let tops: Vec<f32> = body_regions("one\n\n$$x$$\n\n```\ncode\n```\n\ntwo\n\n- a\n\n  $$y$$")
        .into_iter()
        .map(|(_, top)| top)
        .collect();
    assert_eq!(tops.len(), 6, "{tops:?}");
    assert!(
        tops.is_sorted_by(|a, b| a > b),
        "in order down the page: {tops:?}"
    );
}
