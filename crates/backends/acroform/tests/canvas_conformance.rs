//! The canvas contract (`prose/INVARIANTS.md` § "Preview"): a session returning
//! `Some` from `render_rgba` bakes every piece of page content, field values
//! included, into the pixels, and `page_size_pt` / `regions` measure from the
//! raster's own origin, the lower-left corner of the page's canvas box.

use quillmark::{Document, Engine, FileTreeNode, OutputFormat, Quill, RenderOptions};
use quillmark_core::session::LiveSession;
use quillmark_fixtures::pdf::BasePdf;

mod common;

const FILLED: &str = "~~~yaml\n\
$quill: sample_form\n\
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
    let (ink, field_box) = ink_and_box(&open_form(form_pdf, 0), "full_name");
    assert!(!ink.is_empty(), "the field value draws ink");
    let stray = ink.iter().find(|px| !inside(field_box, px));
    assert_eq!(stray, None, "ink outside the region box {field_box:?}");
}

/// `sample_form` over `form_pdf`, its one box a text widget on `page`.
fn open_form(form_pdf: Vec<u8>, page: usize) -> LiveSession {
    let form_yaml = format!(
        "\
schema: quillmark/form@0.2.0
fields:
  - name: FullName
    schema_field: full_name
    page: {page}
    rect: {{ x: 180, y: 90, w: 200, h: 20 }}
"
    );

    let mut tree = quillmark::tree_from_path(quillmark_fixtures::quills_path("sample_form"))
        .expect("load sample_form tree");
    tree.insert("form.pdf", FileTreeNode::File { contents: form_pdf })
        .expect("replace form.pdf");
    tree.insert(
        "Form.yaml",
        FileTreeNode::File {
            contents: form_yaml.into_bytes(),
        },
    )
    .expect("replace Form.yaml");
    open_tree(tree, FILLED)
}

/// The size and RGBA bytes a PNG decodes to.
fn decoded(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .expect("a PNG");
    let mut rgba = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut rgba).expect("a frame");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width, info.height, rgba)
}

#[test]
fn a_png_render_is_the_canvas_raster_of_each_page_selected() {
    let session = open_form(BasePdf::letter(2).build(), 1);
    let ppi = 108.0;
    let png = |pages: Option<Vec<usize>>| {
        let mut opts = RenderOptions::default()
            .with_output_format(OutputFormat::PNG)
            .with_ppi(ppi);
        opts.pages = pages;
        session.render(&opts)
    };

    let whole = png(None).expect("render ok");
    assert_eq!(whole.output_format, OutputFormat::PNG);
    assert_eq!(whole.artifacts.len(), 2);
    for (page, artifact) in whole.artifacts.iter().enumerate() {
        let painted = session
            .render_rgba(page, ppi / 72.0)
            .expect("rasterizes")
            .expect("a counted page paints");
        assert!(decoded(&artifact.bytes) == painted, "page {page}");
    }
    assert_ne!(
        whole.artifacts[0].bytes, whole.artifacts[1].bytes,
        "only the second page holds the field"
    );

    let selected = png(Some(vec![1, 0, 1])).expect("render ok");
    let bytes =
        |result: &quillmark::RenderResult, page: usize| result.artifacts[page].bytes.clone();
    assert_eq!(
        [
            bytes(&selected, 0),
            bytes(&selected, 1),
            bytes(&selected, 2)
        ],
        [bytes(&whole, 1), bytes(&whole, 0), bytes(&whole, 1)]
    );

    let err = png(Some(vec![2])).expect_err("refused");
    assert_eq!(
        err.diagnostics()[0].code.as_deref(),
        Some("backend::page_index_out_of_bounds")
    );
}
