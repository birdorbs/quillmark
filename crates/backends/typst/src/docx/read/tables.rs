//! Table columns and rows, measured from the grid's track sizes.

use quillmark_docx::layout::{LayoutDoc, NodeId, NodeKind};
use std::collections::HashMap;
use typst::layout::{Length, Point, Sizing};

/// A table's track sizes, and the text size an `em` resolves at.
#[derive(Clone, Default)]
pub(super) struct Tracks {
    pub columns: Vec<Sizing>,
    pub gutters: Vec<Sizing>,
    pub rows: Vec<Sizing>,
    pub size: f64,
}

/// A table's column boundaries are its cells' origins, the last one closed
/// by the column's own size: a fixed or relative width, the container's
/// edge for a fraction, or the widest content plus its inset for `auto`.
/// Its rows' tops are its cells' origins; its header rows are the rows of
/// its header cells, and a row of a fixed size is fixed. A column gutter widens the column before it, so the
/// cells there take it as right inset to keep their content off it.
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
        } = sizings.get(&id).cloned().unwrap_or_default();
        let mut starts: HashMap<u32, f64> = HashMap::new();
        let mut tops: HashMap<u32, (u32, f64)> = HashMap::new();
        let mut header = 0;
        let mut count = sizing.len() as u32;
        for &c in &cells {
            if let NodeKind::Cell {
                col,
                row,
                colspan,
                header: h,
                ..
            } = doc.nodes[c].kind
            {
                count = count.max(col + colspan);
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
        let mut rows: Vec<(u32, u32, f64)> =
            tops.into_iter().map(|(r, (p, y))| (r, p, y)).collect();
        rows.sort_by_key(|r| r.0);
        let fixed: Vec<bool> = rows
            .iter()
            .map(|&(r, ..)| {
                matches!(
                    row_sizing.get(r as usize).or(row_sizing.last()),
                    Some(Sizing::Rel(_))
                )
            })
            .collect();
        if let NodeKind::Table {
            columns: c,
            content_sized: cs,
            rows: rs,
            fixed_rows,
            header_rows,
            ..
        } = &mut doc.nodes[id].kind
        {
            *c = columns;
            *cs = content_sized;
            *rs = rows.into_iter().map(|(_, p, y)| (p, y)).collect();
            *fixed_rows = fixed;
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
