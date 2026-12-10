//! Table columns and rows, measured from the grid's track sizes, and the
//! lines a table declares, resolved again from its element's children.

use super::geom::rgb;
use quillmark_docx::layout::{HAlign, LayoutDoc, NodeId, NodeKind, Rgb};
use std::collections::HashMap;
use typst::World;
use typst::foundations::{Content, StyleChain};
use typst::introspection::Introspector;
use typst::layout::grid::resolve::{Line, LinePosition, grid_to_cellgrid, table_to_cellgrid};
use typst::layout::{GridElem, Length, Point, Sizing};
use typst::model::TableElem;

/// A table's column sizes and gutters, its row sizes, the text size an
/// `em` resolves at, and the lines it declares between its rows and between
/// its columns.
#[derive(Clone, Default)]
pub(super) struct Tracks {
    pub(super) columns: Vec<Sizing>,
    pub(super) gutters: Vec<Sizing>,
    pub(super) rows: Vec<Sizing>,
    pub(super) size: f64,
    pub(super) hlines: Vec<Rule>,
    pub(super) vlines: Vec<Rule>,
    pub(super) overridden: Overridden,
}

/// The sides, top, right, bottom and left, each cell at its column and row
/// sets a stroke on itself over the table's, which win where it meets a
/// cell that does not.
pub(super) type Overridden = HashMap<(u32, u32), [bool; 4]>;

/// What a probe saw set a node's content apart from the edges of what holds
/// it, each relative length as its ratio and its points.
#[derive(Clone, Copy)]
pub(super) enum Extent {
    Block {
        width: Option<(f64, f64)>,
        /// The left and right inset.
        inset: (f64, f64),
        /// Where it sits in what holds it.
        align: HAlign,
    },
    Pad {
        left: (f64, f64),
        right: (f64, f64),
    },
    Columns {
        gutter: (f64, f64),
    },
}

/// The edges of the content of block, pad or columns node `id`, and the gap
/// between columns, from what holds it and what its probe saw. A block as
/// wide as its width says sits where its alignment puts it.
fn measure_extent(doc: &mut LayoutDoc, id: NodeId, extent: Extent) {
    let (left, right) = container(doc, id);
    let width = right - left;
    let of = |(ratio, abs): (f64, f64)| ratio * width + abs;
    let edges = match extent {
        Extent::Block {
            width: w,
            inset,
            align,
        } => {
            let (x0, x1) = match w {
                Some(w) => {
                    let w = of(w);
                    match align {
                        HAlign::Start => (left, left + w),
                        HAlign::Center => (left + (width - w) / 2.0, right - (width - w) / 2.0),
                        HAlign::End => (right - w, right),
                    }
                }
                _ => (left, right),
            };
            (x0 + inset.0, x1 - inset.1)
        }
        Extent::Pad { left: l, right: r } => (left + of(l), right - of(r)),
        Extent::Columns { gutter } => {
            if let NodeKind::Columns { gutter: g, .. } = &mut doc.nodes[id].kind {
                *g = of(gutter).max(0.0);
            }
            return;
        }
    };
    let apart = (edges.0 - left).abs() >= 0.01 || (edges.1 - right).abs() >= 0.01;
    match &mut doc.nodes[id].kind {
        NodeKind::Block { edges: e, .. } | NodeKind::Pad { edges: e } => {
            *e = apart.then_some(edges);
        }
        _ => {}
    }
}

/// A `hline` or `vline` as Typst resolves it: the edge between tracks it is
/// on, the tracks it runs through, and its stroke's width and paint where it
/// sets them, or `None` where it takes the line away.
#[derive(Clone)]
pub(super) struct Rule {
    pub(super) edge: u32,
    pub(super) start: u32,
    pub(super) end: Option<u32>,
    pub(super) stroke: Option<(Option<f64>, Option<Rgb>)>,
}

