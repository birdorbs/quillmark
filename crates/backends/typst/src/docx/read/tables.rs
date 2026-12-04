//! Table columns and rows, measured from the grid's track sizes, and the
//! lines a table declares, resolved again from its element's children.

use super::geom::rgb;
use quillmark_docx::layout::{LayoutDoc, NodeId, NodeKind, Rgb};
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
) -> Option<(Vec<Rule>, Vec<Rule>)> {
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
    Some((all(&grid.hlines), all(&grid.vlines)))
}

/// Gives each cell side a declared line runs along that line's stroke, over
/// the cell's own: Typst draws an explicit line over the cells' strokes, and
/// takes a side's width or paint from the cell where the line sets none.
fn rule_cells(doc: &mut LayoutDoc, cells: &[NodeId], hlines: &[Rule], vlines: &[Rule]) {
    let apply = |side: &mut Option<(f64, Rgb)>, stroke: Option<(Option<f64>, Option<Rgb>)>| {
        *side = stroke.map(|(width, paint)| {
            let (w, p) = side.unwrap_or((1.0, Rgb(0, 0, 0)));
            (width.unwrap_or(w), paint.unwrap_or(p))
        });
    };
    let runs =
        |r: &Rule, from: u32, span: u32| from < r.end.unwrap_or(u32::MAX) && r.start < from + span;
    for &c in cells {
        let NodeKind::Cell {
            col,
            row,
            colspan,
            rowspan,
            borders,
            ..
        } = &mut doc.nodes[c].kind
        else {
            continue;
        };
        for r in hlines.iter().filter(|r| runs(r, *col, *colspan)) {
            if r.edge == *row {
                apply(&mut borders[0], r.stroke);
            }
            if r.edge == *row + *rowspan {
                apply(&mut borders[2], r.stroke);
            }
        }
        for r in vlines.iter().filter(|r| runs(r, *row, *rowspan)) {
            if r.edge == *col {
                apply(&mut borders[3], r.stroke);
            }
            if r.edge == *col + *colspan {
                apply(&mut borders[1], r.stroke);
            }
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
) {
    for id in 0..doc.nodes.len() {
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
        } = sizings.get(&id).cloned().unwrap_or_default();
        rule_cells(doc, &cells, &hlines, &vlines);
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

/// The left and right edges a table at `id` lays out in: the inside of the
/// cell it sits in, else its page's text area.
pub(super) fn container(doc: &LayoutDoc, id: NodeId) -> (f64, f64) {
    let outer = doc.nodes[id]
        .parent
        .and_then(|p| doc.ancestor(p, |k| matches!(k, NodeKind::Cell { .. })));
    if let Some(cell) = outer {
        if let NodeKind::Cell {
            col,
            colspan,
            inset,
            ..
        } = doc.nodes[cell].kind
        {
            let table = doc.ancestor(cell, |k| matches!(k, NodeKind::Table { .. }));
            if let Some(NodeKind::Table { columns, .. }) = table.map(|t| &doc.nodes[t].kind) {
                if let (Some(a), Some(b)) = (
                    columns.get(col as usize),
                    columns.get((col + colspan) as usize),
                ) {
                    return (a + inset.left, b - inset.right);
                }
            }
        }
    }
    let page = doc.nodes[id].frames.first().map_or(0, |f| f.0) as usize;
    let p = &doc.pages[page];
    (p.setup.margins.left, p.size[0] - p.setup.margins.right)
}
