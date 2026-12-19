//! The engine-free passes between a reader and lowering.
//!
//! A reader fills a [`LayoutDoc`]'s `pages`, `fonts`, `images`, `info` and
//! `notices`, and each node's `parent`, `kind` and `children`. [`normalize`]
//! then moves a page break at an element's edge out of it, makes each run of
//! inline children of a non-inline node a paragraph, forms each paragraph's
//! `lines`, and measures each node's `frames`. Lowering reads a normalized
//! tree.

use super::{
    ArtifactKind, Child, Equation, Flow, Geometry, ItemKind, ItemRef, LayoutDoc, Line, LineEnd,
    Node, NodeId, NodeKind, PointHint, Rect, TextRun,
};

/// What only the layout engine knows of the text it set.
pub trait Engine {
    /// Whether the engine's line breaker could have ended `line` where
    /// `next` starts.
    fn could_wrap(&self, doc: &LayoutDoc, line: &Line, next: &Line) -> bool;
    /// Whether the language tagged `lang` reads right to left.
    fn reads_rtl(&self, lang: &str) -> bool;
}

pub fn normalize(doc: &mut LayoutDoc, engine: &impl Engine) {
    hoist_breaks(doc);
    form_paragraphs(doc);
    form_lines(doc, engine);
    measure_frames(doc);
}

/// A bracket around inline content only, which a paragraph reads through:
/// a hint anywhere, and a Block or Align only as the one bracket of
/// that kind inside an element that already forms a paragraph, since
/// elsewhere each block starts a paragraph of its own.
fn transparent(doc: &LayoutDoc, id: NodeId) -> bool {
    let reads_through = match doc.nodes[id].kind {
        NodeKind::Hint(_) => true,
        NodeKind::Block { .. } | NodeKind::Align { .. } => {
            in_paragraph(doc, id) && only_bracket(doc, id)
        }
        _ => false,
    };
    let paint = |r: ItemRef| {
        matches!(doc.nodes[id].kind, NodeKind::Block { .. })
            && matches!(&doc.item(r).kind, ItemKind::Shape(s) if s.backdrop.is_some() || s.edge)
    };
    reads_through
        && doc.nodes[id].children.iter().all(|c| match c {
            Child::Item(r) => inline_item(doc, *r) || paint(*r),
            Child::Node(n) => inline_node(doc, *n),
        })
}

/// Whether the nearest element above `id`, past brackets and inline
/// elements, is one Typst lays out as a paragraph.
fn in_paragraph(doc: &LayoutDoc, id: NodeId) -> bool {
    let mut at = doc.nodes[id].parent;
    while let Some(p) = at {
        let kind = &doc.nodes[p].kind;
        match kind.flow() {
            Flow::Paragraph => return true,
            Flow::Bracket | Flow::Inline => {}
            // The engine sets a contents entry as a paragraph.
            Flow::Container => return matches!(kind, NodeKind::TocEntry { .. }),
        }
        at = doc.nodes[p].parent;
    }
    false
}

/// Whether `id` is its parent's only Block or Align child.
fn only_bracket(doc: &LayoutDoc, id: NodeId) -> bool {
    let Some(parent) = doc.nodes[id].parent else {
        return false;
    };
    doc.nodes[parent]
        .children
        .iter()
        .filter(|c| {
            matches!(c, Child::Node(n) if matches!(
                doc.nodes[*n].kind,
                NodeKind::Block { .. } | NodeKind::Align { .. }
            ))
        })
        .count()
        == 1
}

/// Which of `children` read inline: the inline ones, and a shape between
/// two of them with only shapes between, which Typst draws amid the text,
/// as the underline of a wrapped line.
fn inline_children(doc: &LayoutDoc, children: &[Child]) -> Vec<bool> {
    let shape =
        |c: &Child| matches!(c, Child::Item(r) if matches!(doc.item(*r).kind, ItemKind::Shape(_)));
    let inline: Vec<bool> = children.iter().map(|c| inline_child(doc, c)).collect();
    let text = |j: Option<usize>| j.is_some_and(|j| inline[j]);
    (0..children.len())
        .map(|i| {
            inline[i]
                || shape(&children[i])
                    && text((0..i).rev().find(|&j| !shape(&children[j])))
                    && text((i + 1..children.len()).find(|&j| !shape(&children[j])))
        })
        .collect()
}

