//! The ink of each equation Typst sets across frames: one that wraps, one
//! whose start tag ends the line before it, and one whose end tag Typst
//! moves to the next page. Ink under a barrier the equation opened outside
//! is out of the flow, and not the equation's.

use std::collections::HashMap;

use typst::introspection::{Location, Tag};
use typst::layout::{Frame, FrameItem, Point, Transform};
use typst::math::EquationElem;
use typst_layout::{PagedDocument, PagedIntrospector};

use super::geom::ink_box;
use crate::from_typst::tags::{artifact_edge, relocated};

/// One item of an equation's ink, at `pos` in a frame `ts` places on
/// `page`.
pub(super) struct Piece {
    pub page: u32,
    pub ts: Transform,
    pub pos: Point,
    pub item: FrameItem,
}

/// The ink of each equation whose end tag is not in the frame its start
/// tag is in, in paint order, by the equation's location.
pub(super) fn spread_equations(document: &PagedDocument) -> HashMap<Location, Vec<Piece>> {
    let mut scan = Scan {
        flow: document.introspector(),
        page: 0,
        barriers: Vec::new(),
        open: Vec::new(),
        out: HashMap::new(),
    };
    for (i, page) in document.pages().iter().enumerate() {
        scan.page = i as u32;
        scan.frame(&page.frame, Transform::identity());
    }
    scan.out
}

/// How many of an inline equation's `pieces` Typst paints on the line it
/// starts on. Typst paints lines top to bottom, each from its start, so the
/// next line's ink begins at the first piece that lies left of all the ink
/// before it, and lower.
pub(super) fn first_line(pieces: &[Piece]) -> usize {
    let mut before = None;
    for (k, p) in pieces.iter().enumerate() {
        let Some(r) = ink_box(&p.item, p.pos, p.ts) else {
            continue;
        };
        let Some(b) = before else {
            before = Some(r);
            continue;
        };
        if p.page != pieces[0].page || (r.x1 <= b.x0 && r.y0 > b.y0) {
            return k;
        }
        before = Some(b.union(&r));
    }
    pieces.len()
}

struct Open {
    loc: Location,
    /// How many barriers were open where it started.
    barriers: usize,
    pieces: Vec<Piece>,
}

struct Scan<'a> {
    flow: &'a PagedIntrospector,
    page: u32,
    barriers: Vec<Location>,
    open: Vec<Open>,
    out: HashMap<Location, Vec<Piece>>,
}

impl Scan<'_> {
    fn frame(&mut self, frame: &Frame, ts: Transform) {
        let items = frame.items().as_slice();
        for (i, (pos, item)) in items.iter().enumerate() {
            match item {
                FrameItem::Group(group) => {
                    let inner = ts
                        .pre_concat(Transform::translate(pos.x, pos.y))
                        .pre_concat(group.transform);
                    let barrier = group
                        .parent
                        .map(|p| p.location)
                        .filter(|&l| relocated(self.flow, l));
                    self.barrier(barrier, false);
                    self.frame(&group.frame, inner);
                    self.barrier(barrier, true);
                }
                FrameItem::Tag(tag) => {
                    match tag {
                        Tag::Start(elem, _) if elem.is::<EquationElem>() => {
                            let Some(loc) = elem.location() else { continue };
                            let here = items[i + 1..].iter().any(
                                |(_, it)| matches!(it, FrameItem::Tag(Tag::End(l, ..)) if *l == loc),
                            );
                            if !here {
                                self.open.push(Open {
                                    loc,
                                    barriers: self.barriers.len(),
                                    pieces: Vec::new(),
                                });
                            }
                        }
                        Tag::End(loc, ..) => {
                            if let Some(k) = self.open.iter().rposition(|o| o.loc == *loc) {
                                let open = self.open.remove(k);
                                self.out.insert(open.loc, open.pieces);
                            }
                        }
                        _ => {}
                    }
                    if let Some((loc, end)) = artifact_edge(tag) {
                        self.barrier(Some(loc), end);
                    }
                }
                FrameItem::Text(_) | FrameItem::Shape(..) | FrameItem::Image(..) => {
                    let (page, barriers) = (self.page, self.barriers.len());
                    if let Some(open) = self.open.last_mut().filter(|o| o.barriers == barriers) {
                        open.pieces.push(Piece {
                            page,
                            ts,
                            pos: *pos,
                            item: item.clone(),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// Opens or, at its `end`, closes the barrier `loc`, where there is one.
    /// An end tag names no element but its location, so one that closes no
    /// barrier is dropped.
    fn barrier(&mut self, loc: Option<Location>, end: bool) {
        let Some(loc) = loc else { return };
        if !end {
            self.barriers.push(loc);
        } else if let Some(k) = self.barriers.iter().rposition(|&l| l == loc) {
            self.barriers.truncate(k);
        }
    }
}
