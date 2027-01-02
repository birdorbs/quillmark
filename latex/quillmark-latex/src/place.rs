//! Where the plate printed each field, read back from the engine's log.

use quillmark_core::region::RenderedRegion;

use crate::data::Placed;

/// TeX's scaled points, and its points, to the PDF's.
const SP: f32 = 72.0 / 72.27 / 65_536.0;
const PT: f32 = 72.0 / 72.27;

/// One `QM` line: an end of a field.
struct Mark {
    field: usize,
    start: bool,
    /// Between paragraphs, where the point is the edge of the field's lines
    /// rather than on a baseline.
    between: bool,
    page: usize,
    x: f32,
    y: f32,
    height: f32,
    depth: f32,
    measure: f32,
}

fn mark(line: &str) -> Option<Mark> {
    let parts: Vec<&str> = line.trim().strip_prefix("QM")?.split(',').collect();
    let [field, end, mode, page, x, y, height, depth, measure] = parts.as_slice() else {
        return None;
    };
    let sp = |s: &str| Some(s.parse::<f32>().ok()? * SP);
    let pt = |s: &str| Some(s.strip_suffix("pt")?.parse::<f32>().ok()? * PT);
    Some(Mark {
        field: field.parse().ok()?,
        start: *end == "s",
        between: *mode == "v",
        page: page.parse::<usize>().ok()?.checked_sub(1)?,
        x: sp(x)?,
        y: sp(y)?,
        height: pt(height)?,
        depth: pt(depth)?,
        measure: pt(measure)?,
    })
}

/// A region per page of each field's every placement, in page order. `heights`
/// is each page's.
pub(crate) fn regions(log: &str, placed: &[Placed], heights: &[f32]) -> Vec<RenderedRegion> {
    // Each pass prints the marks, and the last pass is the document.
    let last = log.rsplit("running TeX pass").next().unwrap_or(log);
    let mut open: Vec<Mark> = Vec::new();
    let mut found = Vec::new();
    for end in last.lines().filter_map(mark) {
        if end.start {
            open.push(end);
            continue;
        }
        let Some(at) = open.iter().rposition(|m| m.field == end.field) else {
            continue;
        };
        let start = open.remove(at);
        let Some(field) = placed.get(end.field) else {
            continue;
        };
        let top = start.y + if start.between { 0.0 } else { start.height };
        let bottom = end.y - if end.between { 0.0 } else { end.depth };
        let one_line = start.page == end.page && !end.between && (start.y - end.y).abs() < 1.0;
        for page in start.page..=end.page {
            let Some(&height) = heights.get(page) else {
                continue;
            };
            let left = start.x.min(end.x);
            let rect = [
                left,
                if page == end.page { bottom } else { 0.0 },
                if one_line {
                    end.x
                } else {
                    left + start.measure
                },
                if page == start.page { top } else { height },
            ];
            if rect[2] <= rect[0] || rect[3] <= rect[1] {
                continue;
            }
            let region = RenderedRegion::new(field.field.clone(), page, rect);
            // What of a content field is on each page is not known, only that
            // all of it is on the one page it takes.
            found.push(match field.content {
                Some(length) if start.page == end.page => region.with_span([0, length]),
                _ => region,
            });
        }
    }
    found.sort_by(|a, b| a.page.cmp(&b.page).then_with(|| a.field.cmp(&b.field)));
    found
}
