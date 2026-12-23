use crate::layout::{
    BracketHint, Child, Flow, HAlign, ItemKind, ItemRef, LayoutDoc, LineEnd, LineStyle, NodeId,
    NodeKind, ParStyle, PointHint, Rgb,
};
use crate::model::{
    Align, Border, BreakKind, Field, FirstLine, FontDecl, FontFamily, Frame, Hyperlink, Indent,
    Inline, Line, LinkTarget, NumFormat, NumRef, OfficeMath, Paragraph, Placement, Run, RunContent,
    RunProps, TabKind, TabLeader, TabStop, Underline, VertAlign,
};
use crate::notice::Code;

use super::lists::{first_line, num_format};
use super::sections::{format_switch, is_roman, word_number};
use super::space::{self, Entry, Prev, line_props};
use super::{Ctx, Lower, border, edge, hex, shade, tw, width};
use std::collections::BTreeMap;

/// The one line of a paragraph that overflows a box of fixed height: the
/// room the box leaves it, how far its runs drop, and where the box ends.
#[derive(Clone, Copy)]
pub(super) struct Overflow {
    room: f64,
    lower: f64,
    pub(super) bottom: f64,
}

fn lower_runs(content: &mut [Inline], by: i32) {
    let lower = |props: &mut RunProps| {
        let at = props.position.unwrap_or(0) - by;
        props.position = (at != 0).then_some(at);
    };
    for inline in content {
        match inline {
            Inline::Run(r) => lower(&mut r.props),
            Inline::Hyperlink(h) => h.runs.iter_mut().for_each(|r| lower(&mut r.props)),
            Inline::Field(f) => {
                lower(&mut f.props);
                f.result.iter_mut().for_each(|r| lower(&mut r.props));
            }
            Inline::Control(c) => lower_runs(&mut c.content, by),
            Inline::BookmarkStart { .. } | Inline::BookmarkEnd { .. } | Inline::Math(_) => {}
        }
    }
}

/// Families whose metric-compatible Word face a Word machine has.
pub(super) const WORD_CLONES: &[(&str, &str)] = &[
    ("TeX Gyre Termes", "Times New Roman"),
    ("Liberation Serif", "Times New Roman"),
    ("Liberation Sans", "Arial"),
    ("TeX Gyre Heros", "Arial"),
    ("Liberation Mono", "Courier New"),
    ("TeX Gyre Cursor", "Courier New"),
    ("Carlito", "Calibri"),
    ("Caladea", "Cambria"),
];

/// The widths, in ems of the larger text beside it, from which a gap inside
/// a line that no glyph sets reads as a word space, and as a tab. Kerning and
/// the boundary between two runs leave no gap, and justification widens only
/// the space glyphs, so a gap this wide is spacing the engine set between
/// words: a word space below the tab width, which Word cannot tell from one,
/// and a tab to where the next run starts from it.
const GAP_EMS: (f64, f64) = (0.2, 0.4);
/// The gap, in points, at a painted box's edge that is kept as space: its
/// inset.
const PILL_GAP: f64 = 0.5;
/// The most, in ems, a space is widened past its own width to a gap on a
/// line Word may wrap differently; a wider gap is a tab.
const STRETCH_EMS: f64 = 1.0;

/// The width of a space, in ems, where the face is not carried to measure
/// it.
const SPACE_EMS: f64 = 0.25;

/// How near its container's edge, in points, a line Word does not wrap ends
/// for the run after its last tab to be set flush against that edge: a right
/// tab stop there holds it flush whatever widths Word's glyphs take.
const FLUSH: f64 = 1.0;

/// Where the ids of reference targets' bookmarks start, past those of
/// repeated footnote marks, which take their footnote's index.
const BOOKMARK_IDS: u32 = 1 << 20;

/// A child a paragraph's lines read into: an inline element, or a bracket
/// the reader found the paragraph reads through.
pub(super) fn read_into(k: &NodeKind) -> bool {
    matches!(k.flow(), Flow::Inline | Flow::Bracket)
}

/// The style a paragraph-forming node's probes resolved: its own, else its
/// nearest block's.
pub(super) fn style_of(doc: &LayoutDoc, n: NodeId) -> Option<ParStyle> {
    match &doc.nodes[n].kind {
        NodeKind::Par { style: Some(s), .. } | NodeKind::InlineRun { style: Some(s) } => Some(*s),
        _ => doc.inherited_style(n),
    }
}

/// The Word face for a Typst family: a metric-compatible clone a Word
/// machine has, else the face the document's `font` hint names, else the family
/// itself.
pub(super) fn word_font(family: &str, alt_names: &BTreeMap<String, String>) -> String {
    WORD_CLONES
        .iter()
        .find(|(f, _)| f.eq_ignore_ascii_case(family))
        .map(|(_, w)| w.to_string())
        .or_else(|| alt_names.get(&family.to_lowercase()).cloned())
        .unwrap_or_else(|| family.to_string())
}

/// Identical neighbouring runs as one, and neighbours under one link as one
/// hyperlink, with a tab between two runs of one link inside it.
pub(super) fn merge(mut items: Vec<(Option<LinkTarget>, Inline)>) -> Vec<Inline> {
    for i in 1..items.len().saturating_sub(1) {
        let tab = matches!(&items[i], (None, Inline::Run(r))
            if !r.content.is_empty() && r.content.iter().all(|c| matches!(c, RunContent::Tab)));
        if tab && items[i - 1].0.is_some() && items[i - 1].0 == items[i + 1].0 {
            items[i].0 = items[i - 1].0.clone();
        }
    }
    let mut merged: Vec<(Option<LinkTarget>, Inline)> = Vec::new();
    for (link, inline) in items {
        if let (Some((l, Inline::Run(prev))), Inline::Run(run)) = (merged.last_mut(), &inline) {
            let text_only = |r: &Run| r.content.iter().all(|c| matches!(c, RunContent::Text(_)));
            if *l == link && prev.props == run.props && text_only(prev) && text_only(run) {
                let add: String = run
                    .content
                    .iter()
                    .map(|c| match c {
                        RunContent::Text(t) => t.as_str(),
                        _ => "",
                    })
                    .collect();
                if let Some(RunContent::Text(t)) = prev.content.last_mut() {
                    t.push_str(&add);
                    continue;
                }
            }
        }
        merged.push((link, inline));
    }
    let mut out: Vec<Inline> = Vec::new();
    let mut open: Option<(LinkTarget, Vec<Run>)> = None;
    for (link, inline) in merged {
        match (link, inline) {
            (Some(url), Inline::Run(run)) => match &mut open {
                Some((u, runs)) if *u == url => runs.push(run),
                _ => {
                    if let Some((u, runs)) = open.take() {
                        out.push(Inline::Hyperlink(Hyperlink { target: u, runs }));
                    }
                    open = Some((url, vec![run]));
                }
            },
            (_, inline) => {
                if let Some((u, runs)) = open.take() {
                    out.push(Inline::Hyperlink(Hyperlink { target: u, runs }));
                }
                out.push(inline);
            }
        }
    }
    if let Some((u, runs)) = open {
        out.push(Inline::Hyperlink(Hyperlink { target: u, runs }));
    }
    out
}

impl<'a> Lower<'a> {
    /// Where a link node of kind `k` leads in Word, if Word carries it.
    pub(super) fn link_target(&self, k: &NodeKind) -> Option<LinkTarget> {
        match k {
            NodeKind::Link { url } if crate::link::carried(url) => {
                Some(LinkTarget::Url(url.clone()))
            }
            NodeKind::Ref { bookmark } if self.marked.contains(bookmark) => {
                Some(LinkTarget::Bookmark(bookmark.clone()))
            }
            _ => None,
        }
    }

    /// A paragraph per run of `n`'s lines set at their pitch. A line
    /// [`apart`](space::apart) from the one before starts a paragraph of its own
    /// below the space, since one exact pitch for the gap set the first line
    /// low and each line Word wrapped as tall as the gap. A heading stays one
    /// paragraph, its title.
    pub(super) fn paragraph(&mut self, n: NodeId, ctx: &Ctx) -> Vec<Entry> {
        let lines = self.doc.nodes[n].lines.clone();
        if lines.len() < 2 || self.heading_of(n).is_some() {
            return self.paragraph_of(n, lines, ctx);
        }
        let style = self.par_style(n);
        let pitch = self.strides.natural(n, &lines, style);
        let mut runs: Vec<Vec<crate::layout::Line>> = vec![Vec::new()];
        for (i, line) in lines.iter().enumerate() {
            if i > 0 && space::apart(&lines[i - 1], line, pitch) {
                runs.push(Vec::new());
            }
            runs.last_mut().expect("a run").push(line.clone());
        }
        let later = Ctx {
            list: None,
            ..ctx.clone()
        };
        runs.into_iter()
            .enumerate()
            .flat_map(|(i, run)| self.paragraph_of(n, run, if i == 0 { ctx } else { &later }))
            .collect()
    }

    /// The paragraph style a paragraph-forming node is set in: its own
    /// probe's, else its block's.
    pub(super) fn par_style(&self, n: NodeId) -> Option<ParStyle> {
        match self.kind(n) {
            NodeKind::Par { style, .. } | NodeKind::InlineRun { style } => *style,
            _ => self.doc.inherited_style(n),
        }
    }

    /// The level of the heading paragraph `n` is set as, and whether it is
    /// outlined: those of the heading whose title `n` is.
    fn heading_of(&self, n: NodeId) -> Option<(u8, bool)> {
        let h = self
            .doc
            .ancestor(n, |k| matches!(k, NodeKind::Heading { .. }))?;
        let NodeKind::Heading {
            level, outlined, ..
        } = *self.kind(h)
        else {
            return None;
        };
        (self.title_of(h) == Some(n)).then_some((level, outlined))
    }

    /// The paragraph heading `h` sets its title in: itself, the one under
    /// its tag that prints text, or where a show rule sets several, as a
    /// chapter label above a title, the one whose text holds the heading's
    /// body. A show rule that sets a heading inside a block leaves the
    /// heading tag around the block's paragraph.
    fn title_of(&self, h: NodeId) -> Option<NodeId> {
        let NodeKind::Heading { title, .. } = self.kind(h) else {
            return None;
        };
        if self.kind(h).forms_paragraph() && !self.doc.nodes[h].lines.is_empty() {
            return Some(h);
        }
        let printing: Vec<NodeId> = self
            .doc
            .subtree(h)
            .into_iter()
            .filter(|&m| self.kind(m).forms_paragraph() && !self.line_text(m).trim().is_empty())
            .collect();
        if printing.first() == Some(&h) || printing.len() == 1 {
            return printing.first().copied();
        }
        let words = |s: &str| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        let title = words(title);
        if title.is_empty() {
            return None;
        }
        let mut holding = printing
            .into_iter()
            .filter(|&m| words(&self.line_text(m)).contains(&title));
        match (holding.next(), holding.next()) {
            (Some(m), None) => Some(m),
            _ => None,
        }
    }

