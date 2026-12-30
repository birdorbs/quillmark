//! End-to-end acceptance for the `sample_form` fixture: render through the full
//! engine, reparse with lopdf, assert the filled AcroForm: a value lands in
//! `/V`, which a synthesizing viewer renders from.

use lopdf::Document as PdfDoc;
use quillmark::{Document, Engine, OutputFormat, RenderOptions};

// `headline` is one line of text, `bio` lines of it.
const FILLED: &str = "~~~yaml\n\
$quill: sample_form\n\
full_name: Dwight Space\n\
comments:\n\
  - First comment line.\n\
  - Second comment line.\n\
agree: true\n\
favorite_color: green\n\
headline: The headline\n\
bio: A bold claim and emphasis.\n\
~~~\n";

fn quill() -> quillmark::Quill {
    quillmark::quill_from_path(quillmark_fixtures::quills_path("sample_form"))
        .expect("load sample_form quill")
}

fn open_session(markdown: &str) -> quillmark::LiveSession {
    let doc = Document::parse(markdown).expect("parse markdown").document;
    Engine::new()
        .open(&quill(), &doc, common::test_date())
        .expect("open ok")
}

/// The rendered PDF and its AcroForm dict.
fn acroform(result: &quillmark::RenderResult) -> (PdfDoc, lopdf::Dictionary) {
    let doc =
        PdfDoc::load_mem(&result.artifacts[0].bytes).expect("lopdf reparse: structurally valid");
    let af = quillmark_fixtures::acroform::acroform(&doc).clone();
    (doc, af)
}

fn pdf() -> RenderOptions {
    RenderOptions::default().with_output_format(OutputFormat::PDF)
}

fn render(markdown: &str) -> (PdfDoc, lopdf::Dictionary) {
    acroform(&open_session(markdown).render(&pdf()).expect("render ok"))
}

mod common;
use common::decode_pdf_text;
use quillmark_fixtures::acroform::widget;

#[test]
fn fixture_renders_structurally_valid_filled_pdf() {
    let (doc, af) = render(FILLED);
    let af = &af;
    assert!(af.get(b"NeedAppearances").unwrap().as_bool().unwrap());
    assert_eq!(af.get(b"SigFlags").unwrap().as_i64().unwrap(), 1);
    assert_eq!(af.get(b"Fields").unwrap().as_array().unwrap().len(), 10);

    // The Form.yaml field carries no `tooltip`, so `/TU` is inherited from the
    // schema field's `description`.
    let full = widget(&doc, af, "FullName");
    assert_eq!(full.get(b"V").unwrap().as_str().unwrap(), b"Dwight Space");
    assert_eq!(
        full.get(b"TU").unwrap().as_str().unwrap(),
        b"Full legal name of the new hire. Binds the FullName text field."
    );

    let comments = widget(&doc, af, "Comments");
    assert_eq!(
        decode_pdf_text(comments.get(b"V").unwrap().as_str().unwrap()),
        "First comment line.\nSecond comment line."
    );

    let color = widget(&doc, af, "FavoriteColor");
    assert_eq!(color.get(b"V").unwrap().as_str().unwrap(), b"green");

    // A text field crosses the seam as canonical content JSON and lowers to
    // `Content.text` for the widget `/V`; the Adobe-only `/RV` is never written.
    for (name, text) in [
        ("Headline", "The headline"),
        ("Bio", "A bold claim and emphasis."),
    ] {
        let w = widget(&doc, af, name);
        assert_eq!(
            decode_pdf_text(w.get(b"V").unwrap().as_str().unwrap()),
            text
        );
        assert!(w.get(b"RV").is_err(), "{name} carries no /RV");
    }

    let info = doc
        .get_object(doc.trailer.get(b"Info").unwrap().as_reference().unwrap())
        .unwrap()
        .as_dict()
        .unwrap();
    let producer = info.get(b"Producer").unwrap().as_str().unwrap();
    assert!(
        producer.starts_with(b"Quillmark "),
        "producer = {:?}",
        String::from_utf8_lossy(producer)
    );
}