fn inline_item(doc: &LayoutDoc, r: ItemRef) -> bool {
    matches!(
        doc.item(r).kind,
        ItemKind::Text(_)
            | ItemKind::Raster { .. }
            | ItemKind::Math(_)
            | ItemKind::Mark(
                PointHint::Br | PointHint::FootnoteRef { .. } | PointHint::Task { .. }
            )
    )
}

fn inline_node(doc: &LayoutDoc, n: NodeId) -> bool {
    doc.nodes[n].kind.is_inline() || transparent(doc, n)
}

fn inline_child(doc: &LayoutDoc, c: &Child) -> bool {
    match c {
        Child::Item(r) => inline_item(doc, *r),
        Child::Node(n) => inline_node(doc, *n),
    }
}

/// A page break that opens or closes an element, as a show rule's
/// `pagebreak` does around a heading, is moved out to stand before or after
/// it, so the element keeps its own kind.
fn hoist_breaks(doc: &mut LayoutDoc) {
    let is_break = |doc: &LayoutDoc, c: &Child| matches!(c, Child::Item(r) if matches!(doc.item(*r).kind, ItemKind::Mark(PointHint::Break { .. })));
    for id in (0..doc.nodes.len()).rev() {
        let Some(parent) = doc.nodes[id].parent else {
            continue;
        };
        let children = &doc.nodes[id].children;
        let lead = children.iter().take_while(|c| is_break(doc, c)).count();
        if lead == children.len() {
            continue;
        }
        let trail = children
            .iter()
            .rev()
            .take_while(|c| is_break(doc, c))
            .count();
        if lead == 0 && trail == 0 {
            continue;
        }
        let mut kept = std::mem::take(&mut doc.nodes[id].children);
        let after: Vec<Child> = kept.split_off(kept.len() - trail);
        let before: Vec<Child> = kept.drain(..lead).collect();
        doc.nodes[id].children = kept;
        for c in before.iter().chain(&after) {
            if let Child::Item(r) = c {
                doc.pages[r.page as usize].items[r.index as usize].node = parent;
            }
        }
        let siblings = &mut doc.nodes[parent].children;
        let at = siblings
            .iter()
            .position(|c| matches!(c, Child::Node(n) if *n == id))
            .expect("a node is among its parent's children");
        siblings.splice(at + 1..at + 1, after);
        siblings.splice(at..at, before);
    }
}

/// Every run of inline children holding text or a footnote's mark, of a node
/// that does not form a paragraph by itself, or that holds a non-inline
/// child, becomes an `InlineRun` (an `Unstructured` run at the root and in an
/// artifact that is not chrome).
fn form_paragraphs(doc: &mut LayoutDoc) {
    let mut id = 0;
    while id < doc.nodes.len() {
        let kind = doc.nodes[id].kind.clone();
        let inline = inline_children(doc, &doc.nodes[id].children);
        let mixed = inline.contains(&false);
        let groups = !kind.is_inline()
            && !transparent(doc, id)
            && (!kind.forms_paragraph() || mixed)
            && !matches!(kind, NodeKind::ListLabel);
        if groups {
            let style = doc.inherited_style(id);
            let run_kind = match kind {
                NodeKind::Root
                | NodeKind::Artifact {
                    kind: ArtifactKind::Other,
                } => NodeKind::Unstructured,
                _ => NodeKind::InlineRun { style },
            };
            let children = std::mem::take(&mut doc.nodes[id].children);
            let mut out = Vec::new();
            let mut run: Vec<Child> = Vec::new();
            let flush = |doc: &mut LayoutDoc, run: &mut Vec<Child>, out: &mut Vec<Child>| {
                let reads = |r: ItemRef| {
                    matches!(
                        doc.item(r).kind,
                        ItemKind::Text(_) | ItemKind::Mark(PointHint::FootnoteRef { .. })
                    )
                };
                let has_text = run.iter().any(|c| match c {
                    Child::Item(r) => reads(*r),
                    Child::Node(n) => doc
                        .subtree(*n)
                        .iter()
                        .flat_map(|&m| doc.nodes[m].children.clone())
                        .any(|c| matches!(c, Child::Item(r) if reads(r))),
                });
                if run.is_empty() {
                    return;
                }
                if !has_text {
                    out.append(run);
                    return;
                }
                let n = doc.nodes.len();
                let mut node = Node::new(Some(id), run_kind.clone());
                node.numbered = doc.nodes[id].numbered;
                node.children = std::mem::take(run);
                for c in &node.children {
                    match c {
                        Child::Node(m) => doc.nodes[*m].parent = Some(n),
                        Child::Item(r) => {
                            doc.pages[r.page as usize].items[r.index as usize].node = n
                        }
                    }
                }
                doc.nodes.push(node);
                out.push(Child::Node(n));
            };
            for (c, inline) in children.into_iter().zip(inline) {
                if inline {
                    run.push(c);
                } else {
                    flush(doc, &mut run, &mut out);
                    out.push(c);
                }
            }
            flush(doc, &mut run, &mut out);
            doc.nodes[id].children = out;
        }
        id += 1;
    }
}

