use std::collections::{BTreeMap, HashMap, HashSet};

use crate::layout::{
    BracketHint, Child, HAlign, ItemKind, ItemRef, LayoutDoc, Line, NodeId, NodeKind, Rect, Rgb,
    SideStrokes, VAlign as LayoutVAlign,
};
use crate::model::{
    Align, Block, Blocks, Borders, BreakKind, Cell, CellMargins, CellProps, FirstLine, Indent,
    Inline, Paragraph, Row, RowProps, Run, RunContent, RunProps, TabKind, TabLeader, TabStop,
    Table, TableFloat, TableProps, Twips, VAlign, VMerge,
};

use super::paragraph::{merge, style_of};
use super::space::{self, Entry, Rows, line_props};
use super::{Ctx, Lower, border_size, edge, hex, spacer, tw};
use crate::layout::LineEnd;

/// What a block paints behind the one table it holds.
#[derive(Clone, Copy)]
pub(super) struct Shading {
    block: NodeId,
    fill: Rgb,
    rect: Rect,
    sides: SideStrokes,
}

/// The height of the paragraph that closes a table cell ending in a table,
/// which Word requires and draws a line tall unless told otherwise.
pub(super) const CLOSING: Twips = 20;

/// The room past its widest line, in points, a column sized to its content
/// keeps for Word's wider setting of it, and gives no neighbour.
/// [`super::space::SPARE`], `slack`, `free`, `end_gap` and the badge and
/// frame slack each apply Word's wider setting on their own, and agree only
/// by hand.
pub(super) const SIZED_SPARE: f64 = 1.0;

/// The `layout(form: "tabbed")` hint that holds the grid `n`, through probe
/// brackets only.
pub(super) fn tabbed_hint(doc: &LayoutDoc, n: NodeId) -> Option<NodeId> {
    let mut at = doc.nodes[n].parent;
    while let Some(m) = at {
        match doc.nodes[m].kind {
            NodeKind::Hint(BracketHint::Tabbed) => return Some(m),
            NodeKind::Block { .. } | NodeKind::Align { .. } => at = doc.nodes[m].parent,
            _ => return None,
        }
    }
    None
}

impl<'a> Lower<'a> {
    /// How many twips wider each content-sized column of table `n` must be
    /// for its widest line as Word sets it, and a point more, which Word and
    /// LibreOffice need to keep a line that only just fits whole. Room the
    /// column already has past a line, such as a gutter it took in, counts
    /// against it.
    pub(super) fn slack(&self, n: NodeId) -> Vec<Twips> {
        let NodeKind::Table {
            columns,
            content_sized,
            ..
        } = self.kind(n)
        else {
            return Vec::new();
        };
        let mut out = vec![0.0f64; columns.len().saturating_sub(1)];
        for m in self.doc.cells_of(n) {
            let NodeKind::Cell {
                col,
                colspan,
                inset,
                ..
            } = *self.kind(m)
            else {
                continue;
            };
            let col = col as usize;
            if colspan != 1 || col >= out.len() || !content_sized.get(col).copied().unwrap_or(false)
            {
                continue;
            }
            for p in self.doc.subtree(m) {
                for line in &self.doc.nodes[p].lines {
                    let spare = (columns[col + 1] - inset.right - line.x1).max(0.0);
                    let need = self.excess(line) + SIZED_SPARE - spare;
                    out[col] = out[col].max(need);
                }
            }
        }
        out.into_iter()
            .map(|s| (s * 20.0).ceil() as Twips)
            .collect()
    }

    /// How many twips each column of table `n` can give a neighbour and
    /// still hold its widest line as Word sets it, and a point more: the
    /// room each line leaves on the side it is not set against. A column
    /// with a wrapped line has none.
    fn free(&self, n: NodeId) -> Vec<Twips> {
        let NodeKind::Table { columns, .. } = self.kind(n) else {
            return Vec::new();
        };
        let mut out: Vec<f64> = columns.windows(2).map(|w| w[1] - w[0]).collect();
        for m in self.doc.cells_of(n) {
            let NodeKind::Cell {
                col,
                colspan,
                inset,
                ..
            } = *self.kind(m)
            else {
                continue;
            };
            let col = col as usize;
            if colspan != 1 || col >= out.len() {
                continue;
            }
            let (left, right) = (columns[col] + inset.left, columns[col + 1] - inset.right);
            for p in self.doc.subtree(m) {
                let align = self.set_against(p, m);
                for line in &self.doc.nodes[p].lines {
                    let room = match line.end {
                        LineEnd::Soft | LineEnd::Hyphenated => 0.0,
                        _ => {
                            let (before, after) = (line.x0 - left, right - line.x1);
                            let open = match align {
                                HAlign::Start => after,
                                HAlign::Center => before + after,
                                HAlign::End => before,
                            };
                            open - self.excess(line) - SIZED_SPARE
                        }
                    };
                    out[col] = out[col].min(room.max(0.0));
                }
            }
        }
        out.into_iter()
            .map(|s| (s * 20.0).floor() as Twips)
            .collect()
    }

    /// Whether cell `m` holds one block and nothing else, which does not break.
    fn holds_whole(&self, m: NodeId) -> bool {
        matches!(self.doc.nodes[m].children[..], [Child::Node(b)]
            if matches!(self.kind(b), NodeKind::Block { breakable: false, .. }))
    }

    /// The side the lines of `p` are set against in `cell`: that of the
    /// alignment innermost around them, else the cell's, else their
    /// paragraph's.
    fn set_against(&self, p: NodeId, cell: NodeId) -> HAlign {
        let mut at = Some(p);
        while let Some(m) = at.filter(|&m| m != cell) {
            if let NodeKind::Align { h } = self.kind(m) {
                return *h;
            }
            at = self.doc.nodes[m].parent;
        }
        match self.kind(cell) {
            NodeKind::Cell { align: Some(h), .. } => *h,
            _ => self.par_style(p).map_or(HAlign::Start, |s| s.align),
        }
    }

