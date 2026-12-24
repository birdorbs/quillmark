//! `locate` over generated content: text from a few letters, spaces, line
//! breaks and footnote slots, so quotes repeat and contexts collide. It never
//! panics, and an anchor's own context finds it or nothing.

use proptest::prelude::*;

use super::locate;
use crate::anchors::{AnchorContext, anchor_contexts};
use crate::markdown::from_plaintext;
use crate::model::{Anchor, Block, BlockKind, Content, ISLAND_SLOT, Island, IslandType, NOTE_SLOT};

fn content(text: &str) -> Content {
    let blocks = (0..text.matches('\n').count() + 1)
        .map(|n| Block::new(format!("b{n}"), BlockKind::Para))
        .collect();
    let islands = (0..text.matches(ISLAND_SLOT).count())
        .map(|i| {
            Island::new(format!("isl-{i}"), IslandType::Footnote)
                .with_slots([(NOTE_SLOT.to_string(), from_plaintext("note"))].into())
        })
        .collect();
    Content {
        text: text.to_string(),
        blocks,
        islands,
        ..Content::empty()
    }
}

fn text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec!['a', 'b', 'a', 'b', ' ', '\n', ISLAND_SLOT]),
        0..max,
    )
    .prop_map(String::from_iter)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn locate_never_panics_on_any_selector(
        field in text(60),
        quote in text(8),
        prefix in text(40),
        suffix in text(40),
        spans in prop::collection::vec((0usize..70, 0usize..12), 0..3),
    ) {
        let rt = content(&field);
        prop_assume!(rt.validate().is_ok());
        let ctx = AnchorContext::new("c", quote, prefix, suffix);
        let spans: Vec<(usize, usize)> = spans.into_iter().map(|(s, n)| (s, s + n)).collect();
        for inserted in [None, Some(spans.as_slice())] {
            if let Some((start, end)) = locate(&rt, &ctx, inserted) {
                prop_assert!(start <= end && end <= rt.len_scalars());
                prop_assert_eq!(rt.text.chars().skip(start).take(end - start).collect::<String>(), ctx.quote.clone());
            }
        }
    }

    #[test]
    fn an_anchors_own_context_finds_it_or_nothing(
        field in text(60),
        a in 0usize..61,
        b in 0usize..61,
    ) {
        let mut rt = content(&field);
        let len = rt.len_scalars();
        let (start, end) = (a.min(b).min(len), a.max(b).min(len));
        rt.anchors.push(Anchor::new("c", start, end));
        prop_assume!(rt.validate().is_ok());
        let ctx = anchor_contexts(&rt).remove(0);
        if let Some(found) = locate(&rt, &ctx, None) {
            prop_assert_eq!(found, (start, end));
        }
    }
}