#[test]
fn unbound_widgets_stamp_their_declared_kind_and_take_no_value() {
    let (doc, af) = render(FILLED);
    let af = &af;

    for (name, ft) in [
        ("SignerInitials", &b"Tx"[..]),
        ("SignerConfirms", &b"Btn"[..]),
        ("SignerRole", &b"Ch"[..]),
        ("Signature", &b"Sig"[..]),
    ] {
        assert_eq!(
            widget(&doc, af, name)
                .get(b"FT")
                .unwrap()
                .as_name()
                .unwrap(),
            ft,
            "{name}"
        );
    }

    let opts: Vec<String> = widget(&doc, af, "SignerRole")
        .get(b"Opt")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|o| decode_pdf_text(o.as_str().unwrap()))
        .collect();
    assert_eq!(opts, ["witness", "notary", "guardian"]);

    // No `schema_field`, so the document's own `agree: true` cannot reach these.
    assert!(widget(&doc, af, "SignerInitials").get(b"V").is_err());
    assert!(widget(&doc, af, "SignerRole").get(b"V").is_err());
    assert_eq!(
        widget(&doc, af, "SignerConfirms")
            .get(b"V")
            .unwrap()
            .as_name()
            .unwrap(),
        b"Off"
    );
}

/// A non-ASCII value round-trips through `/V`; an unchecked box and an absent
/// array render blank.
#[test]
fn a_non_ascii_value_round_trips_and_unset_fields_render_blank() {
    let md = "~~~yaml\n\
$quill: sample_form\n\
full_name: \"Café — Señor 'Ünïcøde'\"\n\
agree: false\n\
favorite_color: red\n\
~~~\n";
    let (doc, af) = render(md);
    let af = &af;

    let full = widget(&doc, af, "FullName");
    assert_eq!(
        decode_pdf_text(full.get(b"V").unwrap().as_str().unwrap()),
        "Café — Señor 'Ünïcøde'"
    );

    let agree = widget(&doc, af, "Agree");
    assert_eq!(agree.get(b"V").unwrap().as_name().unwrap(), b"Off");
    assert_eq!(agree.get(b"AS").unwrap().as_name().unwrap(), b"Off");

    let comments = widget(&doc, af, "Comments");
    assert!(comments.get(b"V").is_err(), "absent array → no /V");
}

#[test]
fn apply_rebinds_values_and_reports_dirty_pages() {
    let doc = Document::parse(FILLED).expect("parse markdown").document;
    let mut session = open_session(FILLED);

    let cs = session.update(&doc).expect("update");
    assert_eq!(cs.page_count, session.page_count());
    assert!(cs.dirty_pages.is_empty(), "dirty: {:?}", cs.dirty_pages);

    let doc2 = Document::parse(&FILLED.replace("Dwight Space", "Jim Helvetica"))
        .expect("parse markdown")
        .document;
    let cs = session.update(&doc2).expect("update");
    assert_eq!(cs.dirty_pages, vec![0]);

    let (doc, af) = acroform(&session.render(&pdf()).expect("render ok"));
    let name = widget(&doc, &af, "FullName");
    assert_eq!(
        decode_pdf_text(name.get(b"V").unwrap().as_str().unwrap()),
        "Jim Helvetica"
    );
}

#[test]
fn a_value_the_form_font_cannot_draw_warns_at_its_field_until_it_can() {
    let md = |name: &str, comment: &str| {
        FILLED
            .replace("Dwight Space", name)
            .replace("Second comment line.", comment)
    };
    let unencodable = |session: &quillmark::LiveSession| -> Vec<(String, String)> {
        session
            .warnings()
            .iter()
            .filter(|d| d.code.as_deref() == Some("acroform::unencodable_text"))
            .map(|d| (d.path.clone().unwrap_or_default(), d.message.clone()))
            .collect()
    };

    let mut session = open_session(&md("Łukasz Nguyễn", "Arrow → here"));
    let warned = unencodable(&session);
    assert_eq!(
        warned
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["document.full_name", "document.comments"]
    );
    assert!(warned[0].1.starts_with("2 character(s)"), "{}", warned[0].1);

    let doc = Document::parse(&md("Café Señor", "Second comment line."))
        .expect("parse markdown")
        .document;
    session.update(&doc).expect("update");
    assert!(
        unencodable(&session).is_empty(),
        "WinAnsi draws every character"
    );
}