    /// How much wider than Typst's kerned ink `line` is in the face's own
    /// advances at the size Word sets it at, with a
    /// twip for each character after the first, which covers a layout that
    /// rounds each advance up to a whole twip.
    pub(super) fn excess(&self, line: &Line) -> f64 {
        let (extra, glyphs) = line
            .items
            .iter()
            .filter_map(|r| match &self.doc.item(*r).kind {
                ItemKind::Text(t) => {
                    let scale = (self.set_size(t.size) / t.size).max(1.0);
                    Some((
                        t.natural * scale - t.width,
                        t.text.trim_end().chars().count(),
                    ))
                }
                _ => None,
            })
            .fold((0.0, 0), |(e, g), (de, dg)| (e + de, g + dg));
        extra + glyphs.saturating_sub(1) as f64 / 20.0
    }

    /// The size whose advances Word sets a run of `size` points at: its
    /// run size, in whole half points.
    pub(super) fn set_size(&self, size: f64) -> f64 {
        (size * 2.0).round().max(2.0) / 2.0
    }

    /// The paragraph-forming nodes of `cell`, in reading order.
    pub(super) fn cell_paragraphs(&self, cell: NodeId) -> Vec<NodeId> {
        self.doc
            .subtree(cell)
            .into_iter()
            .filter(|&m| self.kind(m).forms_paragraph() && !self.doc.nodes[m].lines.is_empty())
            .collect()
    }

    /// A tabbed grid as one paragraph per row: the cells' text joined by a
    /// tab each, a tab stop at each column, and the last column's text
    /// hanging at its x; `None` when a cell before the last wraps or the
    /// last holds a table. A blank cell before the last takes no tab, since a
    /// tab to it and another past it jump to the stop after the next text's
    /// wherever Word sets the text before them wider.
    pub(super) fn tabbed(&mut self, n: NodeId, ctx: &Ctx) -> Option<Vec<Entry>> {
        let NodeKind::Table { columns, .. } = self.kind(n).clone() else {
            return None;
        };
        let mut rows: BTreeMap<u32, Vec<(u32, NodeId)>> = BTreeMap::new();
        for m in self.doc.cells_of(n) {
            if let NodeKind::Cell { col, row, .. } = *self.kind(m) {
                rows.entry(row).or_default().push((col, m));
            }
        }
        for cells in rows.values_mut() {
            cells.sort();
            let (_, last) = *cells.last()?;
            for &(_, c) in &cells[..cells.len() - 1] {
                let lines: usize = self
                    .cell_paragraphs(c)
                    .iter()
                    .map(|&p| self.doc.nodes[p].lines.len())
                    .sum();
                if lines > 1 {
                    return None;
                }
            }
            if self
                .doc
                .subtree(last)
                .iter()
                .any(|&m| m != last && matches!(self.kind(m), NodeKind::Table { .. }))
            {
                return None;
            }
        }
        for m in self.doc.subtree(n) {
            for c in self.doc.nodes[m].children.clone() {
                if let Child::Item(r) = c {
                    if matches!(self.doc.item(r).kind, ItemKind::Shape(_)) {
                        self.consumed.insert(r);
                    }
                }
            }
        }
        let role = self.role_of(n);
        let slack = self.slack(n);
        let link = self.doc.nodes[n]
            .parent
            .and_then(|p| self.doc.ancestor(p, |k| self.link_target(k).is_some()))
            .and_then(|a| self.link_target(self.kind(a)));
        let mut out = Vec::new();
        for cells in rows.values() {
            let (_, last) = *cells.last().expect("a cell");
            let pars: Vec<NodeId> = cells
                .iter()
                .flat_map(|&(_, c)| self.cell_paragraphs(c))
                .collect();
            let Some(&lead) = self.cell_paragraphs(last).first().or(pars.first()) else {
                continue;
            };
            let first = pars
                .iter()
                .filter_map(|&p| self.doc.nodes[p].lines.first())
                .min_by(|a, b| a.page.cmp(&b.page).then(a.baseline.total_cmp(&b.baseline)))?
                .clone();
            let style = style_of(self.doc, lead);
            let lead_lines = self.doc.nodes[lead].lines.clone();
            let pitch = self.strides.pitch(lead, &lead_lines, style);
            let mut props = line_props(pitch, false);
            let x = |l: &Self, c: NodeId, col: u32| {
                let inset = match l.kind(c) {
                    NodeKind::Cell { inset, .. } => inset.left,
                    _ => 0.0,
                };
                let wider: Twips = slack.iter().take(col as usize).sum();
                columns.get(col as usize).copied().unwrap_or(ctx.left) + inset - ctx.left
                    + wider as f64 / 20.0
            };
            let end = style.is_some_and(|s| s.align == HAlign::End)
                || self
                    .doc
                    .ancestor(lead, |k| matches!(k, NodeKind::Align { h: HAlign::End }))
                    .is_some_and(|a| {
                        self.doc.ancestor(a, |k| matches!(k, NodeKind::Cell { .. })) == Some(last)
                    });
            let mut content = Vec::new();
            let mut tabs = Vec::new();
            let mut stop: Twips = 0;
            let mut gap_stops = Vec::new();
            let mut filled = false;
            for (i, &(col, c)) in cells.iter().enumerate() {
                let last_cell = i + 1 == cells.len();
                let blank = self
                    .cell_paragraphs(c)
                    .iter()
                    .all(|&p| self.line_text(p).trim().is_empty());
                if blank && !last_cell {
                    continue;
                }
                if filled {
                    for p in self.cell_paragraphs(c) {
                        let lines = self.doc.nodes[p].lines.clone();
                        let (runs, _) = self.runs(p, &lines, ctx, true);
                        content.extend(runs.into_iter().skip_while(is_tab));
                    }
                    continue;
                }
                if i > 0 {
                    let pos = (((x(self, c, col) * 20.0).ceil()) as Twips).max(stop + 1);
                    stop = pos;
                    tabs.push(if last_cell && end {
                        TabStop {
                            kind: TabKind::Right,
                            pos: tw(columns.last().copied().unwrap_or(0.0) - ctx.left),
                            leader: TabLeader::None,
                        }
                    } else {
                        TabStop {
                            kind: TabKind::Left,
                            pos,
                            leader: TabLeader::None,
                        }
                    });
                    content.push(Inline::Run(Run {
                        props: RunProps::default(),
                        content: vec![RunContent::Tab],
                    }));
                }
                for (j, p) in self.cell_paragraphs(c).into_iter().enumerate() {
                    if j > 0 {
                        content.push(Inline::Run(Run {
                            props: RunProps::default(),
                            content: vec![RunContent::Break(BreakKind::Line)],
                        }));
                    }
                    let lines = self.doc.nodes[p].lines.clone();
                    let (runs, stops) = self.runs(p, &lines, ctx, true);
                    content.extend(runs);
                    gap_stops.extend(stops);
                }
                if ctx.toc.is_some()
                    && !last_cell
                    && self
                        .doc
                        .subtree(c)
                        .iter()
                        .any(|&m| matches!(self.kind(m), NodeKind::TocFill))
                {
                    filled = true;
                    let end = self
                        .cell_paragraphs(last)
                        .last()
                        .and_then(|&p| self.doc.nodes[p].lines.last())
                        .map_or(first.x1, |l| l.x1);
                    tabs.push(TabStop {
                        kind: TabKind::Right,
                        pos: tw(end - ctx.left),
                        leader: TabLeader::Dot,
                    });
                }
            }
            if !end && cells.len() > 1 {
                props.indent = Some(Indent {
                    left: Some(stop),
                    right: None,
                    first: Some(FirstLine::Hanging(stop)),
                });
            }
            tabs.extend(gap_stops);
            tabs.sort_by_key(|t| t.pos);
            tabs.dedup_by_key(|t| t.pos);
            props.tabs = tabs;
            if let Some((name, next)) = role.clone() {
                props.style = Some(self.role_style(&name, next.as_deref()));
            } else if let Some(level) = ctx.toc {
                let level = level.clamp(1, 9);
                self.toc_levels.insert(level);
                props.style = Some(format!("TOC{level}"));
            }
            if let Some(target) = &link {
                content = merge(
                    content
                        .into_iter()
                        .map(|i| (matches!(i, Inline::Run(_)).then(|| target.clone()), i))
                        .collect(),
                );
            }
            let last_line = self
                .cell_paragraphs(last)
                .last()
                .and_then(|&p| self.doc.nodes[p].lines.last().cloned())
                .unwrap_or_else(|| first.clone());
            let at = self.placed(lead, ctx, style, &first, &last_line, pitch);
            out.push(Entry::Par(Paragraph { props, content }, at));
        }
        Some(out)
    }