/// The lines `elem`, a table or grid, declares, in the order a later one
/// wins in, resolved against its cells as Typst places them. `None` where
/// `elem` is neither or Typst cannot resolve it.
pub(super) fn rules(
    elem: &Content,
    world: &dyn World,
    flow: &dyn Introspector,
) -> Option<(Vec<Rule>, Vec<Rule>, Overridden)> {
    let styles = StyleChain::new(&world.library().styles);
    let grid = super::with_engine(world, flow, |engine| {
        if let Some(t) = elem.to_packed::<TableElem>() {
            table_to_cellgrid(t, engine, styles).ok()
        } else {
            grid_to_cellgrid(elem.to_packed::<GridElem>()?, engine, styles).ok()
        }
    })?;
    let rule = |l: &Line| Rule {
        edge: (l.index + usize::from(l.position == LinePosition::After)) as u32,
        start: l.start as u32,
        end: l.end.map(|e| e.get() as u32),
        stroke: l.stroke.as_ref().map(|s| {
            (
                s.thickness.custom().map(|t| t.to_pt()),
                s.paint.as_ref().custom().map(rgb),
            )
        }),
    };
    let all = |lines: &[Vec<Line>]| lines.iter().flatten().map(rule).collect();
    let mut overridden = Overridden::new();
    if !grid.has_gutter {
        for y in 0..grid.rows.len() {
            for x in 0..grid.cols.len() {
                if let Some(cell) = grid.cell(x, y) {
                    let o = &cell.stroke_overridden;
                    overridden.insert((x as u32, y as u32), [o.top, o.right, o.bottom, o.left]);
                }
            }
        }
    }
    Some((all(&grid.hlines), all(&grid.vlines), overridden))
}

/// Gives the two cells meeting at each edge the one stroke Typst draws
/// there, so Word has no two borders to choose between: the side of the cell
/// that sets its own stroke where the other does not, else the cell after
/// the edge's, else the cell before's; and over it each declared line along
/// the edge, which takes its width or paint from the cells where it sets
/// none.
fn rule_cells(
    doc: &mut LayoutDoc,
    cells: &[NodeId],
    hlines: &[Rule],
    vlines: &[Rule],
    overridden: &Overridden,
) {
    type Side = Option<(f64, Rgb)>;
    let fold = |line: Option<(Option<f64>, Option<Rgb>)>, base: Side| -> Side {
        line.map(|(width, paint)| {
            let (w, p) = base.unwrap_or((1.0, Rgb(0, 0, 0)));
            (width.unwrap_or(w), paint.unwrap_or(p))
        })
    };
    let runs =
        |r: &Rule, from: u32, span: u32| from < r.end.unwrap_or(u32::MAX) && r.start < from + span;
    let spans: Vec<(NodeId, u32, u32, u32, u32, [Side; 4])> = cells
        .iter()
        .filter_map(|&c| match &doc.nodes[c].kind {
            NodeKind::Cell {
                col,
                row,
                colspan,
                rowspan,
                borders,
                ..
            } => Some((c, *col, *row, *colspan, *rowspan, *borders)),
            _ => None,
        })
        .collect();
    let at = |col: u32, row: u32| {
        spans
            .iter()
            .find(|&&(_, c, r, cs, rs, _)| c <= col && col < c + cs && r <= row && row < r + rs)
    };
    let set = |cell: (u32, u32), side: usize| overridden.get(&cell).is_some_and(|o| o[side]);
    // The stroke where `before`'s side `b` meets `after`'s side `a`.
    let meet = |before: Option<&(NodeId, u32, u32, u32, u32, [Side; 4])>,
                b: usize,
                after: Option<&(NodeId, u32, u32, u32, u32, [Side; 4])>,
                a: usize| {
        let side =
            |n: Option<&(NodeId, u32, u32, u32, u32, [Side; 4])>, i: usize| n.and_then(|n| n.5[i]);
        let first = |n: Option<&(NodeId, u32, u32, u32, u32, [Side; 4])>, i: usize| {
            n.is_some_and(|n| set((n.1, n.2), i))
        };
        if first(before, b) && !first(after, a) {
            side(before, b).or(side(after, a))
        } else {
            side(after, a).or(side(before, b))
        }
    };
    for &(c, col, row, colspan, rowspan, own) in &spans {
        let me = at(col, row);
        let mut sides = own;
        let above = row.checked_sub(1).and_then(|y| at(col, y));
        let below = at(col, row + rowspan);
        let before = col.checked_sub(1).and_then(|x| at(x, row));
        let after = at(col + colspan, row);
        if above.is_some() {
            sides[0] = meet(above, 2, me, 0);
        }
        if below.is_some() {
            sides[2] = meet(me, 2, below, 0);
        }
        if before.is_some() {
            sides[3] = meet(before, 1, me, 3);
        }
        if after.is_some() {
            sides[1] = meet(me, 1, after, 3);
        }
        for r in hlines.iter().filter(|r| runs(r, col, colspan)) {
            if r.edge == row {
                sides[0] = fold(r.stroke, sides[0]);
            }
            if r.edge == row + rowspan {
                sides[2] = fold(r.stroke, sides[2]);
            }
        }
        for r in vlines.iter().filter(|r| runs(r, row, rowspan)) {
            if r.edge == col {
                sides[3] = fold(r.stroke, sides[3]);
            }
            if r.edge == col + colspan {
                sides[1] = fold(r.stroke, sides[1]);
            }
        }
        if let NodeKind::Cell { borders, .. } = &mut doc.nodes[c].kind {
            *borders = sides;
        }
    }
}

