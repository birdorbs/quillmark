//! Every PDF render tries PDF/UA-1. A document that conforms carries the
//! PDF/UA identification; one Typst refuses exports plain, with one located
//! `typst::pdf_ua` warning however many refusals it names; one with form
//! fields exports plain and silently.

use quillmark_core::backend::Backend;
use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::types::{OutputFormat, RenderOptions};
use quillmark_typst::TypstBackend;

mod common;

fn render(plate: &str) -> (Vec<u8>, Vec<Diagnostic>) {
    let session = TypstBackend::default()
        .open(
            &common::host_with_plate(plate),
            &serde_json::json!({}),
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("open");
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::Pdf))
        .expect("render");
    (result.artifacts[0].bytes.clone(), result.warnings)
}

fn claims_ua(pdf: &[u8]) -> bool {
    pdf.windows(b"pdfuaid:part".len())
        .any(|w| w == b"pdfuaid:part")
}

fn ua_warnings(warnings: &[Diagnostic]) -> Vec<&Diagnostic> {
    warnings
        .iter()
        .filter(|d| d.code.as_deref() == Some("typst::pdf_ua"))
        .collect()
}

#[test]
fn a_conforming_document_exports_as_pdf_ua_1() {
    let (pdf, warnings) = render("= Heading\n\nBody text.\n");
    assert!(claims_ua(&pdf));
    assert!(ua_warnings(&warnings).is_empty(), "{warnings:?}");
}

#[test]
fn a_refused_document_exports_plain_with_a_located_warning() {
    let (pdf, warnings) = render("Body text.\n\n#image(\"/assets/dod_seal.png\", width: 1in)\n");
    assert!(!claims_ua(&pdf));
    let ua = ua_warnings(&warnings);
    assert_eq!(ua.len(), 1, "{warnings:?}");
    assert_eq!(ua[0].severity, Severity::Warning);
    assert!(!ua[0].message.contains("error"), "{:?}", ua[0].message);
    let location = ua[0].location.as_ref().expect("located");
    assert!(location.file.ends_with("plate.typ"), "{location:?}");
    assert_eq!(location.line, 3);
}

#[test]
fn many_refusals_make_one_warning_naming_every_place() {
    let (pdf, warnings) = render(
        "Body text.\n\n#image(\"/assets/dod_seal.png\", width: 1in)\n\n$x^2$\n\n#image(\"/assets/dod_seal.png\", width: 1in)\n",
    );
    assert!(!claims_ua(&pdf));
    let ua = ua_warnings(&warnings);
    assert_eq!(ua.len(), 1, "{warnings:?}");
    assert!(
        ua[0].message.starts_with("not PDF/UA-1 in 3 places: "),
        "{:?}",
        ua[0].message
    );
    assert_eq!(ua[0].location.as_ref().expect("located").line, 3);
    let hint = ua[0].hint.as_deref().expect("hint");
    assert!(hint.contains("also at 5:1, 7:2"), "{hint:?}");
}

#[test]
fn the_hint_names_five_other_places_and_counts_the_rest() {
    let (_, warnings) = render(&"$x$\n\n".repeat(8));
    let ua = ua_warnings(&warnings);
    assert_eq!(ua.len(), 1, "{warnings:?}");
    assert_eq!(ua[0].message, "not PDF/UA-1 in 8 places: missing alt text");
    let hint = ua[0].hint.as_deref().expect("hint");
    assert!(
        hint.ends_with("also at 3:1, 5:1, 7:1, 9:1, 11:1 and 2 more"),
        "{hint:?}"
    );
}

#[test]
fn a_document_with_form_fields_exports_plain_without_a_warning() {
    let (pdf, warnings) = render(
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\nSign below.\n#qm.signature-field(\"a\")\n",
    );
    assert!(!claims_ua(&pdf));
    assert!(ua_warnings(&warnings).is_empty(), "{warnings:?}");
}

#[test]
fn a_markdown_equation_carries_its_tex_as_alt_text() {
    let session = common::body_session(common::content(
        "Inline $x^2 + \\frac{a}{b}$ math.\n\n$$\\sum_{i=1}^n i$$\n",
    ));
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::Pdf))
        .expect("render");
    assert!(
        ua_warnings(&result.warnings).is_empty(),
        "{:?}",
        result.warnings
    );
    assert!(claims_ua(&result.artifacts[0].bytes));
}