    /// Where the highest first line box of a row's `cells` starts on `page`,
    /// which is where Word's row starts from. Lines of different pitch that
    /// share a baseline start at different heights, so the highest box is
    /// not always the one of the highest baseline.
    fn row_top(&self, cells: &[NodeId], page: u32) -> Option<f64> {
        cells
            .iter()
            .filter(|&&c| matches!(self.kind(c), NodeKind::Cell { .. }))
            .flat_map(|&c| self.doc.subtree(c))
            .filter_map(|m| {
                let lines = &self.doc.nodes[m].lines;
                let first = lines.first().filter(|l| l.page == page)?;
                let pitch = self.strides.pitch(m, lines, self.par_style(m));
                Some(first.baseline - 0.8 * pitch)
            })
            .reduce(f64::min)
    }

    /// Where the last line box or nested table of `cells`, those that end in
    /// one row, ends on `page`, past the closing paragraph of a cell that ends
    /// in a table. A nested table ends below its last line, by its own rows'
    /// bottom margins.
    fn row_text_bottom(
        &self,
        cells: &[NodeId],
        page: u32,
        closed: &HashSet<NodeId>,
    ) -> Option<f64> {
        cells
            .iter()
            .filter_map(|&c| match self.kind(c) {
                NodeKind::Cell { .. } => {
                    let text = self
                        .doc
                        .subtree(c)
                        .into_iter()
                        .filter_map(|m| {
                            if matches!(self.kind(m), NodeKind::Table { .. }) {
                                return self.table_end(m, page);
                            }
                            let lines = &self.doc.nodes[m].lines;
                            let last = lines.last().filter(|l| l.page == page)?;
                            let pitch = self.strides.pitch(m, lines, self.par_style(m));
                            Some(match self.overflow(m, lines, pitch) {
                                Some(o) => o.bottom,
                                None => last.baseline + 0.2 * pitch,
                            })
                        })
                        .reduce(f64::max);
                    // A picture on a line of its own is as tall as it is
                    // drawn, which no line of text in the cell measures.
                    let pictures = self
                        .doc
                        .subtree(c)
                        .into_iter()
                        .flat_map(|m| self.doc.nodes[m].children.iter())
                        .filter_map(|ch| match ch {
                            Child::Item(r) if r.page == page => match &self.doc.item(*r).kind {
                                ItemKind::Image { rect, flow, .. }
                                | ItemKind::Raster { rect, flow, .. } => {
                                    Some(flow.unwrap_or(*rect).y1)
                                }
                                _ => None,
                            },
                            _ => None,
                        })
                        .reduce(f64::max);
                    let text = match (text, pictures) {
                        (Some(t), Some(p)) => t.max(p),
                        (t, p) => t.or(p)?,
                    };
                    let closing = if closed.contains(&c) {
                        CLOSING as f64 / 20.0
                    } else {
                        0.0
                    };
                    Some(text + closing)
                }
                _ => None,
            })
            .reduce(f64::max)
    }