/// A table's column boundaries are its cells' origins, the last one closed
/// by the column's own size: a fixed or relative width, the container's
/// edge for a fraction, or the widest content plus its inset for `auto`.
/// Its rows' tops are its cells' origins; its header rows are the rows of
/// its header cells. A column gutter widens the column before it, so the
/// cells there take it as right inset to keep their content off it. A row
/// sized at a length holds that length, the last size repeating past the
/// sizes given.
pub(super) fn measure_tables(
    doc: &mut LayoutDoc,
    origins: &HashMap<NodeId, (u32, Point)>,
    sizings: &HashMap<NodeId, Tracks>,
    extents: &HashMap<NodeId, Extent>,
) {
    for id in 0..doc.nodes.len() {
        if let Some(&extent) = extents.get(&id) {
            measure_extent(doc, id, extent);
            continue;
        }
        if !matches!(doc.nodes[id].kind, NodeKind::Table { .. }) {
            continue;
        }
        let cells = doc.cells_of(id);
        let Tracks {
            columns: sizing,
            gutters,
            rows: row_sizing,
            size,
            hlines,
            vlines,
            overridden,
        } = sizings.get(&id).cloned().unwrap_or_default();
        rule_cells(doc, &cells, &hlines, &vlines, &overridden);
        let mut starts: HashMap<u32, f64> = HashMap::new();
        let mut tops: HashMap<u32, (u32, f64)> = HashMap::new();
        let mut header = 0;
        let mut count = sizing.len() as u32;
        let mut nrows = 0;
        for &c in &cells {
            if let NodeKind::Cell {
                col,
                row,
                colspan,
                rowspan,
                header: h,
                ..
            } = doc.nodes[c].kind
            {
                count = count.max(col + colspan);
                nrows = nrows.max(row + rowspan);
                if let Some(&(page, at)) = origins.get(&c) {
                    let x = at.x.to_pt();
                    starts.entry(col).and_modify(|v| *v = v.min(x)).or_insert(x);
                    let y = at.y.to_pt();
                    tops.entry(row)
                        .and_modify(|v| {
                            if (page, y) < *v {
                                *v = (page, y)
                            }
                        })
                        .or_insert((page, y));
                }
                if h {
                    header = header.max(row + 1);
                }
            }
        }
        let (left, right) = container(doc, id);
        let last = count.saturating_sub(1);
        let last_start = starts.get(&last).copied().unwrap_or(left);
        let em = |l: Length| l.abs.to_pt() + l.em.get() * size;
        let end = match sizing.get(last as usize).or(sizing.last()) {
            Some(Sizing::Rel(r)) => last_start + r.rel.get() * (right - left) + em(r.abs),
            Some(Sizing::Fr(_)) => right,
            _ => cells
                .iter()
                .filter_map(|&c| match doc.nodes[c].kind {
                    NodeKind::Cell {
                        col,
                        colspan,
                        inset,
                        ..
                    } if col + colspan == count => Some(
                        doc.nodes[c].frames.first().map_or(last_start, |f| f.1.x1) + inset.right,
                    ),
                    _ => None,
                })
                .fold(last_start, f64::max),
        };
        let mut columns: Vec<f64> = (0..count)
            .map(|c| starts.get(&c).copied().unwrap_or(f64::NAN))
            .collect();
        columns.push(end);
        for i in (0..count as usize).rev() {
            if columns[i].is_nan() {
                columns[i] = columns[i + 1];
            }
        }
        // A first column too narrow for its ink, as a row's number set out
        // into the margin is, starts far enough left to hold it with its
        // insets: Word wraps what a cell cannot hold.
        let next = columns.get(1).copied().unwrap_or(f64::NAN);
        let start = columns.first().copied().unwrap_or(f64::NAN);
        let reach = cells
            .iter()
            .filter_map(|&c| match doc.nodes[c].kind {
                NodeKind::Cell {
                    col: 0,
                    colspan: 1,
                    inset,
                    ..
                } => {
                    let lines = doc
                        .subtree(c)
                        .into_iter()
                        .flat_map(|m| doc.nodes[m].lines.iter())
                        .map(|l| (l.x0, l.x1));
                    let (x0, x1) = lines
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (l, r)| {
                            (a.min(l), b.max(r))
                        });
                    let need = x1 - x0 + inset.left + inset.right;
                    // Word sets digits a little wider than Typst does.
                    let slack = 2.0 + 0.15 * (x1 - x0);
                    let out = x0 - inset.left;
                    (x0 < x1 && (need > next - start + 1.0 || out < start - 1.0))
                        .then(|| out.min(next - need) - slack)
                }
                _ => None,
            })
            .fold(f64::INFINITY, f64::min);
        if let Some(first) = columns.first_mut()
            && reach < *first - 0.5
        {
            *first = reach;
        }
        let content_sized: Vec<bool> = (0..count as usize)
            .map(|c| matches!(sizing.get(c).or(sizing.last()), Some(Sizing::Auto) | None))
            .collect();
        let gutter = |after: u32| match gutters.get(after as usize).or(gutters.last()) {
            Some(Sizing::Rel(r)) if r.rel.is_zero() => em(r.abs).max(0.0),
            _ => 0.0,
        };
        for &c in &cells {
            if let NodeKind::Cell {
                col,
                colspan,
                inset,
                ..
            } = &mut doc.nodes[c].kind
            {
                if *col + *colspan < count {
                    inset.right += gutter(*col + *colspan - 1);
                }
            }
        }
        let fixed: Vec<Option<f64>> = (0..nrows as usize)
            .map(|r| match row_sizing.get(r).or(row_sizing.last()) {
                Some(Sizing::Rel(l)) if l.rel.is_zero() => Some(em(l.abs)),
                _ => None,
            })
            .collect();
        let mut rows: Vec<(u32, u32, f64)> =
            tops.into_iter().map(|(r, (p, y))| (r, p, y)).collect();
        rows.sort_by_key(|r| r.0);
        // Nothing past the page's edge is drawn, and Word fails on a column
        // as wide as a large negative inset makes one.
        let page = rows.first().map_or(0, |r| r.1) as usize;
        if let Some(width) = doc.pages.get(page).map(|p| p.size[0]) {
            for x in &mut columns {
                *x = x.clamp(0.0, width);
            }
        }
        if let NodeKind::Table {
            columns: c,
            content_sized: cs,
            rows: rs,
            fixed_rows,
            header_rows,
            ..
        } = &mut doc.nodes[id].kind
        {
            *fixed_rows = fixed;
            *c = columns;
            *cs = content_sized;
            *rs = rows.into_iter().map(|(_, p, y)| (p, y)).collect();
            *header_rows = header;
        }
    }
}