/// The text and marks a paragraph-forming node reads, in reading order,
/// through its inline children, and the shape a box among them draws and
/// nothing else, which may be a fill-in rule.
fn inline_items(doc: &LayoutDoc, id: NodeId, out: &mut Vec<ItemRef>) {
    for c in &doc.nodes[id].children {
        match c {
            Child::Item(r) => out.push(*r),
            Child::Node(n) if inline_node(doc, *n) => inline_items(doc, *n, out),
            Child::Node(n) => out.extend(drawn_alone(doc, *n)),
        }
    }
}

/// The one shape box `n` draws in a paragraph when it holds nothing else,
/// as `box(line(..))` does.
fn drawn_alone(doc: &LayoutDoc, n: NodeId) -> Option<ItemRef> {
    if !matches!(
        doc.nodes[n].kind,
        NodeKind::Block { .. } | NodeKind::NoBreak
    ) || !in_paragraph(doc, n)
    {
        return None;
    }
    match doc.nodes[n].children.as_slice() {
        [Child::Item(r)] if matches!(doc.item(*r).kind, ItemKind::Shape(_)) => Some(*r),
        _ => None,
    }
}

fn form_lines(doc: &mut LayoutDoc, engine: &impl Engine) {
    for id in 0..doc.nodes.len() {
        if !doc.nodes[id].kind.forms_paragraph()
            || inline_children(doc, &doc.nodes[id].children).contains(&false)
        {
            continue;
        }
        let mut items = Vec::new();
        inline_items(doc, id, &mut items);
        let mut lines: Vec<Line> = Vec::new();
        // Each line's main size, and whether an item that is not raised or
        // lowered set its baseline.
        let mut mains: Vec<(f64, bool)> = Vec::new();
        let mut lead: Vec<ItemRef> = Vec::new();
        for r in items {
            match &doc.item(r).kind {
                ItemKind::Text(t) => {
                    let raised = doc.raised(doc.item(r).node, id);
                    let y = t.origin[1];
                    // A raised or lowered item joins the line it follows,
                    // within an em of its baseline.
                    let same = lines
                        .last()
                        .zip(mains.last())
                        .is_some_and(|(l, &(size, main))| {
                            let size = size.max(t.size);
                            let reach = if raised || !main { size } else { 0.45 * size };
                            l.page == r.page
                                && (l.baseline - y).abs() <= reach
                                && (!raised || t.origin[0] >= l.x1 - 1.0)
                        });
                    if !same {
                        if let Some(l) = lines.last_mut() {
                            if l.end == LineEnd::Last {
                                l.end = LineEnd::Soft;
                            }
                        }
                        lines.push(Line {
                            page: r.page,
                            baseline: y,
                            x0: t.origin[0],
                            x1: t.origin[0] + t.width,
                            items: Vec::new(),
                            end: LineEnd::Last,
                            rtl: false,
                        });
                        mains.push((t.size, !raised));
                    }
                    let l = lines.last_mut().expect("a line is open");
                    let m = mains.last_mut().expect("a line is open");
                    if !raised && (!m.1 || t.size > m.0) {
                        l.baseline = y;
                        *m = (t.size, true);
                    }
                    l.x0 = l.x0.min(t.origin[0]);
                    l.x1 = l.x1.max(t.origin[0] + t.width);
                    l.items.push(r);
                }
                ItemKind::Raster { rect, .. } | ItemKind::Math(Equation { rect, .. }) => {
                    let on = lines.last_mut().filter(|l| {
                        l.page == r.page
                            && rect.y0 <= l.baseline + 1.0
                            && rect.y1 >= l.baseline - 1.0
                    });
                    match on {
                        Some(l) => {
                            l.x0 = l.x0.min(rect.x0);
                            l.x1 = l.x1.max(rect.x1);
                            l.items.push(r);
                        }
                        None => {
                            lines.push(Line {
                                page: r.page,
                                baseline: rect.y1,
                                x0: rect.x0,
                                x1: rect.x1,
                                items: vec![r],
                                end: LineEnd::Last,
                                rtl: false,
                            });
                            mains.push((0.0, true));
                        }
                    }
                }
                ItemKind::Shape(s) if fill_in(doc, r, id) => {
                    let on = lines.last().zip(mains.last()).map(|(l, &(size, _))| {
                        l.page == r.page
                            && s.rect.y0 <= l.baseline + 0.5 * size + 1.0
                            && s.rect.y1 >= l.baseline - size - 1.0
                    });
                    match (on, lines.last_mut()) {
                        (Some(true), Some(l)) => {
                            l.x1 = l.x1.max(s.rect.x1);
                            l.items.push(r);
                        }
                        (Some(false), Some(l)) => {
                            if l.end == LineEnd::Last {
                                l.end = LineEnd::Soft;
                            }
                            lines.push(Line {
                                page: r.page,
                                baseline: s.rect.y1,
                                x0: s.rect.x0,
                                x1: s.rect.x1,
                                items: vec![r],
                                end: LineEnd::Last,
                                rtl: false,
                            });
                            mains.push((0.0, true));
                        }
                        _ => {}
                    }
                }
                ItemKind::Mark(m) => match lines.last_mut() {
                    Some(l) => {
                        if matches!(m, PointHint::Br) {
                            l.end = LineEnd::Forced;
                        }
                        l.items.push(r);
                    }
                    None => lead.push(r),
                },
                _ => {}
            }
        }
        if lines.is_empty() {
            let origin = lead.iter().find_map(|r| match doc.item(*r).kind {
                ItemKind::Mark(PointHint::FootnoteRef { origin, .. }) => Some((r.page, origin)),
                _ => None,
            });
            if let Some((page, [x, y])) = origin {
                lines.push(Line {
                    page,
                    baseline: y,
                    x0: x,
                    x1: x,
                    items: Vec::new(),
                    end: LineEnd::Last,
                    rtl: false,
                });
            }
        }
        let rtl = base_rtl(doc, id, engine);
        if let Some(l) = lines.first_mut() {
            l.items.splice(0..0, lead);
        }
        for l in &mut lines {
            l.rtl = rtl;
            logical_order(doc, l);
            if l.end == LineEnd::Soft {
                let last = l.items.iter().rev().find_map(|r| match &doc.item(*r).kind {
                    ItemKind::Text(t) => Some(t.text.as_str()),
                    _ => None,
                });
                if last.is_some_and(|t| t.ends_with('\u{ad}')) {
                    l.end = LineEnd::Hyphenated;
                }
            }
        }
        for i in 1..lines.len() {
            if lines[i - 1].end == LineEnd::Soft
                && !engine.could_wrap(doc, &lines[i - 1], &lines[i])
            {
                lines[i - 1].end = LineEnd::Forced;
            }
        }
        doc.nodes[id].lines = lines;
    }
}