    /// Where table `n` ends on `page`: its last row's fixed height below that
    /// row's top, else the foot of its ink.
    fn table_end(&self, n: NodeId, page: u32) -> Option<f64> {
        let NodeKind::Table {
            rows, fixed_rows, ..
        } = self.kind(n)
        else {
            return None;
        };
        let last = rows.len().checked_sub(1)?;
        let fixed = match (rows[last], fixed_rows.get(last)) {
            ((p, y0), Some(&Some(height))) if p == page => Some(y0 + height),
            _ => None,
        };
        fixed.or_else(|| {
            self.doc.nodes[n]
                .frames
                .iter()
                .filter(|(p, _)| *p == page)
                .map(|(_, f)| f.y1)
                .reduce(f64::max)
        })
    }

    /// The inset of a row's `cells`, by the first of them.
    fn row_inset(&self, cells: &[NodeId]) -> (f64, f64) {
        cells
            .iter()
            .find_map(|&c| match self.kind(c) {
                NodeKind::Cell { inset, .. } => Some((inset.top, inset.bottom)),
                _ => None,
            })
            .unwrap_or((0.0, 0.0))
    }

    /// The fill, and the lines, a block paints behind table `n` and nothing
    /// else, which Word gives the table's cells, the outer ones grown to the
    /// block's edges.
    pub(super) fn shading(&self, n: NodeId) -> Option<Shading> {
        let NodeKind::Table { columns, rows, .. } = self.kind(n) else {
            return None;
        };
        let (Some(&(page, top)), Some(&x0), Some(&x1)) =
            (rows.first(), columns.first(), columns.last())
        else {
            return None;
        };
        if rows.iter().any(|&(p, _)| p != page) {
            return None;
        }
        let bottom = self.doc.nodes[n]
            .frames
            .iter()
            .map(|(_, r)| r.y1)
            .fold(top, f64::max);
        let mut at = self.doc.nodes[n].parent;
        while let Some(m) = at {
            if !matches!(
                self.kind(m),
                NodeKind::Block { .. } | NodeKind::Pad { .. } | NodeKind::Align { .. }
            ) {
                return None;
            }
            let mut nodes = 0;
            let mut found = None;
            for c in &self.doc.nodes[m].children {
                match c {
                    Child::Node(_) => nodes += 1,
                    Child::Item(r) => match &self.doc.item(*r).kind {
                        ItemKind::Shape(s)
                            if s.backdrop.is_some()
                                && (s.stroke.is_none() || s.sides.is_some())
                                && s.opacity.fill >= 1.0
                                && r.page == page
                                && s.rect.x0 <= x0 + 1.0
                                && s.rect.x1 + 1.0 >= x1
                                && s.rect.y0 <= top + 1.0
                                && s.rect.y1 + 1.0 >= bottom =>
                        {
                            found = s.fill.map(|fill| Shading {
                                block: m,
                                fill,
                                rect: s.rect,
                                sides: s.sides.unwrap_or_default(),
                            });
                        }
                        ItemKind::Shape(s) if s.edge => {}
                        ItemKind::Mark(_) => {}
                        _ => return None,
                    },
                }
            }
            if nodes != 1 {
                return None;
            }
            if found.is_some() {
                return found;
            }
            at = self.doc.nodes[m].parent;
        }
        None
    }

    /// Whether shape `r` is what a block paints that [`Self::shading`] gives
    /// a table's cells.
    pub(super) fn shades(&self, r: ItemRef) -> bool {
        let node = self.doc.item(r).node;
        let mut at = node;
        loop {
            if matches!(self.kind(at), NodeKind::Table { .. }) {
                return self.shading(at).is_some_and(|s| s.block == node);
            }
            let mut kids = self.doc.nodes[at].children.iter().filter_map(|c| match c {
                Child::Node(m) => Some(*m),
                Child::Item(_) => None,
            });
            match (kids.next(), kids.next()) {
                (Some(m), None) => at = m,
                _ => return false,
            }
        }
    }