    /// Whether `n` prints before the title of the heading that holds it,
    /// with which it then keeps.
    fn leads_title(&self, n: NodeId) -> bool {
        let Some(h) = self
            .doc
            .ancestor(n, |k| matches!(k, NodeKind::Heading { .. }))
        else {
            return false;
        };
        let Some(title) = self.title_of(h).filter(|&t| t != n) else {
            return false;
        };
        let order = self.doc.subtree(h);
        order.iter().position(|&m| m == n) < order.iter().position(|&m| m == title)
    }

    /// The text of the lines paragraph `n` holds.
    pub(super) fn line_text(&self, n: NodeId) -> String {
        self.doc.nodes[n]
            .lines
            .iter()
            .flat_map(|l| &l.items)
            .filter_map(|r| match &self.doc.item(*r).kind {
                ItemKind::Text(t) => Some(t.text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The paragraph `n` runs on into, and whether `n` runs on from the one
    /// before: one Typst paragraph whose tags hold a heading, as a run-in
    /// heading's show rule sets it, is the heading's paragraph and the
    /// text's either side of it, each but the last with its mark hidden,
    /// which is how Word sets a run-in heading.
    fn run_in(&self, n: NodeId) -> (Option<NodeId>, bool) {
        let Some(p) = self.doc.nodes[n].parent else {
            return (None, false);
        };
        if !matches!(self.kind(p), NodeKind::Par { .. }) {
            return (None, false);
        }
        let parts: Vec<NodeId> = self.doc.nodes[p]
            .children
            .iter()
            .filter_map(|c| match c {
                Child::Node(m) if !self.doc.nodes[*m].lines.is_empty() => Some(*m),
                _ => None,
            })
            .filter(|&m| self.kind(m).forms_paragraph())
            .collect();
        let Some(i) = parts.iter().position(|&m| m == n) else {
            return (None, false);
        };
        let heading = |m: NodeId| matches!(self.kind(m), NodeKind::Heading { .. });
        let pair = |a: NodeId, b: NodeId| heading(a) || heading(b);
        (
            parts.get(i + 1).copied().filter(|&m| pair(n, m)),
            i.checked_sub(1).is_some_and(|j| pair(parts[j], n)),
        )
    }

    /// Whether a wrapped line among `lines` holds justified text.
    fn justified(&self, lines: &[crate::layout::Line]) -> bool {
        lines
            .iter()
            .filter(|l| matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated))
            .flat_map(|l| &l.items)
            .any(|r| matches!(&self.doc.item(*r).kind, ItemKind::Text(t) if t.justified))
    }

    /// The edges of the content of the nearest block or pad around paragraph
    /// `n` that sets its own, where `n`'s lines are measured in the page's
    /// text area, a column or a cell, as those edges are: not in a text box
    /// or a note.
    fn content_edges(&self, n: NodeId) -> Option<(f64, f64)> {
        self.edges_around(n, self.lined)
    }

    /// [`Self::content_edges`], in a header or footer too when it is
    /// `lined`: set as paragraphs, which Word measures in the text area.
    pub(super) fn edges_around(&self, n: NodeId, lined: bool) -> Option<(f64, f64)> {
        let mut found = None;
        let mut at = self.doc.nodes[n].parent;
        while let Some(m) = at {
            match self.kind(m) {
                NodeKind::Block { edges: Some(e), .. } | NodeKind::Pad { edges: Some(e) }
                    if found.is_none() =>
                {
                    found = Some(*e)
                }
                NodeKind::Root
                | NodeKind::Cell { .. }
                | NodeKind::Table { .. }
                | NodeKind::Columns { .. } => return found,
                NodeKind::Place { .. } | NodeKind::Artifact { .. } if lined => return found,
                NodeKind::Place { .. }
                | NodeKind::Artifact { .. }
                | NodeKind::Footnote
                | NodeKind::Toc { .. }
                | NodeKind::TocEntry { .. } => return None,
                _ => {}
            }
            at = self.doc.nodes[m].parent;
        }
        found
    }

    /// [`Self::content_edges`], widened to hold each of `lines` Typst lets
    /// run past them unwrapped, as a word too long for its box runs, and a
    /// point more on that side for Word's wider glyphs. Word breaks such a
    /// word between its letters, each on a line of its own. A wrapped line
    /// past an edge is punctuation Typst hangs, and widens nothing. Where
    /// no line wraps, each line has what its unkerned text adds beyond its
    /// width and [`space::SPARE`] room, taken on the side it is not set against. In a cell,
    /// whose left edge Word clips, what would start left of it moves right.
    /// A paragraph with no edges of its own in a cell takes the cell's, and
    /// has edges only where a line inside them needs more room. A column
    /// sized to its content takes that room in [`Self::slack`] instead.
    fn inked_edges(
        &self,
        n: NodeId,
        lines: &[crate::layout::Line],
        ctx: &Ctx,
    ) -> Option<(f64, f64)> {
        let own = self.content_edges(n);
        let sized = self.content_sized(n);
        let cell = (ctx.width > 0.0 && !sized)
            .then(|| lines.first())
            .flatten()
            .map(|l| (ctx.left, self.right_edge(ctx, l.page)));
        let (mut x0, mut x1) = own.or(cell)?;
        let wraps = lines
            .iter()
            .any(|l| matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated));
        for l in lines
            .iter()
            .filter(|l| !matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated))
        {
            if own.is_none() && (l.x0 < x0 - 0.5 || l.x1 > x1 + 0.5) {
                continue;
            }
            if l.x0 < x0 - 0.5 {
                x0 = l.x0 - 1.0;
            }
            if l.x1 > x1 + 0.5 {
                x1 = l.x1 + 1.0;
            }
            let need = l.x1 - l.x0 + self.excess(l) + space::SPARE;
            if !wraps && !sized && x1 - x0 < need {
                if x1 - l.x1 < l.x0 - x0 {
                    x0 = x1 - need;
                } else {
                    x1 = x0 + need;
                }
            }
        }
        if ctx.width > 0.0 && x0 < ctx.left {
            x1 += ctx.left - x0;
            x0 = ctx.left;
        }
        match own {
            Some(_) => Some((x0, x1)),
            None => (cell != Some((x0, x1))).then_some((x0, x1)),
        }
    }

    /// `n` sits in a column of a table sized to its content.
    fn content_sized(&self, n: NodeId) -> bool {
        let Some(cell) = self.doc.ancestor(n, |k| matches!(k, NodeKind::Cell { .. })) else {
            return false;
        };
        let NodeKind::Cell { col, colspan, .. } = *self.kind(cell) else {
            return false;
        };
        let table = self
            .doc
            .ancestor(cell, |k| matches!(k, NodeKind::Table { .. }));
        match table.map(|t| self.kind(t)) {
            Some(NodeKind::Table { content_sized, .. }) => {
                colspan == 1 && content_sized.get(col as usize).copied().unwrap_or(false)
            }
            _ => false,
        }
    }

    /// How far short of the page's right margin the wrapped lines of a
    /// justified paragraph in the body end, where a narrower container set
    /// them. The shortest line is the edge: one ending in punctuation hangs
    /// past it.
    fn right_gap(&self, n: NodeId, lines: &[crate::layout::Line], ctx: &Ctx) -> Option<f64> {
        let page = &self.doc.pages[lines.first()?.page as usize];
        if ctx.width > 0.0
            || page.setup.columns > 1
            || self
                .doc
                .ancestor(n, |k| matches!(k, NodeKind::Columns { .. }))
                .is_some()
        {
            return None;
        }
        let edge = lines
            .iter()
            .filter(|l| matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated))
            .map(|l| l.x1)
            .reduce(f64::min)?;
        let gap = page.size[0] - page.setup.margins.right - edge;
        (gap >= 3.0).then_some(gap)
    }

    /// How far short of its right edge every line of an end-aligned
    /// paragraph ends, as a trailing `h` sets it, less the room Word's wider
    /// setting of its longest line takes, so the indent never wraps it. In
    /// a column sized to its content, the room [`Self::slack`] adds is no
    /// gap.
    fn end_gap(&self, n: NodeId, lines: &[crate::layout::Line], ctx: &Ctx) -> Option<f64> {
        let edge = self.right_edge(ctx, lines.first()?.page);
        let sized = self.content_sized(n);
        let (lo, hi) = lines
            .iter()
            .map(|l| l.x1)
            .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        let extra = if sized {
            super::tables::SIZED_SPARE
        } else {
            0.0
        };
        let wider = lines
            .iter()
            .map(|l| self.excess(l) + extra)
            .fold(0.0, f64::max);
        let gap = edge - hi - wider - 0.5;
        (gap >= 1.0 && hi - lo < 0.5).then_some(gap)
    }

    /// The side the lines of paragraph `n` are set against.
    pub(super) fn aligned(&self, n: NodeId, ctx: &Ctx) -> HAlign {
        self.read_align(n)
            .or(self.doc.nodes[n]
                .parent
                .and_then(|p| self.shell(p))
                .map(|s| s.align))
            .or(ctx.align)
            .or(self.par_style(n).map(|s| s.align))
            .unwrap_or_default()
    }