#[test]
fn a_value_cut_off_or_too_small_to_read_warns_at_its_field_until_it_fits() {
    let overflowing = |markdown: &str| -> Vec<String> {
        open_session(markdown)
            .warnings()
            .iter()
            .filter(|d| d.code.as_deref() == Some("acroform::text_overflow"))
            .map(|d| d.path.clone().unwrap_or_default())
            .collect()
    };
    let named =
        |repeats: usize| FILLED.replace("Dwight Space", "Sample name ".repeat(repeats).trim());

    assert_eq!(overflowing(&named(40)), ["document.full_name"], "cut off");
    assert_eq!(
        overflowing(&named(11)),
        ["document.full_name"],
        "shrunk below 6 pt"
    );
    assert!(
        overflowing(&named(5)).is_empty(),
        "shrunk to a readable size"
    );
    assert!(overflowing(FILLED).is_empty(), "the name fits its box");
}

#[test]
fn a_form_renders_whole_as_pdf_and_by_page_as_png() {
    let engine = Engine::new();
    assert_eq!(
        engine.supported_formats(&quill()).unwrap(),
        [OutputFormat::PDF, OutputFormat::PNG]
    );
    let mut first_page = pdf();
    first_page.pages = Some(vec![0]);
    let err = open_session(FILLED)
        .render(&first_page)
        .expect_err("refused");
    assert_eq!(
        err.diagnostics()[0].code.as_deref(),
        Some("backend::page_selection_not_supported")
    );
}

fn png(ppi: f32) -> RenderOptions {
    RenderOptions::default()
        .with_output_format(OutputFormat::PNG)
        .with_ppi(ppi)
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
fn a_png_page_is_the_raster_the_canvas_paints() {
    let session = open_session(FILLED);
    let ppi = 108.0;
    let result = session.render(&png(ppi)).expect("render ok");
    assert_eq!(result.output_format, OutputFormat::PNG);
    assert_eq!(result.artifacts.len(), session.page_count());
    for (page, artifact) in result.artifacts.iter().enumerate() {
        assert_eq!(artifact.output_format, OutputFormat::PNG);
        let painted = session
            .render_rgba(page, ppi / 72.0)
            .expect("rasterizes")
            .expect("a counted page paints");
        assert!(decoded(&artifact.bytes) == painted, "page {page}");
    }
}

#[test]
fn a_png_render_covers_the_pages_selected_and_refuses_one_out_of_range() {
    let session = open_session(FILLED);
    let whole = session.render(&png(36.0)).expect("render ok");

    let mut twice = png(36.0);
    twice.pages = Some(vec![0, 0]);
    let selected = session.render(&twice).expect("render ok");
    let bytes: Vec<&[u8]> = selected.artifacts.iter().map(|a| &a.bytes[..]).collect();
    assert_eq!(bytes, [&whole.artifacts[0].bytes[..]; 2]);

    let mut past = png(36.0);
    past.pages = Some(vec![session.page_count()]);
    let err = session.render(&past).expect_err("refused");
    assert_eq!(
        err.diagnostics()[0].code.as_deref(),
        Some("backend::page_index_out_of_bounds")
    );
}

#[test]
fn a_png_ppi_past_the_raster_ceiling_is_refused_in_ppi() {
    let session = open_session(FILLED);
    for ppi in [0.0, f32::NAN, 100_000.0] {
        let err = session.render(&png(ppi)).expect_err("refused");
        let diagnostic = &err.diagnostics()[0];
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("backend::invalid_raster_scale")
        );
        let hint = diagnostic.hint.as_deref().expect("a hint");
        assert!(hint.contains("ppi"), "{hint}");
    }
}