    /// Table `n`, then the drawings in its cells when it stands in a text
    /// box or a footnote, where Word anchors none.
    pub(super) fn table(&mut self, n: NodeId, ctx: &Ctx) -> Vec<Entry> {
        let NodeKind::Table {
            mut columns,
            content_sized,
            rows: mut tops,
            fixed_rows,
            header_rows,
            ..
        } = self.kind(n).clone()
        else {
            unreachable!("a table node")
        };
        let shading = self.shading(n);
        let shade = shading.map(|s| s.fill);
        let (mut grow_left, mut grow_right) = (0.0, 0.0);
        if let Some(s) = shading {
            if let (Some(first), Some(row)) = (columns.first_mut(), tops.first_mut()) {
                grow_left = (*first - s.rect.x0).max(0.0);
                *first -= grow_left;
                row.1 = row.1.min(s.rect.y0);
            }
            if let Some(last) = columns.last_mut() {
                grow_right = (s.rect.x1 - *last).max(0.0);
                *last += grow_right;
            }
        }
        let cells = self.doc.cells_of(n);
        let mut at = HashMap::new();
        let mut covered = HashMap::new();
        let mut starting: HashMap<u32, Vec<NodeId>> = HashMap::new();
        let mut ending: HashMap<u32, Vec<NodeId>> = HashMap::new();
        for &m in &cells {
            if let NodeKind::Cell {
                row, col, rowspan, ..
            } = *self.kind(m)
            {
                at.entry((row, col)).or_insert(m);
                for r in row + 1..row + rowspan {
                    covered.entry((r, col)).or_insert(m);
                }
                starting.entry(row).or_default().push(m);
                ending.entry(row + rowspan.max(1) - 1).or_default().push(m);
            }
        }
        let none = Vec::new();
        for m in self.doc.subtree(n) {
            let owner = self.doc.ancestor(m, |k| {
                matches!(k, NodeKind::Table { .. } | NodeKind::Cell { .. })
            });
            if owner != Some(n) {
                continue;
            }
            for c in self.doc.nodes[m].children.clone() {
                if let Child::Item(r) = c {
                    if matches!(self.doc.item(r).kind, ItemKind::Shape(_)) {
                        self.consumed.insert(r);
                    }
                }
            }
        }
        let ncols = columns.len().saturating_sub(1).max(1);
        let mut grid: Vec<Twips> = if columns.len() >= 2 {
            columns
                .windows(2)
                .map(|w| tw((w[1] - w[0]).max(1.0)))
                .collect()
        } else {
            vec![tw(ctx.width.max(72.0))]
        };
        let free = self.free(n);
        let mut short: Vec<Twips> = vec![0; grid.len()];
        let mut room: Vec<Option<f64>> = vec![None; grid.len()];
        for m in self.doc.cells_of(n) {
            if let NodeKind::Cell {
                col,
                colspan: 1,
                inset,
                ..
            } = *self.kind(m)
            {
                if let Some(r) = room.get_mut(col as usize) {
                    let side = inset.left.min(inset.right).max(0.0);
                    *r = Some(r.map_or(side, |r| r.min(side)));
                }
            }
        }
        for (c, add) in self.slack(n).into_iter().enumerate() {
            if add == 0 || c >= grid.len() {
                continue;
            }
            let margin = add.min(room[c].map_or(0, |r| (r * 20.0).floor() as Twips));
            short[c] = margin;
            let add = add - margin;
            if add == 0 {
                continue;
            }
            let flexible = (c + 1..grid.len())
                .chain((0..c).rev())
                .find(|&d| !content_sized.get(d).copied().unwrap_or(false));
            match flexible {
                Some(d) => {
                    let take = add.min(free.get(d).copied().unwrap_or(0)).max(0);
                    grid[c] += take;
                    grid[d] = (grid[d] - take).max(20);
                    short[c] += add - take;
                }
                None => grid[c] += add,
            }
        }
        let nrows = cells
            .iter()
            .filter_map(|&c| match self.kind(c) {
                NodeKind::Cell { row, rowspan, .. } => Some(row + rowspan),
                _ => None,
            })
            .max()
            .unwrap_or(0) as usize;
        if nrows == 0 {
            return Vec::new();
        }
        let closing_stroke = cells
            .iter()
            .filter_map(|&m| match self.kind(m) {
                NodeKind::Cell {
                    row,
                    rowspan,
                    borders,
                    ..
                } if (*row + (*rowspan).max(1)) as usize == nrows => borders[2].map(|(w, ..)| w),
                _ => None,
            })
            .fold(0.0, f64::max);
        let column_of = |x: f64| ctx.columns.map_or(0, |set| set.of(x));
        let last_frame = self.doc.nodes[n].frames.last().map(|&(p, f)| {
            let bottom = match ctx.columns {
                Some(_) => {
                    let on = |m: NodeId| {
                        self.doc.nodes[m]
                            .frames
                            .iter()
                            .find(|(q, _)| *q == p)
                            .map(|(_, r)| *r)
                    };
                    let last = cells
                        .iter()
                        .filter_map(|&m| on(m).map(|r| (m, r)))
                        .max_by_key(|&(m, _)| match self.kind(m) {
                            NodeKind::Cell { row, .. } => *row,
                            _ => 0,
                        })
                        .map(|(_, r)| column_of(r.x0));
                    cells
                        .iter()
                        .filter_map(|&m| on(m))
                        .filter(|r| Some(column_of(r.x0)) == last)
                        .map(|r| r.y1)
                        .reduce(f64::max)
                        .unwrap_or(f.y1)
                }
                None => f.y1,
            };
            let bottom = shading.map_or(bottom, |s| bottom.max(s.rect.y1));
            (p, bottom - closing_stroke / 2.0)
        });
        let rule = |w: f64| border_size(w).map_or(0.0, |s| s as f64 / 8.0);
        let top_rules: Vec<f64> = (0..nrows)
            .map(|r| {
                starting
                    .get(&(r as u32))
                    .unwrap_or(&none)
                    .iter()
                    .filter_map(|&m| match self.kind(m) {
                        NodeKind::Cell { borders, .. } => borders[0].map(|(w, ..)| rule(w)),
                        _ => None,
                    })
                    .fold(0.0, f64::max)
            })
            .collect();
        let bottom_rules: Vec<f64> = (0..nrows)
            .map(|r| {
                ending
                    .get(&(r as u32))
                    .unwrap_or(&none)
                    .iter()
                    .filter_map(|&m| match self.kind(m) {
                        NodeKind::Cell { borders, .. } => borders[2].map(|(w, ..)| rule(w)),
                        _ => None,
                    })
                    .fold(0.0, f64::max)
            })
            .collect();
        let flowing = self.in_body()
            && self.floats(n, ctx).is_none()
            && self.doc.nodes[n]
                .parent
                .and_then(|p| {
                    self.doc.ancestor(p, |k| {
                        matches!(
                            k,
                            NodeKind::Artifact { .. }
                                | NodeKind::Place { .. }
                                | NodeKind::Table { .. }
                                | NodeKind::Cell { .. }
                        )
                    })
                })
                .is_none();
        let row_top = |l: &Self, cells: &[NodeId], page: u32| {
            let line = l.row_top(cells, page)?;
            let margin = l.doc.pages[page as usize].setup.margins.top;
            Some(if flowing { line.max(margin) } else { line })
        };
        let mut top = None;
        let mut end = None;
        let mut opens = false;
        let mut drawings = Vec::new();
        let mut closed = HashSet::new();
        let mut rows = Vec::new();
        for r in 0..nrows {
            let bounds = tops.get(r).and_then(|&(page, y0)| {
                let y1 = match tops.get(r + 1) {
                    Some(&(q, y1)) => (q == page).then_some(y1),
                    None => match fixed_rows.get(r) {
                        Some(&Some(height)) => Some(y0 + height),
                        _ => last_frame.and_then(|(q, y1)| (q == page).then_some(y1)),
                    },
                }?;
                Some((page, y0, y1))
            });
            let (rule_top, rule_bottom) = (
                r.checked_sub(1)
                    .map_or(top_rules[r], |q| top_rules[r].max(bottom_rules[q])),
                top_rules
                    .get(r + 1)
                    .map(|&t| t.max(bottom_rules[r]))
                    .unwrap_or_else(|| rule(closing_stroke)),
            );
            let bounds =
                bounds.map(|(page, y0, y1)| (page, y0 + rule_top / 2.0, y1 - rule_bottom / 2.0));
            let starts = starting.get(&(r as u32)).unwrap_or(&none);
            let ends = ending.get(&(r as u32)).unwrap_or(&none);
            let (inset_top, inset_bottom) = self.row_inset(starts);
            let first_line = tops
                .get(r)
                .and_then(|&(page, _)| row_top(self, starts, page));
            let margin_top = match (bounds, first_line) {
                (Some((_, y0, _)), Some(line)) => (line - y0).max(0.0),
                (Some(_), None) => 0.0,
                _ => inset_top,
            };
            if r == 0 {
                top = tops.first().map(|&(page, y)| {
                    let inner = first_line.map_or(y + rule_top / 2.0, |line| line - margin_top);
                    (page, inner - rule_top)
                });
            }
            let mut row_cells = Vec::new();
            let mut lifts = Vec::new();
            let mut c = 0;
            while c < ncols {
                let here = at.get(&(r as u32, c as u32)).copied();
                let covering = covered.get(&(r as u32, c as u32)).copied();
                let Some(m) = here.or(covering) else {
                    lifts.push(0.0);
                    row_cells.push(Cell {
                        props: CellProps {
                            width: grid.get(c).copied(),
                            span: 1,
                            fill: shade.map(hex),
                            ..CellProps::default()
                        },
                        body: Blocks::default(),
                    });
                    c += 1;
                    continue;
                };
                let NodeKind::Cell {
                    colspan,
                    rowspan,
                    fill,
                    mut inset,
                    mut borders,
                    valign,
                    ..
                } = self.kind(m).clone()
                else {
                    unreachable!()
                };
                let span = colspan.max(1).min((ncols - c) as u32);
                if let Some(s) = shading {
                    let last = c + span as usize == ncols;
                    let outer = [r == 0, last, r + rowspan.max(1) as usize >= nrows, c == 0];
                    for (side, edge) in outer.into_iter().enumerate() {
                        if edge && borders[side].is_none() {
                            borders[side] = s.sides[side];
                        }
                    }
                    if c == 0 {
                        inset.left += grow_left;
                    }
                    if last {
                        inset.right += grow_right;
                    }
                }
                let (body, merge, lifted) = if here.is_some() {
                    let shift = match (ctx.columns, self.doc.nodes[m].frames.first()) {
                        (Some(set), Some((_, r))) => {
                            let from = columns.first().map_or(0, |&x| column_of(x));
                            column_of(r.x0).saturating_sub(from) as f64 * (set.width + set.gutter)
                        }
                        _ => 0.0,
                    };
                    let inner = Ctx {
                        left: columns.get(c).copied().unwrap_or(ctx.left) + inset.left + shift,
                        width: grid.iter().skip(c).take(span as usize).sum::<i32>() as f64 / 20.0
                            - inset.left
                            - inset.right,
                        page_number: ctx.page_number,
                        ..Ctx::default()
                    };
                    let top = self
                        .doc
                        .subtree(m)
                        .into_iter()
                        .find_map(|d| self.doc.nodes[d].lines.first().map(|l| l.page))
                        .or_else(|| {
                            let pictured = self.doc.subtree(m).into_iter().any(|d| {
                                self.doc.nodes[d].children.iter().any(|c| {
                                    matches!(c, Child::Item(r) if matches!(
                                        self.doc.item(*r).kind,
                                        ItemKind::Image { .. } | ItemKind::Raster { .. }
                                    ))
                                })
                            });
                            pictured
                                .then(|| self.doc.nodes[m].frames.first().map(|f| f.0))
                                .flatten()
                        })
                        .and_then(|page| Some((page, row_top(self, starts, page)?)));
                    let cell = self.in_body().then_some(inner.left);
                    let (mut blocks, left, lifted) =
                        space::nested(self.children(m, &inner), top, cell, margin_top);
                    drawings.extend(left);
                    if matches!(blocks.last(), Some(Block::Table(_))) {
                        blocks.push(Block::Paragraph(spacer(CLOSING)));
                        closed.insert(m);
                    }
                    if blocks.is_empty() {
                        blocks.push(Block::Paragraph(spacer(CLOSING)));
                    }
                    let header = (r as u32) < header_rows;
                    for b in &mut blocks {
                        match b {
                            Block::Paragraph(p) => p.props.keep_next = Some(header),
                            Block::Table(t) => loosen(t),
                            _ => {}
                        }
                    }
                    opens |=
                        r == 0 && c == 0 && matches!(blocks.first(), Some(Block::Paragraph(_)));
                    (
                        Blocks::from_blocks(blocks),
                        (rowspan > 1).then_some(VMerge::Restart),
                        lifted,
                    )
                } else {
                    (
                        Blocks::from_paragraphs(vec![spacer(CLOSING)]),
                        Some(VMerge::Continue),
                        0.0,
                    )
                };
                let [t, rt, b, l] = borders;
                lifts.push(lifted);
                let (mut left, mut right) = (tw(inset.left), tw(inset.right));
                if let Some(&need) = short.get(c).filter(|&&n| n > 0 && span == 1) {
                    let align = body
                        .blocks
                        .iter()
                        .find_map(|b| match b {
                            Block::Paragraph(p) => Some(p.props.align),
                            _ => None,
                        })
                        .unwrap_or(body.last.props.align);
                    let (from_left, from_right) = match align {
                        Some(Align::End) => (need, 0),
                        Some(Align::Center) => (need / 2 + need % 2, need / 2 + need % 2),
                        _ => (0, need),
                    };
                    left = (left - from_left).max(0);
                    right = (right - from_right).max(0);
                }
                row_cells.push(Cell {
                    props: CellProps {
                        width: Some(grid.iter().skip(c).take(span as usize).sum()),
                        span,
                        merge,
                        borders: Some(Borders {
                            top: edge(t),
                            left: edge(l),
                            bottom: edge(b),
                            right: edge(rt),
                            inside_h: None,
                            inside_v: None,
                        }),
                        fill: fill.or(shade).map(hex),
                        no_wrap: span == 1
                            && content_sized.get(c).copied().unwrap_or(false)
                            && !self.doc.subtree(m).into_iter().any(|p| {
                                self.doc.nodes[p]
                                    .lines
                                    .iter()
                                    .any(|l| matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated))
                            }),
                        margins: Some(CellMargins {
                            top: tw(margin_top),
                            left,
                            bottom: tw(inset.bottom),
                            right,
                        }),
                        valign: match valign {
                            Some(LayoutVAlign::Horizon) => Some(VAlign::Center),
                            Some(LayoutVAlign::Bottom) => Some(VAlign::Bottom),
                            _ => None,
                        },
                    },
                    body,
                });
                c += span as usize;
            }
            let page = tops.get(r).map(|&(page, _)| page);
            let text_bottom = page.and_then(|page| self.row_text_bottom(ends, page, &closed));
            let raw_line = tops
                .get(r)
                .and_then(|&(page, _)| self.row_top(starts, page));
            let above = match (bounds, raw_line) {
                (Some((_, y0, _)), Some(line)) => (y0 - line).max(0.0),
                _ => 0.0,
            };
            let margin_bottom = match (bounds, text_bottom) {
                (Some((_, _, y1)), Some(text)) => (y1 - text - above).max(0.0),
                (Some(_), None) => 0.0,
                _ => inset_bottom,
            };
            share_margins(&mut row_cells, &lifts, margin_top, margin_bottom);
            row_cells.iter_mut().for_each(absorb_pull);
            if r + 1 == nrows {
                end = last_frame.map(|(p, y1)| {
                    let bottom = self
                        .row_text_bottom(ends, p, &closed)
                        .map_or(y1 + rule_bottom / 2.0, |text| {
                            text + margin_bottom + rule_bottom
                        });
                    (p, bottom)
                });
            }
            let height =
                bounds.map(|(_, y0, y1)| tw((y1 - y0 - margin_top - margin_bottom).max(0.0)));
            let in_row: Vec<(NodeId, bool)> = cells
                .iter()
                .filter_map(|&m| match *self.kind(m) {
                    NodeKind::Cell {
                        row,
                        rowspan,
                        breakable,
                        ..
                    } if (row as usize..(row + rowspan.max(1)) as usize).contains(&r) => {
                        Some((m, breakable))
                    }
                    _ => None,
                })
                .collect();
            let mut filled = in_row
                .iter()
                .filter(|(m, _)| !self.doc.nodes[*m].children.is_empty())
                .peekable();
            let unbreakable = in_row.iter().any(|&(_, breakable)| !breakable)
                || filled.peek().is_some() && filled.all(|&(m, _)| self.holds_whole(m));
            // A short row holding a table whose rows are kept whole is kept
            // whole too: Word splits the outer row around the inner one and
            // parts a heading from the rule beside it. A tall one, as a page
            // laid out in a table is, still breaks where Word needs it to.
            let short = bounds.is_some_and(|(page, y0, y1)| {
                self.doc
                    .pages
                    .get(page as usize)
                    .is_some_and(|p| y1 - y0 < p.size[1] / 4.0)
            });
            let nested_whole = short && row_cells.iter().any(|c| {
                c.body.blocks.iter().any(|b| {
                    matches!(b, Block::Table(t) if !t.rows.is_empty() && t.rows.iter().all(|r| r.props.cant_split))
                })
            });
            rows.push(Row {
                props: RowProps {
                    cant_split: unbreakable || nested_whole || (r as u32) < header_rows,
                    header: (r as u32) < header_rows,
                    min_height: height,
                },
                cells: row_cells,
            });
        }
        let width: Twips = grid.iter().sum();
        let float = self.floats(n, ctx).map(|(page, y)| {
            let setup = self.doc.pages[page as usize].setup;
            let x = columns.first().map_or(0, |x| tw(x - setup.margins.left));
            let text = tw(self.right_edge(ctx, page) - setup.margins.left);
            TableFloat {
                x,
                y: tw(y - setup.margins.top),
                left: x.max(0),
                right: (text - x - width).max(0),
                bottom: 0,
            }
        });
        let table = Table {
            props: TableProps {
                style: None,
                width: Some(width),
                indent: match float {
                    Some(_) => None,
                    None => columns.first().map(|x| tw(x - ctx.left)),
                },
                borders: None,
                fixed: true,
                cell_margins: None,
                float,
            },
            grid,
            rows,
        };
        let mut out = vec![Entry::Table(table, Rows { top, opens, end })];
        out.extend(
            drawings
                .into_iter()
                .map(|(page, d)| Entry::Drawing(page, d)),
        );
        out
    }

    /// The page and top of table `n` where it stands in the body's flow and
    /// Typst sets its first row above the first page's text area, as a block
    /// pulled up into the top margin: Word gives a block in the flow no
    /// negative space above it, so the table floats where Typst set it.
    fn floats(&self, n: NodeId, ctx: &Ctx) -> Option<(u32, f64)> {
        let NodeKind::Table { rows, .. } = self.kind(n) else {
            return None;
        };
        let &(page, top) = rows.first()?;
        let margin = self.doc.pages.first()?.setup.margins.top;
        let nested = self.doc.nodes[n].parent.and_then(|p| {
            self.doc.ancestor(p, |k| {
                matches!(
                    k,
                    NodeKind::Table { .. }
                        | NodeKind::Cell { .. }
                        | NodeKind::Place { .. }
                        | NodeKind::Artifact { .. }
                        | NodeKind::Footnote
                )
            })
        });
        (page == 0 && top < margin - 0.5 && nested.is_none() && self.in_body() && ctx.toc.is_none())
            .then_some((page, top))
    }
}