/// Whether shape `r` in paragraph `id` is a fill-in rule: a level stroked
/// line that a box in a line of text draws and nothing else, as
/// `box(line(..))` after "Signed:" is, and no underline's, strike's or
/// highlight's.
fn fill_in(doc: &LayoutDoc, r: ItemRef, id: NodeId) -> bool {
    let ItemKind::Shape(s) = &doc.item(r).kind else {
        return false;
    };
    if !matches!(
        &s.geometry,
        Geometry::Line {
            horizontal: true,
            ..
        }
    ) || s.stroke.is_none()
        || s.backdrop.is_some()
        || s.rect.width() < 1.0
        || drawn_alone(doc, doc.item(r).node) != Some(r)
    {
        return false;
    }
    let mut at = doc.item(r).node;
    loop {
        if doc.nodes[at].kind.decorates() {
            return false;
        }
        match doc.nodes[at].parent {
            Some(p) if at != id => at = p,
            _ => return true,
        }
    }
}

/// The base direction of node `id`'s lines: what the par probe resolved, or
/// for text no paragraph holds, the language of its first text.
fn base_rtl(doc: &LayoutDoc, id: NodeId, engine: &impl Engine) -> bool {
    if let NodeKind::Par { style: Some(s), .. } = &doc.nodes[id].kind {
        return s.rtl;
    }
    let mut items = Vec::new();
    inline_items(doc, id, &mut items);
    items.iter().find_map(|r| match &doc.item(*r).kind {
        ItemKind::Text(t) => Some(t.lang.as_deref().is_some_and(|l| engine.reads_rtl(l))),
        _ => None,
    }) == Some(true)
}

