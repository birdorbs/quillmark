use std::collections::HashSet;

use crate::layout::{BracketHint, ItemKind, ItemRef, LayoutDoc, NodeId, NodeKind, Notice};

use super::tables::tabbed_hint;

use super::Lower;
use crate::notice::Code;

impl<'a> Lower<'a> {
    /// What this lowering found, then what the tree as a whole shows.
    pub(super) fn notices(&mut self) -> Vec<Notice> {
        let doc = self.doc;
        let t = &mut self.tally;
        t.count(Code::LinkScript, "", unsafe_links(doc));
        t.count(Code::DirectionDropped, "", right_to_left(doc));
        t.count(Code::HintMisused, "", misused_hints(doc));
        for (family, shown) in &self.flattened {
            let about = crate::notice::flattened(family, shown);
            t.raise(Code::FontWeightFlattened, &about);
        }
        for (code, page) in dropped(doc, &self.consumed) {
            t.count_on(code, "", page);
        }
        t.notices()
    }
}

/// The links whose target is not carried.
fn unsafe_links(doc: &LayoutDoc) -> usize {
    doc.nodes
        .iter()
        .filter(|n| matches!(&n.kind, NodeKind::Link { url } if !crate::link::carried(url)))
        .count()
}

/// Each shape, and each piece of text or image, that lowering did not
/// `consume`, with the page it is on.
fn dropped(doc: &LayoutDoc, consumed: &HashSet<ItemRef>) -> Vec<(Code, u32)> {
    let mut out = Vec::new();
    for (p, page) in doc.pages.iter().enumerate() {
        for (i, item) in page.items.iter().enumerate() {
            let r = ItemRef {
                page: p as u32,
                index: i as u32,
            };
            if consumed.contains(&r) {
                continue;
            }
            match item.kind {
                ItemKind::Text(_)
                | ItemKind::Image { .. }
                | ItemKind::Raster { .. }
                | ItemKind::Math(_) => out.push((Code::InkDropped, r.page)),
                ItemKind::Shape(_) => out.push((Code::ShapeDropped, r.page)),
                ItemKind::Mark(_) => {}
            }
        }
    }
    out
}

/// The paragraphs that run right to left in a list or a table, whose indents
/// and columns the Word file measures from the left.
fn right_to_left(doc: &LayoutDoc) -> usize {
    (0..doc.nodes.len())
        .filter(|&n| doc.nodes[n].lines.first().is_some_and(|l| l.rtl))
        .filter(|&n| {
            doc.ancestor(n, |k| {
                matches!(
                    k,
                    NodeKind::Cell { .. }
                        | NodeKind::List { .. }
                        | NodeKind::ListBody
                        | NodeKind::Hint(BracketHint::List { .. })
                )
            })
            .is_some()
        })
        .count()
}

/// The `label` hints outside any `list`, and the `layout` and `chrome` hints
/// that hold no grid or no place.
fn misused_hints(doc: &LayoutDoc) -> usize {
    let hint = |k: &NodeKind, of: fn(&BracketHint) -> bool| matches!(k, NodeKind::Hint(h) if of(h));
    let kind = |n: NodeId| &doc.nodes[n].kind;
    let tabbed: HashSet<NodeId> = (0..doc.nodes.len())
        .filter(|&n| matches!(kind(n), NodeKind::Table { .. }))
        .filter_map(|n| tabbed_hint(doc, n))
        .collect();
    (0..doc.nodes.len())
        .filter(|&n| match kind(n) {
            NodeKind::Hint(BracketHint::Label { .. }) => doc
                .ancestor(n, |k| hint(k, |h| matches!(h, BracketHint::List { .. })))
                .is_none(),
            NodeKind::Hint(BracketHint::Tabbed) => !tabbed.contains(&n),
            NodeKind::Hint(BracketHint::Chrome) => !doc
                .subtree(n)
                .iter()
                .any(|&m| matches!(kind(m), NodeKind::Place { .. })),
            _ => false,
        })
        .count()
}
