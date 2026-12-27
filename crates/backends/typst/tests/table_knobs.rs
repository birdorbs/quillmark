//! Every table knob lowers and compiles, placing a table moves no text
//! inside it, and a merged cell draws once across the slots it covers.

use quillmark_core::{
    quill::Quill,
    types::{OutputFormat, RenderOptions},
};

mod common;
use common::content;

const PLATE: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 400pt, height: 300pt, margin: 20pt)
#qm.data.at("$body", default: [])
"#;

fn quill() -> Quill {
    common::quill_with_plate(
        &common::yaml("schema:\n  document:\n    body:\n    fields: {}\n"),
        PLATE,
    )
}

fn svg(quill: &Quill, markdown: &str) -> String {
    common::body_svgs(quill, markdown).0.swap_remove(0)
}

/// Each text run's origin, its group's `matrix(1 0 0 -1 x y)`, in document
/// order.
fn origins(svg: &str) -> Vec<(f64, f64)> {
    svg.match_indices("<g transform=\"matrix(1 0 0 -1 ")
        .filter_map(|(at, m)| {
            let rest = &svg[at + m.len()..];
            let (x, rest) = rest.split_once(' ')?;
            let (y, _) = rest.split_once(')')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        })
        .collect()
}

const PLAIN: &str = "| Item | Amount |\n| --- | --- |\n| Total | 42 |";

/// [`PLAIN`] as an HTML table, its `<table>` tag carrying `attrs`.
fn html(attrs: &str) -> String {
    format!(
        "<table{attrs}>\n<thead>\n<tr><th>Item</th><th>Amount</th></tr>\n</thead>\n<tbody>\n<tr><td>Total</td><td>42</td></tr>\n</tbody>\n</table>"
    )
}

/// Each knob alone compiles and moves the table's text.
#[test]
fn every_knob_compiles_and_moves_the_table() {
    let quill = quill();
    let plain = origins(&svg(&quill, PLAIN));
    assert_eq!(origins(&svg(&quill, &html(""))), plain);
    for attrs in [
        " align=\"center\"",
        " widths=\"2 1\"",
        " align=\"center\" widths=\"2 1\"",
    ] {
        let knobs = html(attrs);
        let moved = origins(&svg(&quill, &knobs));
        assert_eq!(moved.len(), plain.len(), "{attrs}: {moved:?}");
        assert_ne!(moved, plain, "{attrs} moves the table");
    }
}

/// A cell spanning two columns draws its text once, centered across both, and
/// one spanning two rows once, between them; the covered slots draw nothing.
#[test]
fn a_merged_cell_draws_once_across_what_it_covers() {
    let quill = quill();
    let spanned = |md: &str| origins(&svg(&quill, md));
    let row = spanned(
        "<table>\n<tr><td>left</td><td>right</td></tr>\n<tr><td colspan=\"2\" align=\"center\">both</td></tr>\n</table>",
    );
    assert_eq!(row.len(), 3, "{row:?}");
    assert!(row[2].0 > row[0].0 && row[2].0 < row[1].0, "{row:?}");
    let mut column = spanned(
        "<table>\n<tr><td rowspan=\"2\" valign=\"middle\">both</td><td>top</td></tr>\n<tr><td>bottom</td></tr>\n</table>",
    );
    assert_eq!(column.len(), 3, "{column:?}");
    column.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let [both, top, bottom] = column[..] else {
        unreachable!()
    };
    assert!(
        both.0 < top.0 && top.1 < both.1 && both.1 < bottom.1,
        "{column:?}"
    );
}

/// Two `thead` rows, one cell spanning both, lower as one `table.header`,
/// which repeats on each page the table runs onto.
#[test]
fn every_head_row_repeats_with_the_header() {
    let quill = quill();
    let body: String = (0..60)
        .map(|i| format!("<tr><td>row {i}</td><td>x</td></tr>\n"))
        .collect();
    let md = format!(
        "<table>\n<thead>\n<tr><th rowspan=\"2\">first</th><th>head</th></tr>\n<tr><th>second</th></tr>\n</thead>\n{body}</table>"
    );
    let data = serde_json::json!({ "$body": content(&md) });
    let session = common::open(&quill, &data);
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::SVG))
        .expect("render");
    assert!(result.artifacts.len() > 1, "the table fits one page");
    let heads = |page: &[u8]| {
        String::from_utf8_lossy(page)
            .matches("<g transform=\"matrix(1 0 0 -1 ")
            .count()
    };
    let pages: Vec<usize> = result
        .artifacts
        .iter()
        .map(|page| heads(&page.bytes))
        .collect();
    let cells: usize = pages.iter().sum::<usize>() - 3 * pages.len();
    assert_eq!(
        cells, 120,
        "each page draws the three head cells above its body rows: {pages:?}"
    );
}