/// A text's direction as the bidi algorithm classes it, at the grain of a
/// whole text.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    R,
    L,
    Number,
    Neutral,
}

fn class(t: &TextRun) -> Class {
    if t.rtl {
        Class::R
    } else if t.text.chars().any(char::is_alphabetic) {
        Class::L
    } else if t.text.chars().any(char::is_numeric) {
        Class::Number
    } else {
        Class::Neutral
    }
}

/// Puts `line`'s items in logical order and marks each text that reads right
/// to left. A line with no right-to-left text is ordered by x, a mark after
/// the ink it follows in reading order. Otherwise the engine's order is
/// logical, except the pieces one right-to-left run's font fallback splits it
/// into, which it sets left to right and which abut; those are turned back.
/// A neutral at the end of such a run belongs to it when the text past it
/// reads right to left, or the line does, and a number reads as the strong
/// text before it, as the bidi algorithm resolves them.
fn logical_order(doc: &mut LayoutDoc, line: &mut Line) {
    let mut pieces: Vec<Option<(f64, f64, Class)>> = line
        .items
        .iter()
        .map(|r| match &doc.item(*r).kind {
            ItemKind::Text(t) => Some((t.origin[0], t.origin[0] + t.width, class(t))),
            _ => None,
        })
        .collect();
    if !pieces.iter().flatten().any(|p| p.2 == Class::R) {
        let mut at = f64::MIN;
        let mut keyed: Vec<(f64, ItemRef)> = line
            .items
            .iter()
            .map(|r| {
                match &doc.item(*r).kind {
                    ItemKind::Text(t) => at = t.origin[0],
                    ItemKind::Raster { rect, .. } | ItemKind::Math(Equation { rect, .. }) => {
                        at = rect.x0
                    }
                    ItemKind::Shape(s) => at = s.rect.x0,
                    _ => {}
                }
                (at, *r)
            })
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        line.items = keyed.into_iter().map(|(_, r)| r).collect();
        return;
    }
    let base = if line.rtl { Class::R } else { Class::L };
    let strong = |c: &Option<(f64, f64, Class)>| match c {
        Some((_, _, c @ (Class::R | Class::L))) => Some(*c),
        _ => None,
    };
    let before = |pieces: &[Option<(f64, f64, Class)>], k: usize| {
        pieces[..k].iter().rev().find_map(strong).unwrap_or(base)
    };
    let after = |pieces: &[Option<(f64, f64, Class)>], k: usize| {
        pieces[k..].iter().find_map(strong).unwrap_or(base)
    };
    let mut i = 0;
    while i < pieces.len() {
        let Some((_, mut end, Class::R | Class::Neutral)) = pieces[i] else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while let Some(Some((x0, x1, Class::R | Class::Neutral))) = pieces.get(j) {
            if (x0 - end).abs() > 0.01 {
                break;
            }
            end = *x1;
            j += 1;
        }
        let neutral = |p: &Option<(f64, f64, Class)>| matches!(p, Some((_, _, Class::Neutral)));
        let (mut a, mut b) = (i, j);
        if !line.rtl && after(&pieces, j) != Class::R {
            while a < b && neutral(&pieces[a]) {
                a += 1;
            }
        }
        if !line.rtl && before(&pieces, i) != Class::R {
            while b > a && neutral(&pieces[b - 1]) {
                b -= 1;
            }
        }
        if pieces[a..b]
            .iter()
            .any(|p| matches!(p, Some((_, _, Class::R))))
        {
            line.items[a..b].reverse();
            pieces[a..b].reverse();
        }
        i = j;
    }
    for (k, r) in line.items.iter().enumerate() {
        let rtl = match pieces[k] {
            Some((_, _, Class::R)) => true,
            Some((_, _, Class::L)) => false,
            Some((_, _, Class::Number)) => before(&pieces, k) == Class::R,
            Some((_, _, Class::Neutral)) => match (before(&pieces, k), after(&pieces, k + 1)) {
                (x, y) if x == y => x == Class::R,
                _ => line.rtl,
            },
            None => continue,
        };
        if let ItemKind::Text(t) = &mut doc.pages[r.page as usize].items[r.index as usize].kind {
            t.rtl = rtl;
        }
    }
}

fn item_rect(doc: &LayoutDoc, r: ItemRef) -> Option<Rect> {
    match &doc.item(r).kind {
        ItemKind::Text(t) => Some(t.rect()),
        ItemKind::Image { rect, .. }
        | ItemKind::Raster { rect, .. }
        | ItemKind::Math(Equation { rect, .. }) => Some(*rect),
        ItemKind::Shape(s) => Some(s.rect),
        ItemKind::Mark(_) => None,
    }
}