    /// of text no element tags. The objects and number the node holds go
    /// with its first line, after the drawings it anchors.
    pub(super) fn paragraph_of(
        &mut self,
        n: NodeId,
        lines: Vec<crate::layout::Line>,
        ctx: &Ctx,
    ) -> Vec<Entry> {
        let node = &self.doc.nodes[n];
        let Some(first) = lines.first() else {
            return Vec::new();
        };
        let opens = node.lines.first().is_some_and(|l| l.items == first.items);
        let first_x = first.x0;
        let kind = node.kind.clone();
        let style = self.par_style(n);
        let pitch = self.strides.pitch(n, &lines, style);
        let tall = lines.iter().flat_map(|l| &l.items).any(|r| {
            matches!(&self.doc.item(*r).kind, ItemKind::Raster { rect, .. } if rect.height() > pitch)
        });
        let rise = first
            .items
            .iter()
            .filter_map(|r| match &self.doc.item(*r).kind {
                ItemKind::Raster { rect, .. } => Some(rect.height()),
                _ => None,
            })
            .fold(0.0_f64, f64::max);
        let math = lines
            .iter()
            .flat_map(|l| &l.items)
            .any(|r| matches!(&self.doc.item(*r).kind, ItemKind::Math(_)));
        let mut props = line_props(pitch, false);
        let mut overflow = None;
        if let Some(sp) = props.spacing.as_mut() {
            if tall {
                sp.line = Some(Line::Auto(240));
            } else if math {
                sp.line = Some(Line::AtLeast(tw(pitch)));
            } else if let Some(o) = self.overflow(n, &lines, pitch) {
                sp.line = Some(Line::Exact(tw(o.room).max(1)));
                overflow = Some(o);
            }
        }
        let justify = matches!(kind, NodeKind::Par { justify: true, .. }) || self.justified(&lines);
        let align = self.aligned(n, ctx);
        props.align = match (align, justify) {
            (HAlign::Center, _) => Some(Align::Center),
            (HAlign::End, _) => Some(Align::End),
            (HAlign::Start, true) => Some(Align::Both),
            (HAlign::Start, false) => None,
        };
        props.bidi = first.rtl;
        props.suppress_line_numbers = self.numbered.as_ref().is_some_and(|s| !s.contains(&n));
        let (next, joined) = self.run_in(n);
        let par = match (next.is_some() || joined, self.doc.nodes[n].parent) {
            (true, Some(p)) => self.kind(p).clone(),
            _ => kind.clone(),
        };
        if align == HAlign::Start && ctx.list.is_none() && !first.rtl {
            let (field_first, hanging, edge) = match par {
                NodeKind::Par {
                    first_line,
                    hanging,
                    left,
                    ..
                } => (first_line, hanging, left.filter(|_| opens)),
                _ => (0.0, 0.0, None),
            };
            let column = 1 + lines
                .windows(2)
                .take_while(|w| w[1].page == w[0].page && w[1].baseline > w[0].baseline)
                .count();
            let (left, first_off) = if joined {
                let rest = if column >= 2 {
                    lines[1..column]
                        .iter()
                        .map(|l| l.x0)
                        .fold(f64::MAX, f64::min)
                } else {
                    edge.map_or(ctx.left, |e| e + hanging)
                };
                (rest - ctx.left, 0.0)
            } else if column >= 2 {
                let rest = lines[1..column]
                    .iter()
                    .map(|l| l.x0)
                    .fold(f64::MAX, f64::min);
                (rest - ctx.left, first.x0 - rest)
            } else if let Some(edge) = edge {
                let rest = edge + hanging;
                (rest - ctx.left, first.x0 - rest)
            } else {
                let delta = first.x0 - ctx.left;
                if field_first > 0.0 && (delta - field_first).abs() < 0.5 {
                    (0.0, field_first)
                } else if hanging > 0.0 {
                    (delta + hanging, -hanging)
                } else {
                    (delta, 0.0)
                }
            };
            let first = if first_off.abs() < 0.25 {
                None
            } else if first_off > 0.0 {
                Some(FirstLine::Indent(tw(first_off)))
            } else {
                Some(FirstLine::Hanging(tw(-first_off)))
            };
            let left = (left.abs() >= 0.25).then_some(tw(left));
            let right = match self.inked_edges(n, &lines, ctx) {
                Some((_, x1)) => Some(self.right_edge(ctx, lines[0].page) - x1),
                None => justify.then(|| self.right_gap(n, &lines, ctx)).flatten(),
            }
            .filter(|r| r.abs() >= 0.25)
            .map(tw);
            if left.is_some() || right.is_some() || first.is_some() {
                props.indent = Some(Indent { left, right, first });
            }
        } else if let Some(right) = (align == HAlign::End && ctx.list.is_none())
            .then(|| self.end_gap(n, &lines, ctx))
            .flatten()
            .filter(|_| self.inked_edges(n, &lines, ctx).is_none())
        {
            props.indent = Some(Indent {
                left: None,
                right: Some(tw(right)),
                first: None,
            });
        } else if let Some((x0, x1)) = self.inked_edges(n, &lines, ctx) {
            let left =
                (ctx.list.is_none() && (x0 - ctx.left).abs() >= 0.25).then(|| tw(x0 - ctx.left));
            let right = self.right_edge(ctx, first.page) - x1;
            let right = (right.abs() >= 0.25).then(|| tw(right));
            if left.is_some() || right.is_some() {
                props.indent = Some(Indent {
                    left,
                    right,
                    first: None,
                });
            }
        }
        if self.leads_title(n) {
            props.keep_next = Some(true);
        }
        if let Some((level, outlined)) = self.heading_of(n) {
            let level = level.clamp(1, 9);
            props.style = Some(if outlined {
                self.headings.insert(level);
                format!("Heading{level}")
            } else {
                self.unlisted.insert(level);
                format!("UnlistedHeading{level}")
            });
        }
        let builtin = if matches!(kind, NodeKind::Caption) {
            Some(("Caption", "caption"))
        } else if self
            .doc
            .ancestor(n, |k| matches!(k, NodeKind::RawLine))
            .is_some()
        {
            Some(("HTMLPreformatted", "HTML Preformatted"))
        } else if self
            .doc
            .ancestor(n, |k| matches!(k, NodeKind::Quote))
            .is_some()
        {
            Some(("Quote", "Quote"))
        } else if self
            .doc
            .ancestor(n, |k| matches!(k, NodeKind::Title))
            .is_some()
        {
            Some(("Title", "Title"))
        } else {
            None
        };
        if let (None, Some(style)) = (&props.style, builtin) {
            self.builtin.insert(style);
            props.style = Some(style.0.into());
        }
        if let Some(level) = ctx.toc {
            let level = level.clamp(1, 9);
            self.toc_levels.insert(level);
            props.style = Some(format!("TOC{level}"));
            props.tabs = vec![TabStop {
                kind: TabKind::Right,
                pos: tw(first.x1 - ctx.left),
                leader: TabLeader::Dot,
            }];
        }
        let mut prefix = None;
        if let Some((num, level)) = ctx.list {
            props.numbering = Some(NumRef { level, num });
            if let Some(o) = self.opening.take() {
                props.numbering = Some(o.numbering);
                props.indent = Some(o.indent);
                props.tabs = o.tabs;
                prefix = Some(o.label);
            }
        }
        let mut out = Vec::new();
        if opens {
            out = self.inline_shapes(n);
            out.extend(self.inline_images(n));
            for place in self.inline_places(n) {
                let drawings = self.text_box(place, ctx);
                let in_flow = matches!(
                    self.kind(place),
                    NodeKind::Place {
                        float: false,
                        valign: None,
                        ..
                    }
                );
                out.extend(drawings.into_iter().map(|d| match in_flow {
                    true => Entry::Flowing(first.page, d),
                    false => Entry::Drawing(first.page, d),
                }));
            }
        }
        let label = self.label_in(n).filter(|_| opens);
        let mut numbered = None;
        if let (Some(lab), Some((scheme, num, first))) = (label, ctx.hint_list) {
            if let NodeKind::Hint(BracketHint::Label { level }) = self.kind(lab).clone() {
                let l = (level as usize).saturating_sub(1).min(8);
                let next = self.counters.get(&num).map_or(0, |c| c[l]) + 1;
                let spec = &self.schemes[scheme].levels[l];
                let word = word_number(next, num_format(spec.format)).unwrap_or_default();
                let word = format!("{}{word}{}", spec.prefix, spec.suffix);
                if spec.visible && word.trim() != self.text_of(lab).trim() {
                    self.tally.count(Code::LabelMismatch, "", 1);
                    props.numbering = None;
                } else {
                    let counts = self.counters.entry(num).or_insert([0; 9]);
                    counts[l] = next;
                    for d in counts.iter_mut().skip(l + 1) {
                        *d = 0;
                    }
                    numbered = Some((scheme, num, first, l, lab));
                }
            }
        }
        if let Some((scheme, num, first, l, lab)) = numbered {
            let at = self.doc.nodes[lab]
                .frames
                .first()
                .map_or(first_x, |f| f.1.x0)
                - ctx.left;
            for m in self.doc.subtree(lab) {
                for c in &self.doc.nodes[m].children {
                    if let Child::Item(r) = c {
                        self.consumed.insert(*r);
                        self.skip.insert(*r);
                    }
                }
            }
            let indent = self.level_indent(scheme, l, at);
            self.face_level(scheme, l, lab);
            props.style = Some(format!("{}{}", self.schemes[scheme].style, l + 1));
            props.numbering = (!first).then_some(NumRef {
                level: l as u8,
                num,
            });
            props.indent = (tw(at) != tw(indent)).then(|| first_line(at));
        } else if props.style.is_none() {
            if let Some((name, next)) = self.role_of(n) {
                props.style = Some(self.role_style(&name, next.as_deref()));
            }
        }
        if prefix.is_none() {
            if let Some((label, node)) = self.label_prefix.take() {
                let at = self.doc.nodes[node]
                    .frames
                    .first()
                    .map(|f| tw(f.1.x0 - ctx.left));
                if let (Some(at), Some(indent)) = (at, props.indent.as_mut()) {
                    let left = indent.left.unwrap_or(0);
                    if left > at && indent.first.is_none() {
                        indent.first = Some(FirstLine::Hanging(left - at));
                        props.tabs.push(TabStop {
                            kind: TabKind::Left,
                            pos: left,
                            leader: TabLeader::None,
                        });
                    }
                }
                prefix = Some(label);
            }
        }
        let mut under = None;
        if let Some((frame, right, line, start)) = self.frame(n, first.page, ctx) {
            props.frame = Some(frame);
            under = line;
            if let Some((_, s)) = self.backdrop_within(n, first.page) {
                let inset = s.backdrop.unwrap_or_default();
                let (start, end) = (s.rect.x0 + inset.left, s.rect.x1 - inset.right);
                let one = lines.len() == 1;
                let (before, after) = (first.x0 - start, end - first.x1);
                if one && matches!(props.align, None | Some(Align::Start)) && before > 1.0 {
                    if (before - after).abs() <= 2.0 {
                        props.align = Some(Align::Center);
                    } else if after <= 1.0 {
                        props.align = Some(Align::End);
                    }
                }
                let indent = props.indent.get_or_insert_with(Indent::default);
                let left = tw(start - ctx.left);
                indent.left = (left != 0).then_some(left);
                indent.first = None;
            }
            if let Some(right) = right {
                let right = (right.abs() >= 0.25).then(|| tw(right));
                // The box's left side, where the paragraph sets none of its
                // own, as for a box Typst centres.
                let left = (start - ctx.left >= 0.25).then(|| tw(start - ctx.left));
                let indent = props.indent.get_or_insert_with(Indent::default);
                indent.right = right;
                indent.left = indent.left.or(left);
            }
        } else if let Some(s) = self
            .backdrop_around(n, first.page)
            .filter(|_| lines.len() == 1 && matches!(props.align, Some(Align::Center | Align::End)))
        {
            // A box drawn as a shape behind its one line, as a monogram is,
            // centres or ends the line within its own sides, with what room
            // its inset has for a face Word sets a little wider.
            let inset = s.backdrop.unwrap_or_default();
            let slack = space::SPARE + self.excess(&lines[0]);
            let (start, end) = match props.align {
                Some(Align::End) => (
                    s.rect.x0 + (inset.left - slack).max(0.0),
                    s.rect.x1 - inset.right,
                ),
                _ => (
                    s.rect.x0 + (inset.left - slack / 2.0).max(0.0),
                    s.rect.x1 - (inset.right - slack / 2.0).max(0.0),
                ),
            };
            let left = tw(start - ctx.left);
            let right = tw(self.right_edge(ctx, first.page) - end);
            if left > 0 || right > 0 {
                let indent = props.indent.get_or_insert_with(Indent::default);
                indent.left = (left > 0).then_some(left);
                indent.right = (right > 0).then_some(right);
                indent.first = None;
            }
        }
        let tabs = matches!(props.align, None | Some(Align::Start | Align::Both));
        let (mut content, stops) = self.runs(n, &lines, ctx, tabs);
        props.tabs.extend(stops);
        props.tabs.sort_by_key(|t| t.pos);
        props.tabs.dedup_by_key(|t| t.pos);
        if opens {
            self.mark(n, &mut content);
        }
        if let Some(label) = prefix {
            content.insert(
                0,
                Inline::Run(Run {
                    props: RunProps::default(),
                    content: vec![RunContent::Text(label), RunContent::Tab],
                }),
            );
        }
        if let Some(next) = next {
            props.mark = Some(RunProps {
                joined: true,
                ..RunProps::default()
            });
            let end = content.iter_mut().rev().find_map(|c| match c {
                Inline::Run(r) => match r.content.last_mut() {
                    Some(RunContent::Text(t)) => Some(t),
                    _ => None,
                },
                _ => None,
            });
            let spaced = self.line_text(next).starts_with(char::is_whitespace);
            if let Some(t) = end.filter(|t| !spaced && !t.ends_with(char::is_whitespace)) {
                t.push(' ');
            }
        }
        let last = lines.last().expect("a line");
        let mut at = self.placed(n, ctx, style, first, last, pitch);
        at.joined = joined;
        at.under = under.map(|y| (first.page, y));
        // Word sets a picture taller than the line on the baseline and
        // raises the line's top to the picture's.
        if tall && rise > pitch {
            at.object = true;
            at.pitch = rise;
            at.key = None;
        }
        if let Some(o) = overflow {
            lower_runs(&mut content, (2.0 * o.lower).round() as i32);
            at.end = Prev::Baseline(first.page, o.bottom - 0.2 * pitch);
            at.bottom = Some((first.page, o.bottom));
        }
        out.push(Entry::Par(Paragraph { props, content }, at));
        out
    }

