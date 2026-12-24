//! A link's URL reaches SVG output as a well-formed `href` that decodes back
//! to the URL.

use quillmark_core::session::LiveSession;
use quillmark_core::types::{OutputFormat, RenderOptions};
use quillmark_typst::TypstBackend;

mod common;

const URL: &str = r#"https://example.com/?a=1&b=2<c"d&amp;e&quot;f"#;
const TILED: &str = "https://example.com/?tiled=1&b=2";

#[test]
fn link_hrefs_parse_as_xml_and_decode_to_the_url() {
    let url = URL.replace('"', "\\\"");
    let plate = format!(
        "#set page(width: 200pt, height: 120pt)\n#link(\"{url}\")[q]\n\
         #rect(fill: tiling(size: (10pt, 10pt), link(\"{TILED}\", box(width: 5pt, height: 5pt, fill: red))))\n"
    );
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  main:\n    body:\n    fields: {}\n"),
        &plate,
    );
    let session = LiveSession::open_data(
        &TypstBackend::default(),
        &quill,
        &serde_json::json!({}),
        common::test_date(),
        quillmark_core::attachment::Attachments::new(),
    )
    .expect("compiles");
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::SVG))
        .expect("render");
    let svg = String::from_utf8(result.artifacts[0].bytes.clone()).expect("svg is text");

    let doc = roxmltree::Document::parse(&svg).unwrap_or_else(|e| panic!("{e}: {svg}"));
    let xlink = "http://www.w3.org/1999/xlink";
    let links: Vec<_> = doc.descendants().filter(|n| n.has_tag_name("a")).collect();
    let hrefs: Vec<_> = links
        .iter()
        .map(|a| (a.attribute("href"), a.attribute((xlink, "href"))))
        .collect();
    assert_eq!(hrefs, [(Some(URL), Some(URL)), (Some(TILED), Some(TILED))]);
}

/// The link.rs allowlist's cases, as a quill builds them.
#[test]
fn a_link_the_quill_builds_to_a_refused_target_is_its_text_alone() {
    let carried = [
        "https://example.com",
        "MAILTO:a@b.c",
        "notes/a.txt",
        "a/b:c",
    ];
    let refused = [
        "javascript:alert(1)",
        " JavaScript:x",
        "java\\tscript:x",
        "data:text/html,x",
        "file:///etc/passwd",
        "ms-word:ofe|u|http://evil/x.docx",
        "https://example.com/\\u{1}",
    ];
    let links: String = carried
        .iter()
        .chain(&refused)
        .map(|url| format!("#link(\"{url}\")[text]\n\n"))
        .collect();
    let plate = format!("#set page(width: 200pt, height: 400pt)\n{links}");
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  main:\n    body:\n    fields: {}\n"),
        &plate,
    );
    let session = LiveSession::open_data(
        &TypstBackend::default(),
        &quill,
        &serde_json::json!({}),
        common::test_date(),
        quillmark_core::attachment::Attachments::new(),
    )
    .expect("compiles");
    let render = |format| {
        session
            .render(&RenderOptions::default().with_output_format(format))
            .expect("render")
            .artifacts[0]
            .bytes
            .clone()
    };

    let svg = String::from_utf8(render(OutputFormat::SVG)).expect("svg is text");
    let doc = roxmltree::Document::parse(&svg).unwrap_or_else(|e| panic!("{e}: {svg}"));
    let hrefs: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("a"))
        .filter_map(|a| a.attribute("href"))
        .collect();
    assert_eq!(hrefs, carried);

    let pdf = render(OutputFormat::PDF);
    let holds = |needle: &str| pdf.windows(needle.len()).any(|w| w == needle.as_bytes());
    assert!(holds("https://example.com"));
    for needle in ["alert", "passwd", "evil"] {
        assert!(!holds(needle), "{needle}");
    }
}