fn measure_frames(doc: &mut LayoutDoc) {
    let mut order = doc.subtree(0);
    order.reverse();
    for id in order {
        let mut frames: Vec<(u32, Rect)> = Vec::new();
        let mut add = |page: u32, rect: Rect| match frames.iter_mut().find(|(p, _)| *p == page) {
            Some((_, f)) => *f = f.union(&rect),
            None => frames.push((page, rect)),
        };
        for c in &doc.nodes[id].children {
            match c {
                Child::Item(r) => {
                    if let Some(rect) = item_rect(doc, *r) {
                        add(r.page, rect);
                    }
                }
                Child::Node(n) => {
                    for &(p, f) in &doc.nodes[*n].frames {
                        add(p, f);
                    }
                }
            }
        }
        frames.sort_by_key(|f| f.0);
        doc.nodes[id].frames = frames;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Item, Page, PageSetup, Rgb, Sides};

    /// A line of `(text, x0, x1, shaped right to left)` pieces in the
    /// engine's order, put in logical order: each text, and whether it reads
    /// right to left.
    fn ordered(rtl: bool, pieces: &[(&str, f64, f64, bool)]) -> Vec<(String, bool)> {
        let mut doc = LayoutDoc::default();
        doc.pages.push(Page {
            size: [612.0, 792.0],
            setup: PageSetup {
                margins: Sides {
                    top: 72.0,
                    right: 72.0,
                    bottom: 72.0,
                    left: 72.0,
                },
                columns: 1,
                gutter: 0.0,
                flipped: false,
                header_ascent: 0.0,
                footer_descent: 0.0,
                lines_restart: false,
            },
            number: 1,
            number_text: None,
            fill: Rgb(255, 255, 255),
            items: Vec::new(),
        });
        let mut line = Line {
            page: 0,
            baseline: 100.0,
            x0: 0.0,
            x1: 0.0,
            items: Vec::new(),
            end: LineEnd::Last,
            rtl,
        };
        for (i, &(text, x0, x1, rtl)) in pieces.iter().enumerate() {
            doc.pages[0].items.push(Item {
                node: 0,
                kind: ItemKind::Text(TextRun {
                    origin: [x0, 100.0],
                    text: text.into(),
                    font: 0,
                    size: 11.0,
                    fill: Rgb(0, 0, 0),
                    width: x1 - x0,
                    natural: x1 - x0,
                    tracking: None,
                    justified: false,
                    lang: None,
                    rtl,
                    ink_top: None,
                    counted: Default::default(),
                }),
            });
            line.items.push(ItemRef {
                page: 0,
                index: i as u32,
            });
        }
        logical_order(&mut doc, &mut line);
        line.items
            .iter()
            .map(|r| match &doc.item(*r).kind {
                ItemKind::Text(t) => (t.text.clone(), t.rtl),
                _ => unreachable!(),
            })
            .collect()
    }

    fn texts(line: &[(String, bool)]) -> Vec<&str> {
        line.iter().map(|(t, _)| t.as_str()).collect()
    }

    #[test]
    fn a_right_to_left_runs_font_pieces_are_turned_back_with_the_neutrals_inside_it() {
        let line = ordered(
            false,
            &[
                ("Arabic: ", 70.0, 106.0, false),
                ("بالعالم", 106.0, 135.0, true),
                (" ", 135.0, 138.0, false),
                ("مرحبا", 138.0, 163.0, true),
            ],
        );
        assert_eq!(texts(&line), ["Arabic: ", "مرحبا", " ", "بالعالم"]);
        assert!(
            line[2].1,
            "a space between two Arabic words reads right to left"
        );

        let line = ordered(
            false,
            &[("כנס", 266.0, 282.0, true), (".", 282.0, 285.0, false)],
        );
        assert_eq!(texts(&line), ["כנס", "."]);
        assert!(
            !line[1].1,
            "a full stop ending a left-to-right line reads left to right"
        );

        let line = ordered(
            true,
            &[
                ("Word", 334.0, 361.0, false),
                (".", 261.0, 264.0, false),
                ("اليوم", 264.0, 286.0, true),
                (" ", 286.0, 289.0, false),
            ],
        );
        assert_eq!(texts(&line), ["Word", " ", "اليوم", "."]);
    }
}