    /// The box of fixed height paragraph `n` sits in on `page`: its top and
    /// bottom. It is the nearest of a block Typst gave a height, and a cell
    /// every row of which Typst sized at a length.
    fn fixed_box(&self, n: NodeId, page: u32) -> Option<(f64, f64)> {
        let mut at = self.doc.nodes[n].parent;
        while let Some(m) = at {
            match *self.kind(m) {
                NodeKind::Block {
                    extent: Some((p, top, bottom)),
                    ..
                } => return (p == page).then_some((top, bottom)),
                NodeKind::Cell { row, rowspan, .. } => {
                    let table = self
                        .doc
                        .ancestor(m, |k| matches!(k, NodeKind::Table { .. }))?;
                    let NodeKind::Table {
                        rows, fixed_rows, ..
                    } = self.kind(table)
                    else {
                        return None;
                    };
                    let span = row as usize..(row + rowspan.max(1)) as usize;
                    let height = span
                        .clone()
                        .map(|r| fixed_rows.get(r).copied().flatten())
                        .sum::<Option<f64>>()?;
                    let &(p, top) = rows.get(span.start)?;
                    let bottom = match rows.get(span.end) {
                        Some(&(q, next)) if q == p => next,
                        _ => top + height,
                    };
                    return (p == page).then_some((top, bottom));
                }
                _ => {}
            }
            at = self.doc.nodes[m].parent;
        }
        None
    }

    /// How far the ink of `line`'s text reaches above its baseline, four
    /// fifths of a run's size where its ink is not known.
    pub(super) fn line_ink(&self, line: &crate::layout::Line) -> f64 {
        line.items
            .iter()
            .filter_map(|r| match &self.doc.item(*r).kind {
                ItemKind::Text(t) => Some(t.ink_top.unwrap_or(0.8 * t.size)),
                _ => None,
            })
            .fold(0.0, f64::max)
    }

    /// How the one line of paragraph `n`, set at `pitch`, fits the box of
    /// fixed height it overflows, as Typst lets it. Word grows a row or
    /// pushes what follows to hold a line; in an exact line it sets the
    /// baseline four fifths of the way down, however short the line, and
    /// clips the ink above the line's top. So the line ends at the box's
    /// bottom, and its runs drop to Typst's baseline, or further where their
    /// ink would reach above the line's top: Typst draws a glyph taller
    /// than its line box above the box, where Word would cut it.
    pub(super) fn overflow(
        &self,
        n: NodeId,
        lines: &[crate::layout::Line],
        pitch: f64,
    ) -> Option<Overflow> {
        let [line] = lines else {
            return None;
        };
        if self.doc.nodes[n].lines.len() != 1 {
            return None;
        }
        let (top, bottom) = self.fixed_box(n, line.page)?;
        if line.baseline + 0.2 * pitch - bottom < 0.5 {
            return None;
        }
        let start = (line.baseline - 0.8 * pitch).max(top);
        let room = bottom - start;
        let ascent = self.line_ink(line);
        let baseline = line.baseline.max(start + ascent);
        (room > 0.0).then_some(Overflow {
            room,
            lower: baseline - (start + 0.8 * room),
            bottom,
        })
    }