/// The left and right edges content at `id` lays out in: those of the
/// nearest block or pad around it that sets its own, else the inside of the
/// cell it sits in, else its page's text area; within that, the column it
/// starts in where a `columns` between them sets it in columns.
pub(super) fn container(doc: &LayoutDoc, id: NodeId) -> (f64, f64) {
    let mut columns = None;
    let mut at = doc.nodes[id].parent;
    let edges = loop {
        let Some(p) = at else { break None };
        match doc.nodes[p].kind {
            NodeKind::Block { edges: Some(e), .. } | NodeKind::Pad { edges: Some(e) } => {
                break Some(e);
            }
            NodeKind::Columns { count, gutter } if count > 1 && columns.is_none() => {
                columns = Some((count, gutter));
            }
            NodeKind::Cell {
                col,
                colspan,
                inset,
                ..
            } => {
                let table = doc.ancestor(p, |k| matches!(k, NodeKind::Table { .. }));
                if let Some(NodeKind::Table { columns: c, .. }) = table.map(|t| &doc.nodes[t].kind)
                    && let (Some(a), Some(b)) =
                        (c.get(col as usize), c.get((col + colspan) as usize))
                {
                    break Some((a + inset.left, b - inset.right));
                }
            }
            _ => {}
        }
        at = doc.nodes[p].parent;
    };
    let (left, right) = edges.unwrap_or_else(|| {
        let page = doc.nodes[id].frames.first().map_or(0, |f| f.0) as usize;
        let p = &doc.pages[page];
        (p.setup.margins.left, p.size[0] - p.setup.margins.right)
    });
    let Some((count, gutter)) = columns else {
        return (left, right);
    };
    let width = (right - left - gutter * (count - 1) as f64) / count as f64;
    let x = doc.nodes[id].frames.first().map_or(left, |f| f.1.x0);
    let k = (0..count)
        .rev()
        .find(|&k| x >= left + k as f64 * (width + gutter) - 0.5)
        .unwrap_or(0);
    let x0 = left + k as f64 * (width + gutter);
    (x0, x0 + width)
}
