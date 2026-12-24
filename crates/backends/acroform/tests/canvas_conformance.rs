//! The canvas contract (`prose/INVARIANTS.md` § "Preview"): a session returning
//! `Some` from `render_rgba` bakes every piece of page content, field values
//! included, into the pixels, and `page_size_pt` / `regions` measure from the
//! raster's own origin, the lower-left corner of the page's canvas box.

use quillmark::{Document, Engine, FileTreeNode, Quill};
use quillmark_core::session::LiveSession;
use quillmark_fixtures::pdf::BasePdf;

mod common;

const FILLED: &str = "~~~\n\
$quill: sample_form\n\
$kind: main\n\
full_name: Dwight Space\n\
comments:\n\
  - First comment line.\n\
  - Second comment line.\n\
agree: true\n\
favorite_color: green\n\
~~~\n";

fn open_markdown(markdown: &str) -> LiveSession {
    let tree = quillmark::tree_from_path(quillmark_fixtures::quills_path("sample_form"))
        .expect("load sample_form tree");
    open_tree(tree, markdown)
}

fn open_tree(tree: FileTreeNode, markdown: &str) -> LiveSession {
    let quill = Quill::from_tree(tree).expect("load quill");
    let doc = Document::parse(markdown).expect("parse markdown").document;
    Engine::new()
        .open(&quill, &doc, common::test_date())
        .expect("open session")
}

/// Every opaque non-white pixel of page 0 at 2x, and the
/// `[left, top, right, bottom)` pixel box of `field`'s region: points measured
/// up from the page's bottom, pixels down from its top.
fn ink_and_box(session: &LiveSession, field: &str) -> (Vec<(i64, i64)>, [i64; 4]) {
    let scale: f32 = 2.0;
    let (_, height_pt) = session.page_size_pt(0).expect("page 0 size");
    let (px_w, _, rgba) = session
        .render_rgba(0, scale)
        .expect("page 0 rasterizes at 2x")
        .expect("an acroform session paints page 0");
    let ink = rgba
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| px[3] == 255 && px[..3].iter().any(|&c| c < 250))
        .map(|(i, _)| ((i as u32 % px_w) as i64, (i as u32 / px_w) as i64))
        .collect();
    let [x0, y0, x1, y1] = session
        .regions()
        .into_iter()
        .find(|r| r.page == 0 && r.field == field)
        .unwrap_or_else(|| panic!("a region for {field}"))
        .rect;
    (
        ink,
        [
            (x0 * scale).floor() as i64,
            ((height_pt - y1) * scale).floor() as i64,
            (x1 * scale).ceil() as i64,
            ((height_pt - y0) * scale).ceil() as i64,
        ],
    )
}

fn inside([left, top, right, bottom]: [i64; 4], &(x, y): &(i64, i64)) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

/// A checkbox is the one widget whose `/AP` `/N` is a per-state dictionary in
/// the deliverable, and hayro reads `/N` only as a stream, so the canvas draws
/// a stamp carrying the selected state alone: the mark has to reach it.
#[test]
fn a_checked_box_puts_its_mark_on_the_canvas() {
    let marked = |agree: bool| {
        let session = open_markdown(&FILLED.replace("agree: true", &format!("agree: {agree}")));
        let (ink, agree_box) = ink_and_box(&session, "agree");
        ink.iter().filter(|px| inside(agree_box, px)).count()
    };
    let (checked, unchecked) = (marked(true), marked(false));
    assert!(
        checked > unchecked,
        "{checked} marked px checked vs {unchecked} unchecked"
    );
}

#[test]
fn every_counted_page_paints_and_an_undrawable_scale_is_refused() {
    let session = open_markdown(FILLED);
    assert!(session.page_count() > 0, "sample_form has pages");
    for page in 0..session.page_count() {
        let (width_pt, height_pt) = session
            .page_size_pt(page)
            .unwrap_or_else(|| panic!("page {page} is counted, so it has an extent"));
        for scale in [0.001, 1.0, 2.5] {
            let (w, h, rgba) = session
                .render_rgba(page, scale)
                .unwrap_or_else(|e| panic!("page {page} rasterizes at {scale}x: {e}"))
                .unwrap_or_else(|| panic!("page {page} is counted, so it paints"));
            assert_eq!(
                (w, h),
                quillmark_core::backend::raster_size(scale, width_pt, height_pt),
                "page {page} at {scale}x is the size the check counts"
            );
            assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
            assert!(rgba.chunks_exact(4).all(|px| px[3] == 255), "opaque");
        }
    }

    assert_eq!(
        session
            .render_rgba(0, f32::INFINITY)
            .expect_err("an infinite scale is not rasterizable")
            .diagnostics()[0]
            .code
            .as_deref(),
        Some("backend::invalid_raster_scale")
    );
    assert!(
        session
            .render_rgba(99, 2.0)
            .expect("a page out of range is not a refused scale")
            .is_none(),
        "an out-of-range page still answers None"
    );
}

/// A `pdfcrop`-style page box, its lower-left corner away from user-space
/// `(0, 0)`.
#[test]
fn a_translated_media_box_or_crop_box_keeps_page_geometry_on_the_ink() {
    for key in ["MediaBox", "CropBox"] {
        let base = BasePdf::letter(1).page_raw(key, " [96 133 500 700]");
        geometry_lands_on_the_ink(base.build());
    }
}

/// One text widget on an otherwise blank page, so every non-white pixel is the
/// field's drawn value, and the field's region must hold all of them.
fn geometry_lands_on_the_ink(form_pdf: Vec<u8>) {
    const FORM_YAML: &str = "\
schema: quillmark/form@0.2.0
fields:
  - name: FullName
    schema_field: full_name
    page: 0
    rect: { x: 180, y: 90, w: 200, h: 20 }
";

    let mut tree = quillmark::tree_from_path(quillmark_fixtures::quills_path("sample_form"))
        .expect("load sample_form tree");
    tree.insert("form.pdf", FileTreeNode::File { contents: form_pdf })
        .expect("replace form.pdf");
    tree.insert(
        "Form.yaml",
        FileTreeNode::File {
            contents: FORM_YAML.as_bytes().to_vec(),
        },
    )
    .expect("replace Form.yaml");

    let (ink, field_box) = ink_and_box(&open_tree(tree, FILLED), "full_name");
    assert!(!ink.is_empty(), "the field value draws ink");
    let stray = ink.iter().find(|px| !inside(field_box, px));
    assert_eq!(stray, None, "ink outside the region box {field_box:?}");
}