    /// The frame the nearest painted block around paragraph `n` gives it on
    /// `page`, the right indent that ends its text inside that block where
    /// the block paints its right side, where the top of the block's bottom
    /// line stands, and where the block's content starts on the left. A
    /// block none of whose lines wrap ends further right by
    /// [`space::SPARE`] and what its unkerned text adds, so text Word sets a
    /// little wider still fits its line.
    fn frame(
        &self,
        n: NodeId,
        page: u32,
        ctx: &Ctx,
    ) -> Option<(Frame, Option<f64>, Option<f64>, f64)> {
        let (block, shape) = self
            .backdrop_within(n, page)
            .or_else(|| self.backdrop_above(n, page))?;
        if !self.framed(block) {
            return None;
        }
        let inset = shape.backdrop?;
        let pad = |d: f64| (d.round().max(0.0) as u32).min(31);
        let paper = self.doc.pages[page as usize].fill;
        let lines = match shape.sides {
            Some(sides) => sides.map(edge),
            None => std::array::from_fn(|_| {
                border(shape.stroke).map(|b| Border {
                    style: super::dash_style(shape.dash.as_deref(), b.width()),
                    ..b
                })
            }),
        };
        let (top, bottom) = self.frame_pads(block, page, shape, &lines);
        // A side's line stands inside the box, as Typst's centred stroke
        // nearly does, so a table cell with no margin keeps it.
        let mut frame = Frame {
            fill: shape.fill.map(|c| shade(c, shape.opacity.fill, paper)),
            top: pad(top.unwrap_or(inset.top)),
            right: pad(inset.right - width(&lines[1])),
            bottom: pad(bottom.unwrap_or(inset.bottom)),
            left: pad(inset.left - width(&lines[3])),
            lines,
        };
        let nodes = self.doc.subtree(block);
        let lines = || nodes.iter().flat_map(|m| self.doc.nodes[*m].lines.iter());
        let wraps = lines().any(|l| matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated));
        let edge = self.right_edge(ctx, page);
        let slack = if wraps {
            0.0
        } else {
            space::SPARE + lines().map(|l| self.excess(l)).fold(0.0, f64::max)
        };
        let right = if frame.lines[1].is_some() {
            // The slack comes out of the space inside the right border, so
            // the border stays where the box's side is.
            let border = shape.rect.x1 - inset.right + f64::from(frame.right);
            frame.right = pad(inset.right - width(&frame.lines[1]) - slack);
            Some((edge - (border - f64::from(frame.right))).max(0.0))
        } else {
            shape
                .fill
                .map(|_| (edge - (shape.rect.x1 - inset.right) - slack).max(0.0))
        };
        let under = frame.lines[2]
            .as_ref()
            .map(|b| shape.rect.y1 - b.size as f64 / 16.0);
        Some((frame, right, under, shape.rect.x0 + inset.left))
    }

    /// The shape the nearest box around paragraph `n` paints behind it,
    /// through the paragraphs, alignments and boxes that hold no other ink.
    fn backdrop_around(&self, n: NodeId, page: u32) -> Option<&'a crate::layout::Shape> {
        if let Some((_, s)) = self.backdrop_within(n, page) {
            return Some(s);
        }
        let mut at = n;
        loop {
            let m = self.doc.nodes[at].parent?;
            let through = matches!(
                self.kind(m),
                NodeKind::Par { .. }
                    | NodeKind::InlineRun { .. }
                    | NodeKind::Align { .. }
                    | NodeKind::NoBreak
            ) || matches!(self.kind(m).flow(), Flow::Bracket);
            if !through {
                return None;
            }
            let others = self.doc.nodes[m].children.iter().any(|c| match c {
                Child::Node(k) => *k != at && self.inks(*k),
                Child::Item(r) => matches!(self.doc.item(*r).kind, ItemKind::Text(_)),
            });
            let behind = self.backdrop(m, page).or_else(|| {
                self.doc.nodes[m].children.iter().find_map(|c| match c {
                    Child::Item(r) if r.page == page => match &self.doc.item(*r).kind {
                        ItemKind::Shape(s) if s.fill.is_some() && !s.edge => Some(s),
                        _ => None,
                    },
                    _ => None,
                })
            });
            if let Some(s) = behind {
                return (!others).then_some(s);
            }
            if others {
                return None;
            }
            at = m;
        }
    }

    /// The nearest painted block around paragraph `n` with only brackets
    /// between.
    fn backdrop_above(&self, n: NodeId, page: u32) -> Option<(NodeId, &'a crate::layout::Shape)> {
        let mut at = self.doc.nodes[n].parent;
        loop {
            let m = at.filter(|&m| self.bracket(m) || self.shell(m).is_some())?;
            if let Some(s) = self.backdrop(m, page) {
                return Some((m, s));
            }
            at = self.doc.nodes[m].parent;
        }
    }

    /// Whether `m` is a bracket a backdrop reaches the paragraph it frames
    /// through, a `NoBreak` box among them.
    fn bracket(&self, m: NodeId) -> bool {
        matches!(self.kind(m).flow(), Flow::Bracket) || *self.kind(m) == NodeKind::NoBreak
    }

    /// The painted block that paragraph `n` sets all its content in, as a
    /// heading a show rule draws a box around does.
    fn backdrop_within(&self, n: NodeId, page: u32) -> Option<(NodeId, &'a crate::layout::Shape)> {
        let mut at = n;
        loop {
            let mut kids = self.doc.nodes[at]
                .children
                .iter()
                .filter_map(|c| match c {
                    Child::Node(m) => Some(*m),
                    Child::Item(_) => None,
                })
                .filter(|&m| self.inks(m));
            let (Some(m), None) = (kids.next(), kids.next()) else {
                return None;
            };
            let loose = self.doc.nodes[at].children.iter().any(|c| {
                matches!(c, Child::Item(r) if !matches!(self.doc.item(*r).kind, ItemKind::Mark(_)))
            });
            if loose || !self.bracket(m) {
                return None;
            }
            if let Some(s) = self.backdrop(m, page) {
                return Some((m, s));
            }
            at = m;
        }
    }

    /// Whether a paragraph takes painted block `block`'s backdrop on `page`
    /// as its frame: one inside it with only brackets between, or the one
    /// it sets all the content of.
    pub(super) fn claimed(&self, block: NodeId, page: u32) -> bool {
        let inside = self.doc.subtree(block).into_iter().any(|m| {
            if m == block || !matches!(self.kind(m).flow(), Flow::Paragraph) {
                return false;
            }
            let mut at = self.doc.nodes[m].parent;
            while let Some(p) = at {
                if p == block {
                    return true;
                }
                if !self.bracket(p) {
                    return false;
                }
                at = self.doc.nodes[p].parent;
            }
            false
        });
        inside || {
            let mut at = self.doc.nodes[block].parent;
            while let Some(p) = at.filter(|&p| matches!(self.kind(p).flow(), Flow::Bracket)) {
                at = self.doc.nodes[p].parent;
            }
            at.is_some_and(|p| {
                matches!(self.kind(p).flow(), Flow::Paragraph)
                    && self
                        .backdrop_within(p, page)
                        .is_some_and(|(b, _)| b == block)
            })
        }
    }

    /// The style of `n` where it is a paragraph that sets no line of its
    /// own, only one paragraph inside it, as a heading a show rule sets as
    /// inline text is set inside the paragraph around it.
    fn shell(&self, n: NodeId) -> Option<ParStyle> {
        let NodeKind::Par { style, .. } = self.kind(n) else {
            return None;
        };
        if !self.doc.nodes[n].lines.is_empty() {
            return None;
        }
        let mut kids = self.doc.nodes[n].children.iter().filter(|c| match c {
            Child::Node(m) => self.inks(*m),
            Child::Item(r) => !matches!(self.doc.item(*r).kind, ItemKind::Mark(_)),
        });
        match (kids.next(), kids.next()) {
            (Some(Child::Node(m)), None) if !self.doc.nodes[*m].lines.is_empty() => *style,
            _ => None,
        }
    }

    /// Whether anything under `n` draws.
    fn inks(&self, n: NodeId) -> bool {
        self.doc.subtree(n).into_iter().any(|m| {
            self.doc.nodes[m]
                .children
                .iter()
                .any(|c| matches!(c, Child::Item(r) if !matches!(self.doc.item(*r).kind, ItemKind::Mark(_))))
        })
    }

    /// The space between a frame's top and bottom lines and its text that
    /// sets those lines where `shape` draws its edges: Word measures from
    /// the top of a paragraph's first line and the bottom of its last, where
    /// Typst's inset is from the text's edges. A block a heading's show rule
    /// sets holds no paragraph: the heading's lines are those of its text.
    fn frame_pads(
        &self,
        block: NodeId,
        page: u32,
        shape: &crate::layout::Shape,
        lines: &[Option<crate::model::Border>; 4],
    ) -> (Option<f64>, Option<f64>) {
        let has_lines = |m: NodeId| self.doc.nodes[m].lines.iter().any(|l| l.page == page);
        let mut pars: Vec<NodeId> = self
            .doc
            .subtree(block)
            .into_iter()
            .filter(|&m| has_lines(m))
            .collect();
        if pars.is_empty() {
            let mut at = self.doc.nodes[block].parent;
            while let Some(m) = at {
                if has_lines(m) {
                    pars.push(m);
                    break;
                }
                at = self.doc.nodes[m].parent;
            }
        }
        let on_page = |m: NodeId| -> Vec<crate::layout::Line> {
            self.doc.nodes[m]
                .lines
                .iter()
                .filter(|l| l.page == page)
                .cloned()
                .collect()
        };
        let pitch =
            |m: NodeId, ls: &[crate::layout::Line]| self.strides.pitch(m, ls, self.par_style(m));
        let top = pars.first().and_then(|&m| {
            let ls = on_page(m);
            Some(ls.first()?.baseline - 0.8 * pitch(m, &ls))
        });
        let bottom = pars.last().and_then(|&m| {
            let ls = on_page(m);
            Some(ls.last()?.baseline + 0.2 * pitch(m, &ls))
        });
        (
            top.map(|t| t - shape.rect.y0 - width(&lines[0])),
            bottom.map(|b| shape.rect.y1 - b - width(&lines[2])),
        )
    }

    /// The fill and line the painted boxes between `item_node` and `top`
    /// give a run on `page`.
    fn box_paint(
        &self,
        item_node: NodeId,
        top: NodeId,
        page: u32,
    ) -> (Option<String>, Option<Border>) {
        let mut at = Some(item_node);
        while let Some(n) = at.filter(|n| *n != top) {
            if (*self.kind(n) == NodeKind::NoBreak
                || matches!(self.kind(n), NodeKind::Block { .. }) && self.in_line(n))
                && self.backdrop_within(top, page).is_none_or(|(b, _)| b != n)
                && let Some(s) = self.backdrop(n, page).filter(|_| self.framed(n))
            {
                let paper = self.doc.pages[page as usize].fill;
                return (
                    s.fill.map(|c| shade(c, s.opacity.fill, paper)),
                    border(s.stroke),
                );
            }
            at = self.doc.nodes[n].parent;
        }
        (None, None)
    }

    /// The first `label` hint among `n`'s inline content.
    pub(super) fn label_in(&self, n: NodeId) -> Option<NodeId> {
        self.doc.nodes[n].children.iter().find_map(|c| match c {
            Child::Node(m) => match self.kind(*m) {
                NodeKind::Hint(BracketHint::Label { .. }) => Some(*m),
                k if k.is_inline() => self.label_in(*m),
                _ => None,
            },
            Child::Item(_) => None,
        })
    }

    /// The role a paragraph sits in, or that brackets its inline content.
    pub(super) fn role_of(&self, n: NodeId) -> Option<(String, Option<String>)> {
        let role = |k: &NodeKind| match k {
            NodeKind::Hint(BracketHint::Role { name, next }) => Some((name.clone(), next.clone())),
            _ => None,
        };
        let mut at = Some(n);
        while let Some(m) = at {
            if let Some(r) = role(self.kind(m)) {
                return Some(r);
            }
            at = self.doc.nodes[m].parent;
        }
        self.doc
            .subtree(n)
            .into_iter()
            .find_map(|m| role(self.kind(m)))
    }

    /// The places inside `n`'s inline content, which a paragraph cannot hold.
    pub(super) fn inline_places(&self, n: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        for c in &self.doc.nodes[n].children {
            if let Child::Node(m) = c {
                match self.kind(*m) {
                    NodeKind::Place { .. } => out.push(*m),
                    k if read_into(k) => out.extend(self.inline_places(*m)),
                    _ => {}
                }
            }
        }
        out
    }

    /// The alignment of the innermost Align bracket, or block set centred or
    /// to the end, that a paragraph reads all its content through.
    pub(super) fn read_align(&self, n: NodeId) -> Option<HAlign> {
        let mut at = n;
        let mut found = None;
        loop {
            let mut nodes = self.doc.nodes[at].children.iter().filter(|c| match c {
                Child::Node(_) => true,
                Child::Item(r) => matches!(self.doc.item(*r).kind, ItemKind::Text(_)),
            });
            let (Some(Child::Node(m)), None) = (nodes.next(), nodes.next()) else {
                return found;
            };
            match self.kind(*m) {
                NodeKind::Align { h } => return Some(*h),
                NodeKind::Block { style, .. } => {
                    if style.align != HAlign::Start {
                        found = Some(style.align);
                    }
                    at = *m;
                }
                NodeKind::Hint(_) => at = *m,
                _ => return found,
            }
        }
    }

    /// The runs of `n`'s lines, joined into running text, and the tab stops
    /// the tabs among them set to, from the container's edge: a left stop
    /// where the run after a tab starts, or a right stop at the edge for the
    /// last tab of a line that ends there. A wide gap is a tab when `tabs`
    /// allows one, and a space otherwise, since Word sets a left tab stop in
    /// a centred or right-aligned line from the line's edge, not where the
    /// text after it starts.
    pub(super) fn runs(
        &mut self,
        n: NodeId,
        lines: &[crate::layout::Line],
        ctx: &Ctx,
        tabs: bool,
    ) -> (Vec<Inline>, Vec<TabStop>) {
        let mut out: Vec<(Option<LinkTarget>, Inline)> = Vec::new();
        let mut stops: Vec<TabStop> = Vec::new();
        // The blanks set as tabs: where in `out`, their stop, where they
        // start, and how many spaces span them.
        let mut blanks: Vec<(usize, usize, crate::model::Twips, usize)> = Vec::new();
        let mut tabbed = false;
        let mut display = false;
        for (li, line) in lines.iter().enumerate() {
            let start = out.len();
            // A line after a forced break sets its first text where Typst
            // set it, past the start its paragraph's other lines share, as
            // an `h` that opens the line does.
            let mut opening = (li > 0 && lines[li - 1].end == LineEnd::Forced)
                .then(|| {
                    lines[1..]
                        .iter()
                        .filter(|l| l.page == line.page)
                        .map(|l| l.x0)
                        .fold(f64::INFINITY, f64::min)
                })
                .filter(|_| tabs && !line.rtl);
            // Where the last text run that is not raised starts and ends,
            // its size, whether whitespace ends it, and whether it reads
            // right to left.
            let mut prev: Option<(f64, f64, f64, bool, bool)> = None;
            // The painted box the last text run sits in, whose inset the
            // gap at its edge keeps however small.
            let mut prev_pill: Option<NodeId> = None;
            let mut last_tab = None;
            // The leaders already set as a tab on this line.
            let mut led: Vec<NodeId> = Vec::new();
            // The repeat the last text run sits in, whose copies Typst
            // spaces to fill its box, so no gap between them is a space.
            let mut in_repeat: Option<NodeId> = None;
            // The props, face and size of the last text run written, which a
            // fill-in line after it is set in.
            let mut written: Option<(RunProps, crate::layout::FontId, f64)> = None;
            let edge = self.text_edge(ctx, line.page);
            let kept = matches!(line.end, LineEnd::Forced | LineEnd::Last);
            let flush = kept && (edge - line.x1).abs() < FLUSH;
            // Whether the leader or fill-in line at item `i` (of leader `l`)
            // is followed by text alone on a line that ends at the edge: a
            // right tab stop there holds that text flush however wide Word
            // sets the text before.
            let closing = |this: &Self, i: usize, l: Option<NodeId>| {
                flush
                    && line.items[i + 1..].iter().all(|r| {
                        let item = this.doc.item(*r);
                        match item.kind {
                            ItemKind::Text(_) => {
                                let o = this.leader_of(item.node, n);
                                o.is_none() || o == l
                            }
                            ItemKind::Mark(_) => true,
                            _ => false,
                        }
                    })
            };
            let texts: Vec<ItemRef> = line.items.clone();
            let squeeze = self.squeeze(line, n);
            let main = texts
                .iter()
                .filter_map(|r| match &self.doc.item(*r).kind {
                    ItemKind::Text(t) if !self.doc.raised(self.doc.item(*r).node, n) => {
                        Some(t.size)
                    }
                    _ => None,
                })
                .reduce(f64::max);
            for (i, r) in texts.iter().enumerate() {
                if self.skip.contains(r) {
                    prev = None;
                    continue;
                }
                self.consumed.insert(*r);
                let opens = opening.take();
                let item = self.doc.item(*r);
                if !matches!(item.kind, ItemKind::Text(_)) {
                    prev = None;
                }
                match &item.kind {
                    ItemKind::Text(t) => {
                        let chain = self.chain(item.node, n);
                        let fill = chain.iter().any(|k| matches!(k, NodeKind::TocFill));
                        let page = chain.iter().any(|k| matches!(k, NodeKind::TocPage));
                        let repeat = self.leader_of(item.node, n);
                        let copies =
                            repeat.is_some() && std::mem::replace(&mut in_repeat, repeat) == repeat;
                        let leader = repeat
                            .filter(|_| tabs && !line.rtl && !fill && !page && !tabbed)
                            .filter(|&l| closing(self, i, Some(l)))
                            .and_then(|l| Some((l, self.leader(l, n, line)?)));
                        if let Some((l, kind)) = leader {
                            prev = None;
                            if led.contains(&l) {
                                continue;
                            }
                            led.push(l);
                            last_tab = None;
                            stops.push(TabStop {
                                kind: TabKind::Right,
                                pos: tw(edge - ctx.left),
                                leader: kind,
                            });
                            let props = self.run_props(t, &chain);
                            out.push((None, Inline::Run(tab_run(props))));
                            continue;
                        }
                        let raised = self.doc.raised(item.node, n);
                        let before = prev.take();
                        let mut gap = None;
                        // Spacing that widens the space the text before ends
                        // with, or this text starts with, to the gap.
                        let mut widen: Option<crate::model::Twips> = None;
                        let pill = self.pill_of(item.node, n);
                        let left = std::mem::replace(&mut prev_pill, pill);
                        let edge = left != pill;
                        // Word sets a run border's width outside its text,
                        // in the gap at the box's edge.
                        let rims: f64 = [left, pill]
                            .into_iter()
                            .flatten()
                            .filter(|&b| edge && !self.pill(b))
                            .filter_map(|b| {
                                self.backdrops_of(b)
                                    .find_map(|(_, s)| s.stroke.map(|(w, _)| w))
                            })
                            .sum();
                        if !raised && !fill && !page && !tabbed {
                            prev = Some((
                                t.origin[0],
                                t.origin[0] + t.width,
                                t.size,
                                t.text.ends_with(char::is_whitespace),
                                t.rtl,
                            ));
                            if let Some((start, end, size, spaced, rtl)) =
                                before.filter(|_| !copies)
                            {
                                let em = size.max(t.size);
                                let spaced = spaced || t.text.starts_with(char::is_whitespace);
                                let wide = match (rtl, t.rtl) {
                                    (false, false) => t.origin[0] - end,
                                    (true, true) => start - t.origin[0] - t.width,
                                    _ => 0.0,
                                };
                                let ltr = !line.rtl && !rtl;
                                let space = self.space_width(Some(t.font), t.size);
                                let stretched = wide - space > STRETCH_EMS * em;
                                gap =
                                    if wide >= GAP_EMS.1 * em && tabs && ltr && (kept || stretched)
                                    {
                                        last_tab = Some(stops.len());
                                        stops.push(TabStop {
                                            kind: TabKind::Left,
                                            pos: tw(t.origin[0] - ctx.left),
                                            leader: TabLeader::None,
                                        });
                                        Some((RunContent::Tab, None))
                                    } else if (wide >= GAP_EMS.1 * em || edge && wide >= PILL_GAP)
                                        && ltr
                                        && spaced
                                    {
                                        widen = Some(tw(wide - squeeze - rims));
                                        None
                                    } else if wide >= GAP_EMS.1 * em && ltr {
                                        let room = wide - space - squeeze;
                                        Some((RunContent::Text(" ".into()), Some(tw(room))))
                                    } else if wide >= GAP_EMS.0 * em && !spaced {
                                        Some((RunContent::Text(" ".into()), None))
                                    } else {
                                        None
                                    };
                            } else if let Some(base) = opens.filter(|_| !t.rtl) {
                                if t.origin[0] - base >= GAP_EMS.1 * t.size {
                                    last_tab = Some(stops.len());
                                    stops.push(TabStop {
                                        kind: TabKind::Left,
                                        pos: tw(t.origin[0] - ctx.left),
                                        leader: TabLeader::None,
                                    });
                                    gap = Some((RunContent::Tab, None));
                                }
                            }
                        }
                        if (fill || page) && !tabbed {
                            tabbed = true;
                            if let Some((_, Inline::Run(r))) = out.last_mut() {
                                if let Some(RunContent::Text(t)) = r.content.last_mut() {
                                    let trimmed = t.trim_end().len();
                                    t.truncate(trimmed);
                                }
                            }
                            out.push((
                                None,
                                Inline::Run(Run {
                                    props: RunProps::default(),
                                    content: vec![RunContent::Tab],
                                }),
                            ));
                        }
                        if fill || (tabbed && !page && t.text.trim().is_empty()) {
                            continue;
                        }
                        let shown = t
                            .text
                            .trim_matches(|c: char| c.is_whitespace() || c == '\u{2060}');
                        if page && shown.is_empty() {
                            continue;
                        }
                        if page {
                            let numeral = shown.chars().all(|c| c.is_ascii_digit())
                                || is_roman(shown, false)
                                || is_roman(shown, true)
                                || (shown.len() == 1
                                    && shown.chars().all(|c| c.is_ascii_alphabetic()));
                            self.toc_prefixed |= !numeral;
                        }
                        // A box Typst wrapped, as one holding a letter's
                        // body is, wraps in Word too.
                        let boxed = |r: &ItemRef| {
                            self.doc
                                .ancestor(self.doc.item(*r).node, |k| *k == NodeKind::NoBreak)
                        };
                        let nobreak = chain.iter().any(|k| matches!(k, NodeKind::NoBreak))
                            && boxed(r).is_none_or(|b| {
                                lines
                                    .iter()
                                    .filter(|l| l.items.iter().any(|q| boxed(q) == Some(b)))
                                    .count()
                                    <= 1
                            });
                        let shaped = |s: &str| {
                            if nobreak {
                                s.replace(' ', "\u{a0}").replace('-', "\u{2011}")
                            } else {
                                s.to_string()
                            }
                        };
                        let mut text = shaped(if page { shown } else { &t.text });
                        let mut props = self.run_props(t, &chain);
                        written = Some((props.clone(), t.font, t.size));
                        let (shade, border) = self.box_paint(item.node, n, r.page);
                        props.shade = props.shade.or(shade);
                        props.border = border;
                        if let (Some(_), Some(main)) = (props.vert, main) {
                            props.size = Some((main * 2.0).round().max(2.0) as u32);
                        }
                        if let Some((content, widened)) = gap {
                            out.push((
                                None,
                                Inline::Run(Run {
                                    props: RunProps {
                                        spacing: widened
                                            .map(|w| w + props.spacing.unwrap_or(0))
                                            .or(props.spacing),
                                        ..bare(props.clone())
                                    },
                                    content: vec![content],
                                }),
                            ));
                        }
                        let link = chain.iter().find_map(|k| self.link_target(k));
                        let number = ctx.page_number.and_then(|p| {
                            let tag = self
                                .doc
                                .ancestor(item.node, |k| matches!(k, NodeKind::PageNumber));
                            let (a, b, own) = self.pages.number_in(t, p, tag)?;
                            let (format, lead, digits, trail) = match own {
                                Some(format) => (format, "", &t.text[a..b], ""),
                                None => {
                                    let printed = self.pages.printed(p)?;
                                    (
                                        printed.format,
                                        &*printed.before,
                                        &*printed.digits,
                                        &*printed.after,
                                    )
                                }
                            };
                            let total = self.pages.total_in(t, p, b, format);
                            Some((a, b, own, lead, digits, trail, total))
                        });
                        if let Some((a, b, own, lead, digits, trail, total)) = number {
                            let run = |text: String| Run {
                                props: props.clone(),
                                content: vec![RunContent::Text(text)],
                            };
                            let field = |instruction: &str, shown: &str| Field {
                                instruction: instruction.into(),
                                props: props.clone(),
                                result: vec![run(shown.to_string())],
                                locked: false,
                            };
                            let end = t.text.len();
                            let (c, d) = total.map_or((end, end), |(c, d, ..)| (c, d));
                            let before = shaped(&format!("{}{lead}", &t.text[..a]));
                            let after = shaped(&format!("{trail}{}", &t.text[b..c]));
                            if !before.is_empty() {
                                out.push((link.clone(), Inline::Run(run(before))));
                            }
                            let page = match own {
                                Some(format) => format!("PAGE{}", format_switch(format)),
                                None => "PAGE".into(),
                            };
                            out.push((link.clone(), Inline::Field(field(&page, digits))));
                            if !after.is_empty() {
                                out.push((link.clone(), Inline::Run(run(after))));
                            }
                            if let Some((_, _, counts, format)) = total {
                                let counts = match format {
                                    NumFormat::Decimal => counts.to_string(),
                                    _ => format!("{counts}{}", format_switch(format)),
                                };
                                out.push((
                                    link.clone(),
                                    Inline::Field(field(&counts, &t.text[c..d])),
                                ));
                                let tail = shaped(&t.text[d..]);
                                if !tail.is_empty() {
                                    out.push((link, Inline::Run(run(tail))));
                                }
                            }
                            continue;
                        }
                        if let Some(w) = widen {
                            let ended = match out.last_mut() {
                                Some((_, Inline::Run(r))) => widen_end(r, w),
                                _ => None,
                            };
                            if let Some(tail) = ended {
                                if let Some(tail) = tail {
                                    let link = out.last().and_then(|(l, _)| l.clone());
                                    out.push((link, Inline::Run(tail)));
                                }
                            } else if let Some(space) =
                                text.chars().next().filter(|c| c.is_whitespace())
                            {
                                let n = space.len_utf8();
                                out.push((
                                    link.clone(),
                                    Inline::Run(Run {
                                        props: RunProps {
                                            spacing: Some(w + props.spacing.unwrap_or(0)),
                                            ..props.clone()
                                        },
                                        content: vec![RunContent::Text(text[..n].to_string())],
                                    }),
                                ));
                                text = text[n..].to_string();
                            }
                        }
                        out.push((
                            link,
                            Inline::Run(Run {
                                props,
                                content: vec![RunContent::Text(text)],
                            }),
                        ));
                    }
                    ItemKind::Raster {
                        image, rect, alt, ..
                    } => {
                        let drawing = self.picture(*image, *rect, alt.clone(), Placement::Inline);
                        let position = (2.0 * (line.baseline - rect.y1)).round() as i32;
                        out.push((
                            None,
                            Inline::Run(Run {
                                props: RunProps {
                                    position: (position != 0).then_some(position),
                                    ..RunProps::default()
                                },
                                content: vec![RunContent::Drawing(drawing)],
                            }),
                        ));
                    }
                    ItemKind::Shape(shape)
                        if tabs && !line.rtl && !tabbed && closing(self, i, None) =>
                    {
                        last_tab = None;
                        stops.push(TabStop {
                            kind: TabKind::Right,
                            pos: tw(edge - ctx.left),
                            leader: match shape.dash.is_some() {
                                true => TabLeader::Dot,
                                false => TabLeader::Underscore,
                            },
                        });
                        let props = match &written {
                            Some((p, f, _)) if shape.dash.is_none() => {
                                self.ruled(shape, p.clone(), *f, line.baseline)
                            }
                            Some((p, ..)) => p.clone(),
                            None => RunProps::default(),
                        };
                        out.push((None, Inline::Run(tab_run(inked(shape, props)))));
                    }
                    ItemKind::Shape(shape) => {
                        let (props, font, size) = match &written {
                            Some((p, f, s)) => (p.clone(), Some(*f), *s),
                            None => (RunProps::default(), None, main.unwrap_or(10.0)),
                        };
                        let blank = bare(inked(shape, props));
                        let underlined = RunProps {
                            underline: Some(Underline::Single),
                            ..blank.clone()
                        };
                        let spaces = (shape.rect.width() / self.space_width(font, size))
                            .round()
                            .max(1.0) as usize;
                        // Where the text before ends, which a shape drawn in
                        // a box of its own may place its rect apart from.
                        let start = texts[..i]
                            .iter()
                            .rev()
                            .find_map(|r| match &self.doc.item(*r).kind {
                                ItemKind::Text(t) => Some(t.origin[0] + t.width),
                                _ => None,
                            })
                            .filter(|end| *end <= shape.rect.x1)
                            .unwrap_or(shape.rect.x0)
                            .max(shape.rect.x0);
                        if tabs && kept && !line.rtl && !tabbed {
                            last_tab = None;
                            blanks.push((out.len(), stops.len(), tw(start - ctx.left), spaces));
                            stops.push(TabStop {
                                kind: TabKind::Left,
                                pos: tw(start + shape.rect.width() - ctx.left),
                                leader: TabLeader::None,
                            });
                            out.push((
                                None,
                                Inline::Run(Run {
                                    props: underlined,
                                    content: vec![RunContent::Tab],
                                }),
                            ));
                            continue;
                        }
                        out.push((
                            None,
                            Inline::Run(Run {
                                props: underlined,
                                content: vec![RunContent::Text("\u{a0}".repeat(spaces))],
                            }),
                        ));
                        out.push((
                            None,
                            Inline::Run(Run {
                                props: blank,
                                content: vec![RunContent::Text("\u{2060}".into())],
                            }),
                        ));
                    }
                    ItemKind::Math(eq) => {
                        display |= eq.display;
                        out.push((
                            None,
                            Inline::Math(OfficeMath {
                                body: eq.body.clone(),
                                size: Some((main.unwrap_or(eq.size) * 2.0).round().max(2.0) as u32),
                                display: None,
                                number: None,
                            }),
                        ))
                    }
                    ItemKind::Mark(PointHint::Task { done, size, .. }) => {
                        let mut run = task_box(*done, main.unwrap_or(*size));
                        run.content.push(RunContent::Text(" ".into()));
                        out.push((None, Inline::Run(run)));
                    }
                    ItemKind::Mark(PointHint::FootnoteRef { note, .. })
                        if !self.in_body() && !self.notes.contains_key(note) =>
                    {
                        out.push((None, Inline::Run(self.stranded_mark(*note))));
                    }
                    ItemKind::Mark(PointHint::FootnoteRef { note, .. })
                        if self.stranded.contains(note) =>
                    {
                        out.push((
                            None,
                            Inline::Run(Run {
                                props: RunProps {
                                    vert: Some(VertAlign::Superscript),
                                    ..RunProps::default()
                                },
                                content: vec![RunContent::Text(self.note_number(*note))],
                            }),
                        ));
                    }
                    ItemKind::Mark(PointHint::FootnoteRef { note, .. }) => {
                        let props = RunProps {
                            vert: Some(VertAlign::Superscript),
                            ..RunProps::default()
                        };
                        if let Some(name) = self.note_marks.get(note) {
                            out.push((
                                None,
                                Inline::Field(Field {
                                    instruction: format!("NOTEREF {name} \\f \\h"),
                                    props: props.clone(),
                                    result: vec![Run {
                                        props,
                                        content: vec![RunContent::Text(self.note_number(*note))],
                                    }],
                                    locked: false,
                                }),
                            ));
                            continue;
                        }
                        let index = self.footnote(*note);
                        let mark = self.repeated.contains(note).then(|| {
                            let name = format!("_RefNote{}", index + 1);
                            self.note_marks.insert(*note, name.clone());
                            (name, index as u32)
                        });
                        if let Some((name, id)) = &mark {
                            out.push((
                                None,
                                Inline::BookmarkStart {
                                    name: name.clone(),
                                    id: *id,
                                },
                            ));
                        }
                        out.push((
                            None,
                            Inline::Run(Run {
                                props,
                                content: vec![RunContent::FootnoteRef(index)],
                            }),
                        ));
                        if let Some((_, id)) = mark {
                            out.push((None, Inline::BookmarkEnd { id }));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(i) = last_tab.filter(|_| flush && !tabbed) {
                stops[i].kind = TabKind::Right;
                stops[i].pos = tw(edge - ctx.left);
            }
            if kept
                && let Some((link, Inline::Run(r))) = out[start..].last_mut()
                && let Some(tail) = untrack_end(r)
            {
                let link = link.clone();
                out.push((link, Inline::Run(tail)));
            }
            if li + 1 < lines.len() && line.end == LineEnd::Forced {
                out.push((
                    None,
                    Inline::Run(Run {
                        props: RunProps::default(),
                        content: vec![RunContent::Break(BreakKind::Line)],
                    }),
                ));
            }
        }
        // A tab stops at the paragraph's first stop past where it starts, so
        // a blank with another stop inside it is underlined spaces instead.
        let crossed: Vec<usize> = blanks
            .iter()
            .filter(|&&(_, own, start, _)| {
                stops
                    .iter()
                    .enumerate()
                    .any(|(i, t)| i != own && t.pos > start && t.pos < stops[own].pos)
            })
            .map(|b| b.1)
            .collect();
        for &(at, own, _, spaces) in &blanks {
            if crossed.contains(&own)
                && let (_, Inline::Run(r)) = &mut out[at]
            {
                r.content = vec![RunContent::Text("\u{a0}".repeat(spaces) + "\u{2060}")];
            }
        }
        let mut i = 0;
        stops.retain(|_| {
            i += 1;
            !crossed.contains(&(i - 1))
        });
        let mut out = merge(out);
        if let ([Inline::Math(m)], true) = (&mut out[..], display) {
            m.display = Some(match ctx.align.or(self.par_style(n).map(|s| s.align)) {
                Some(HAlign::Start) => Align::Start,
                Some(HAlign::End) => Align::End,
                _ => Align::Center,
            });
        }
        (out, stops)
    }

    /// Puts the bookmarks node `n`'s paragraph carries around `content`.
    pub(super) fn mark(&mut self, n: NodeId, content: &mut Vec<Inline>) {
        for name in self.bookmarks.remove(&n).unwrap_or_default() {
            self.bookmark_id += 1;
            let id = BOOKMARK_IDS + self.bookmark_id;
            content.insert(0, Inline::BookmarkStart { name, id });
            content.push(Inline::BookmarkEnd { id });
        }
    }

    /// How much narrower than its words' natural widths justification set
    /// `line` of paragraph `n`, a line Word may wrap, shared among its gaps
    /// wider than a word space: Word never sets a space narrower than its
    /// face's, so those gaps give it back or Word would wrap the line
    /// sooner than Typst.
    fn squeeze(&self, line: &crate::layout::Line, n: NodeId) -> f64 {
        if matches!(line.end, LineEnd::Forced | LineEnd::Last) {
            return 0.0;
        }
        let mut shrunk = 0.0;
        let mut gaps = 0usize;
        let mut end: Option<(f64, f64)> = None;
        for r in &line.items {
            let item = self.doc.item(*r);
            let ItemKind::Text(t) = &item.kind else {
                end = None;
                continue;
            };
            if self.doc.raised(item.node, n) {
                continue;
            }
            if t.justified {
                shrunk += t.natural - t.width;
            }
            if let Some((x, size)) = end
                && t.origin[0] - x >= GAP_EMS.1 * size.max(t.size)
            {
                gaps += 1;
            }
            end = Some((t.origin[0] + t.width, t.size));
        }
        if shrunk <= 0.0 || gaps == 0 {
            return 0.0;
        }
        shrunk / gaps as f64
    }

    /// The advance of a space in `font` at `size`, in points: the face's
    /// own where it is carried, else [`SPACE_EMS`].
    fn space_width(&self, font: Option<crate::layout::FontId>, size: f64) -> f64 {
        let data = font.and_then(|f| self.doc.fonts.get(f)?.data.as_deref());
        size * data
            .and_then(crate::font::space_advance)
            .unwrap_or(SPACE_EMS)
    }

    /// `props` sized and raised so that the underscores of a tab's leader
    /// in `font`'s family, set not bold, draw the solid rule `shape` at its
    /// thickness and height.
    fn ruled(
        &self,
        shape: &crate::layout::Shape,
        props: RunProps,
        font: crate::layout::FontId,
        baseline: f64,
    ) -> RunProps {
        let Some(face) = self.doc.fonts.get(font) else {
            return props;
        };
        let upright = self
            .doc
            .fonts
            .iter()
            .find(|f| f.family == face.family && !f.bold && f.italic == face.italic)
            .unwrap_or(face);
        let (Some((thick, middle)), Some((width, _))) = (
            upright.data.as_deref().and_then(crate::font::underscore),
            shape.stroke,
        ) else {
            return props;
        };
        let size = (2.0 * width / thick).round().max(2.0);
        let rise = baseline - (shape.rect.y0 + shape.rect.y1) / 2.0 - middle * size / 2.0;
        let position = (2.0 * rise).round() as i32;
        RunProps {
            size: Some(size as u32),
            position: (position != 0).then_some(position),
            bold: props.bold.map(|_| false),
            ..props
        }
    }

    /// The `repeat` that `node` sits in, up to `top`.
    fn leader_of(&self, node: NodeId, top: NodeId) -> Option<NodeId> {
        let mut at = Some(node);
        while let Some(m) = at {
            if matches!(self.kind(m), NodeKind::Leader) {
                return Some(m);
            }
            if m == top {
                return None;
            }
            at = self.doc.nodes[m].parent;
        }
        None
    }

    /// The tab leader Word draws leader `l`'s ink on `line` as, when the
    /// one character it repeats is one Word has.
    fn leader(&self, l: NodeId, top: NodeId, line: &crate::layout::Line) -> Option<TabLeader> {
        let mut glyphs = String::new();
        for r in &line.items {
            let item = self.doc.item(*r);
            let ItemKind::Text(t) = &item.kind else {
                continue;
            };
            if self.leader_of(item.node, top) == Some(l) {
                glyphs.push_str(&t.text);
            }
        }
        let mut chars = glyphs.chars().filter(|c| !c.is_whitespace());
        let first = chars.next()?;
        if !chars.all(|c| c == first) {
            return None;
        }
        Some(match first {
            '.' | '\u{2024}' | '\u{2026}' => TabLeader::Dot,
            '_' => TabLeader::Underscore,
            '-' | '\u{2010}' | '\u{2012}' | '\u{2013}' | '\u{2014}' | '\u{2212}' => {
                TabLeader::Hyphen
            }
            '\u{b7}' | '\u{2219}' | '\u{22c5}' => TabLeader::MiddleDot,
            _ => return None,
        })
    }

    /// The painted box in running text that holds the text of `item_node`,
    /// below `top`: a pill drawn behind it, or a box whose paint is its
    /// runs' shading and border.
    fn pill_of(&self, item_node: NodeId, top: NodeId) -> Option<NodeId> {
        let mut at = Some(item_node);
        while let Some(m) = at.filter(|&m| m != top) {
            let boxed = (*self.kind(m) == NodeKind::NoBreak
                || matches!(self.kind(m), NodeKind::Block { .. }) && self.in_line(m))
                && self.backdrops_of(m).next().is_some();
            if boxed || self.pill(m) {
                return Some(m);
            }
            at = self.doc.nodes[m].parent;
        }
        None
    }

    /// The kinds from `item_node` up to and including `top`, and the text
    /// formatting above `top` through the paragraphs that hold it: a
    /// `smallcaps` or `underline` whose content Typst splits into
    /// paragraphs, as a heading's body above a `line`, formats each
    /// paragraph. A box above `top` is not its line's: its paragraphs wrap
    /// inside it.
    pub(super) fn chain(&self, item_node: NodeId, top: NodeId) -> Vec<&'a NodeKind> {
        let mut out = Vec::new();
        let mut at = Some(item_node);
        let mut above = false;
        while let Some(n) = at {
            let kind = &self.doc.nodes[n].kind;
            let formats = matches!(
                kind,
                NodeKind::Strong
                    | NodeKind::Emph
                    | NodeKind::Underline(_)
                    | NodeKind::Strike
                    | NodeKind::Highlight { .. }
                    | NodeKind::Sub
                    | NodeKind::Super
                    | NodeKind::SmallCaps
            );
            let through = matches!(kind, NodeKind::Par { .. } | NodeKind::InlineRun { .. });
            if above && !formats && !through {
                break;
            }
            out.push(kind);
            above |= n == top;
            at = self.doc.nodes[n].parent;
        }
        out
    }

    pub(super) fn run_props(
        &mut self,
        t: &crate::layout::TextRun,
        chain: &[&NodeKind],
    ) -> RunProps {
        let face = &self.doc.fonts[t.font];
        let font = self.font(face);
        let has = |f: fn(&NodeKind) -> bool| chain.iter().any(|k| f(k));
        RunProps {
            font: Some(font),
            bold: face.bold.then_some(true),
            italic: face.italic.then_some(true),
            small_caps: face.small_caps && has(|k| matches!(k, NodeKind::SmallCaps)),
            strike: has(|k| matches!(k, NodeKind::Strike)),
            underline: chain.iter().find_map(|k| match k {
                NodeKind::Underline(style) => Some(match style {
                    LineStyle::Single => Underline::Single,
                    LineStyle::Dotted => Underline::Dotted,
                    LineStyle::Dashed => Underline::Dash,
                }),
                _ => None,
            }),
            color: (t.fill != Rgb(0, 0, 0)).then(|| hex(t.fill)),
            size: Some((t.size * 2.0).round().max(2.0) as u32),
            shade: chain.iter().find_map(|k| match k {
                NodeKind::Highlight { fill } => Some(hex(*fill)),
                _ => None,
            }),
            vert: if has(|k| matches!(k, NodeKind::Super)) {
                Some(VertAlign::Superscript)
            } else if has(|k| matches!(k, NodeKind::Sub)) {
                Some(VertAlign::Subscript)
            } else {
                None
            },
            no_proof: has(|k| matches!(k, NodeKind::RawLine)),
            lang: t.lang.clone().filter(|l| Some(l) != self.language.as_ref()),
            rtl: t.rtl,
            spacing: t
                .tracking
                .map(|pt| (pt * 20.0).round() as crate::model::Twips)
                .filter(|&tw| tw != 0),
            ..RunProps::default()
        }
    }

    /// The Word name of `face`, declared in the font table, which carries
    /// its file when Word has no face of that name and the file may be
    /// embedded.
    pub(super) fn font(&mut self, face: &crate::layout::FontFace) -> String {
        let (family, monospace) = (face.family.as_str(), face.monospace);
        let name = word_font(family, &self.alt_names);
        let data = face
            .data
            .as_ref()
            .filter(|d| name == family && crate::font::embeddable(d));
        if name == family && data.is_none() {
            self.tally.count(Code::FontNotEmbedded, family, 1);
        }
        let shown = match (&face.weights[..], data) {
            ([first, ..], Some(d)) if !crate::font::variable(d) => *first,
            _ if face.bold => 700,
            _ => 400,
        };
        for &weight in face.weights.iter().filter(|&&w| w != shown) {
            self.flattened
                .entry(family.to_string())
                .or_default()
                .entry(shown)
                .or_default()
                .insert(weight);
        }
        let decl = self.fonts.entry(name.clone()).or_insert_with(|| FontDecl {
            name: name.clone(),
            alt_name: (name != family).then(|| family.to_string()),
            family: if monospace {
                FontFamily::Modern
            } else if name.contains("Arial") || name.contains("Calibri") {
                FontFamily::Swiss
            } else {
                FontFamily::Roman
            },
            pitch_fixed: monospace,
            embedded: Default::default(),
        });
        if let Some(data) = data {
            let slot = &mut decl.embedded[face.bold as usize + 2 * face.italic as usize];
            if slot.is_none() {
                *slot = Some(data.clone());
            }
        }
        name
    }
}

/// A task item's box as a character, in text of `size`.
pub(super) fn task_box(done: bool, size: f64) -> Run {
    Run {
        props: RunProps {
            size: Some((size * 2.0).round().max(2.0) as u32),
            ..RunProps::default()
        },
        content: vec![RunContent::Text(
            if done { '\u{2612}' } else { '\u{2610}' }.into(),
        )],
    }
}

/// `props` in the colour of `shape`'s stroke, which a leader or an
/// underline drawn for the shape takes from its run's text colour.
fn inked(shape: &crate::layout::Shape, props: RunProps) -> RunProps {
    let ink = shape.stroke.map_or(Rgb(0, 0, 0), |(_, c)| c);
    RunProps {
        color: (ink != Rgb(0, 0, 0)).then(|| hex(ink)),
        ..props
    }
}

/// `props` without the underline, strike or shading that would draw across
/// a gap set in them.
fn bare(props: RunProps) -> RunProps {
    RunProps {
        underline: None,
        strike: false,
        shade: None,
        ..props
    }
}

/// A tab in `props`, bare of what would draw across its gap.
fn tab_run(props: RunProps) -> Run {
    Run {
        props: bare(props),
        content: vec![RunContent::Tab],
    }
}

/// Takes the letter spacing off the last character of `run`, which Typst
/// tracks only between characters and Word after each: the run split off
/// to carry that character untracked, if it is not all the run holds.
fn untrack_end(run: &mut Run) -> Option<Run> {
    run.props.spacing.filter(|&s| s > 0)?;
    let [RunContent::Text(t)] = &mut run.content[..] else {
        return None;
    };
    let last = t.chars().last().filter(|c| !c.is_whitespace())?;
    if t.len() == last.len_utf8() {
        run.props.spacing = None;
        return None;
    }
    t.truncate(t.len() - last.len_utf8());
    Some(Run {
        props: RunProps {
            spacing: None,
            ..run.props.clone()
        },
        content: vec![RunContent::Text(last.to_string())],
    })
}

/// Widens the whitespace `run` ends with by `by` twips of character
/// spacing: `None` when it ends with none, else the run split off to carry
/// it, if the space is not all the run holds.
fn widen_end(run: &mut Run, by: crate::model::Twips) -> Option<Option<Run>> {
    let alone = run.content.len() == 1;
    let Some(RunContent::Text(t)) = run.content.last_mut() else {
        return None;
    };
    let space = t.chars().last().filter(|c| c.is_whitespace())?;
    let spacing = Some(by + run.props.spacing.unwrap_or(0));
    if alone && t.len() == space.len_utf8() {
        run.props.spacing = spacing;
        return Some(None);
    }
    t.truncate(t.len() - space.len_utf8());
    Some(Some(Run {
        props: RunProps {
            spacing,
            ..run.props.clone()
        },
        content: vec![RunContent::Text(space.to_string())],
    }))
}