/// Takes into `cell`'s left margin the negative indent of the tables it
/// holds alone: Word sets a nested table no further left than its cell's
/// text, so a table Typst pulls into the cell's inset would start an inset
/// late and lose that much of its width.
fn absorb_pull(cell: &mut Cell) {
    let Some(m) = &mut cell.props.margins else {
        return;
    };
    let body = &mut cell.body;
    let alone = body.last.content.is_empty()
        && body.blocks.iter().all(|b| match b {
            Block::Table(_) => true,
            Block::Paragraph(p) => p.content.is_empty(),
            _ => false,
        });
    let pull = body
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Table(t) => Some(t.props.indent.unwrap_or(0)),
            _ => None,
        })
        .min();
    let Some(shift) = pull.filter(|&p| alone && p < 0).map(|p| (-p).min(m.left)) else {
        return;
    };
    m.left -= shift;
    for b in &mut body.blocks {
        if let Block::Table(t) = b {
            t.props.indent = Some(t.props.indent.unwrap_or(0) + shift);
        }
    }
}

/// Sets one top and one bottom margin on a row's `cells`, since Word takes
/// the largest of a row's cell margins for every cell in it. Each cell's
/// first paragraph rose `lifts` into the `top` margin, the most of them is
/// taken from the row's, and a cell that rose less makes it up as space
/// before; a frame around a cell's last paragraph takes its bottom edge
/// from the `bottom` margin the same way, and a cell that needs more makes
/// it up as space after.
fn share_margins(cells: &mut [Cell], lifts: &[f64], top: f64, bottom: f64) {
    let lift = lifts.iter().copied().fold(0.0, f64::max).min(top);
    let needs: Vec<f64> = cells
        .iter()
        .map(|c| (bottom - c.body.last.props.frame.as_ref().map_or(0.0, |f| f.edge(2))).max(0.0))
        .collect();
    let floor = needs.iter().copied().fold(bottom, f64::min);
    for ((cell, &lifted), &need) in cells.iter_mut().zip(lifts).zip(&needs) {
        if let Some(m) = &mut cell.props.margins {
            m.top = tw(top - lift);
            m.bottom = tw(floor);
        }
        if cell.props.merge == Some(VMerge::Continue) {
            continue;
        }
        let first = match cell.body.blocks.first_mut() {
            Some(Block::Paragraph(p)) => Some(p),
            Some(_) => None,
            None => Some(&mut cell.body.last),
        };
        if let Some(p) = first.filter(|_| lift - lifted >= 0.05) {
            let s = p.props.spacing.get_or_insert_with(Default::default);
            s.before = Some(s.before.unwrap_or(0) + tw(lift - lifted));
        }
        if need - floor >= 0.05 {
            let s = cell
                .body
                .last
                .props
                .spacing
                .get_or_insert_with(Default::default);
            s.after = Some(s.after.unwrap_or(0) + tw(need - floor));
        }
    }
}

/// Keeps no paragraph of a table set in a cell with the next. Word then
/// holds the row around the table whole, and moved a page's whole body,
/// set in one such row, to the next page.
fn loosen(t: &mut Table) {
    for row in &mut t.rows {
        for cell in &mut row.cells {
            for b in &mut cell.body.blocks {
                match b {
                    Block::Paragraph(p) => p.props.keep_next = Some(false),
                    Block::Table(t) => loosen(t),
                    _ => {}
                }
            }
            cell.body.last.props.keep_next = Some(false);
        }
    }
}

fn is_tab(inline: &Inline) -> bool {
    matches!(inline, Inline::Run(r) if r.content == [RunContent::Tab])
}
