//! `qm.region` through the public `Backend`/`LiveSession` path: what a
//! preview consumer actually reads back — a click routed, a warning surfaced,
//! and the ink a claim takes on a laid-out page. Which addresses a claim
//! admits is stated in `quillmark/tests/address_grammar.rs`.

use quillmark_core::session::LiveSession;

mod common;

fn compile(plate: &str) -> Result<LiveSession, quillmark_core::error::RenderError> {
    let source = common::quill_with_plate(
        &common::yaml(
            "schema:\n  document:\n    fields:\n      classification: { type: text }\n      subject: { type: text }\n",
        ),
        plate,
    );
    common::try_open(
        &source,
        &serde_json::json!({ "classification": "SECRET", "subject": "Widgets" }),
    )
}

fn open(plate: &str) -> LiveSession {
    compile(plate).expect("open")
}

#[test]
fn a_claim_answers_field_at_and_an_unclosed_one_warns_through_the_session() {
    let session = open(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 400pt, height: 200pt, margin: 40pt)
#let banner(level) = box(stroke: 1pt, inset: 6pt)[#upper(level)]
#qm.region("classification")[#banner(qm.data.classification)]
"#,
    );
    let region = session
        .regions()
        .into_iter()
        .find(|r| r.field == "classification")
        .expect("the claim surfaces in the sidecar");
    let (cx, cy) = (
        (region.rect[0] + region.rect[2]) / 2.0,
        (region.rect[1] + region.rect[3]) / 2.0,
    );
    assert_eq!(
        session.field_at(region.page, cx, cy, 0.0).as_deref(),
        Some("classification"),
        "a click inside the claim routes to its field"
    );

    // The symptom — chrome routing clicks to a field — does not point at its
    // cause, and only the plate author can fix it.
    let stranded = open(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: 200pt, margin: 20pt, header: [PAGE CHROME])
#let r = qm.region("classification")[#box(stroke: 1pt)[X]]
#r.children.at(0)
#lorem(300)
"#,
    );
    let warning = stranded
        .warnings()
        .iter()
        .find(|d| d.code.as_deref() == Some("typst::unclosed_region"))
        .expect("the unclosed claim is reported")
        .message
        .clone();
    assert!(
        warning.contains("classification"),
        "the warning names the field the author must fix: {warning}"
    );
}

#[test]
fn a_claim_lays_its_body_out_where_the_body_alone_would_land() {
    // 0.01pt sits between the two scales in play: one stray space in the
    // inline flow costs 2.715pt at this body size, while shaping `AAABBBCCC`
    // as three runs instead of one costs float noise near 1e-14pt.
    let plate = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 400pt, height: 200pt, margin: 40pt)
#let same(what, bare, got) = assert(calc.abs(got - bare) < 0.01pt,
  message: what + " moved: " + repr(bare) + " -> " + repr(got))
#context {
  let bare = measure[AAABBBCCC]
  let claimed = measure[AAA#qm.region("subject")[BBB]CCC]
  same("width", bare.width, claimed.width)
  same("height", bare.height, claimed.height)
}
"#;
    if let Err(err) = compile(plate) {
        panic!("{err}");
    }
}

fn center(r: &quillmark_core::region::RenderedRegion) -> (f32, f32) {
    ((r.rect[0] + r.rect[2]) / 2.0, (r.rect[1] + r.rect[3]) / 2.0)
}

/// Wrapping a content field in a claim moves none of its regions: a bullet or
/// an enum number the claim takes sits between the field's segments, and an
/// underline or strike stroke stays unclaimed, since Typst paints it after its
/// run's glyphs and inside their box, where a claimed stroke would answer a
/// click on the word beneath it.
#[test]
fn a_claim_around_a_content_field_moves_none_of_its_regions() {
    use quillmark_content::model::{Content, Mark, MarkKind};
    let open_body = |print: &str, body: &serde_json::Value| {
        let source = common::quill_with_plate(
            &common::yaml(
                "schema:\n  document:\n    fields:\n      subject: { type: text }\n      prose: { type: richtext, shape: blocks }\n",
            ),
            &format!(
                "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
                 #set page(width: 400pt, height: 300pt, margin: 40pt)\n\
                 #set underline(stroke: 12pt)\n\
                 #set strike(stroke: 12pt)\n{print}\n"
            ),
        );
        common::open(
            &source,
            &serde_json::json!({ "subject": "Widgets", "prose": body }),
        )
    };
    let of = |session: &LiveSession| -> Vec<_> {
        session
            .regions()
            .into_iter()
            .filter(|r| r.field == "prose")
            .collect()
    };
    let decorated = Content {
        text: "Start struck and underlined, then a long trailing plain run of text.".to_string(),
        marks: vec![
            Mark::new(6, 12, MarkKind::Strike),
            Mark::new(17, 27, MarkKind::Underline),
        ],
        ..Content::empty()
    }
    .to_value();
    let listed = common::content("- one\n- two\n  - nested\n\n1. first\n2. second");
    for body in [&listed, &decorated] {
        let bare = of(&open_body("#qm.data.prose", body));
        assert!(!bare.is_empty(), "sanity: the field is drawn");
        assert_eq!(
            of(&open_body("#qm.region(\"subject\")[#qm.data.prose]", body)),
            bare
        );
    }

    let claimed = open_body("#qm.region(\"subject\")[#qm.data.prose]", &decorated);
    for pos in [9, 20] {
        let glyph = claimed
            .locate("prose", pos)
            .expect("the decorated word is drawn");
        let (cx, cy) = center(&glyph);
        assert_eq!(
            claimed.field_at(glyph.page, cx, cy, 0.0).as_deref(),
            Some("prose"),
            "a click on the stroke band at {pos} answers the content field"
        );
    }
}

/// Typst walks a page's background and header before its body, so a claim
/// open across a page break meets the next page's marginals while open. A
/// claim opened inside a marginal is the marginal's own, and takes its ink.
#[test]
fn a_marginal_answers_only_to_a_claim_opened_inside_it() {
    let session = open(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: 200pt, margin: 40pt, numbering: "1",
  header: qm.region("classification")[PAGE HEADER])
#qm.region("subject")[#lorem(200)]
"#,
    );
    assert!(session.page_count() > 1, "the claim needs a page break");
    let regions = session.regions();
    let claimed = |field: &str| -> Vec<_> { regions.iter().filter(|r| r.field == field).collect() };
    let subject = claimed("subject");
    assert!(
        subject.len() > 1,
        "the claim surfaces on each page: {subject:?}"
    );
    for r in &subject {
        assert!(
            r.rect[1] >= 39.5 && r.rect[3] <= 160.5,
            "the claim stays inside the body area: {r:?}"
        );
    }
    let banners = claimed("classification");
    assert_eq!(
        banners.len(),
        session.page_count(),
        "one header claim per page: {banners:?}"
    );
    for r in &banners {
        assert!(
            r.rect[1] >= 160.0,
            "the header claim stays in the header: {r:?}"
        );
        let (cx, cy) = center(r);
        assert_eq!(
            session.field_at(r.page, cx, cy, 0.0).as_deref(),
            Some("classification"),
            "page {}'s header answers its own claim",
            r.page
        );
    }
    for page in 0..session.page_count() {
        assert_eq!(
            session.field_at(page, 150.0, 20.0, 10.0),
            None,
            "page {page}'s number resolves to nothing"
        );
    }
}

/// The claim's column is 100pt wide and every footnote and float spans the
/// page, so a claimed note or float widens the claim's box past the column.
/// The column is a table cell broken across pages, which Typst parents to the
/// cell as it parents a footnote to its anchor.
#[test]
fn a_footnote_or_float_answers_only_to_a_claim_opened_inside_it() {
    let session = open(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: 200pt, margin: 20pt)
Lead#footnote[#qm.region("subject")[INSIDE] #lorem(30)]
#qm.region("classification")[#table(columns: (100pt,), inset: 0pt, stroke: none, lorem(150))]
#place(top, float: true, lorem(30))
"#,
    );
    let regions = session.regions();
    let column: Vec<_> = regions
        .iter()
        .filter(|r| r.field == "classification")
        .collect();
    assert!(
        column.len() > 2,
        "the claim surfaces on each page: {column:?}"
    );
    for r in &column {
        assert!(r.rect[2] <= 120.5, "the claim stays in its column: {r:?}");
    }
    assert!(
        regions.iter().any(|r| r.field == "subject"),
        "a claim inside a footnote takes the note"
    );
}

#[test]
fn a_plate_warns_at_the_field_it_names_once_for_each_message() {
    let session = open(
        r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 200pt, height: 100pt)
#let check(key) = context {
  if measure(qm.data.at(key)).width > measure[SECRE].width {
    qm.warn(key, "too wide")
  }
}
#check("classification") #check("classification")
#qm.warn("classification", "all capitals")
#let unplaced = qm.warn("subject", "never placed")
#qm.warn(none, "two pages") #qm.warn(none, "two pages")
"#,
    );
    let raised: Vec<_> = session
        .warnings()
        .iter()
        .filter(|d| d.code.as_deref() == Some("typst::plate_warning"))
        .map(|d| (d.path.as_deref(), d.message.as_str()))
        .collect();
    assert_eq!(
        raised,
        [
            (Some("document.classification"), "too wide"),
            (Some("document.classification"), "all capitals"),
            (None, "two pages"),
        ]
    );
}

#[test]
fn a_warning_at_no_schema_address_is_refused() {
    let err =
        compile("#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.warn(\"nonesuch\", \"x\")\n")
            .map(drop)
            .expect_err("an unknown address fails the compile");
    assert!(err.to_string().contains("nonesuch"), "{err}");
}

/// `$title` is an address wherever `$body` is one: the helper prints it, reads
/// it as words and warns at it, and its ink routes to the title's own path.
#[test]
fn a_described_title_prints_and_routes_as_the_body_does() {
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  document:\n    title:\n    fields: {}\n  chapter:\n    title: { description: What happens. }\n    fields: {}\n",
        ),
        r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 400pt, height: 200pt, margin: 20pt)
#qm.ink(qm.data, "$title")

#for card in qm.data.at("$cards") {
  qm.ink(card, "$title")
  if qm.str(card.at("$title")) == "The Long Night" { qm.warn(card.at("$path") + "$title", "read") }
}
"#,
    );
    let session = common::open(
        &quill,
        &serde_json::json!({
            "$title": common::content("The Printer Chronicles"),
            "$cards": [{ "$kind": "chapter", "$title": common::content("The *Long* Night") }],
        }),
    );
    let warned: Vec<_> = session
        .warnings()
        .iter()
        .map(|d| (d.path.as_deref().unwrap_or_default(), d.message.as_str()))
        .collect();
    assert_eq!(warned, [("cards.chapter[0].title", "read")]);

    let kinds = [Some("chapter")];
    for path in ["document.title", "cards.chapter[0].title"] {
        let plate = session
            .plate_addr(&path.parse().unwrap(), &kinds)
            .expect("a title is an address");
        assert_eq!(session.field_boxes(&plate).len(), 1, "{plate}");
    }
    let covered = session.coverage();
    assert_eq!(covered.len(), 2, "{covered:?}");
    assert!(
        covered.iter().all(|c| c.covered_by.is_some()),
        "{covered:?}"
    );
}

/// A `lines` value written as a YAML block ends in a newline, which is no line
/// of it: what the plate prints next stands on the value's last line.
#[test]
fn a_lines_value_ends_with_its_last_line() {
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  document:\n    fields:\n      where: { type: text, shape: lines }\n",
        ),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #set page(width: 200pt, height: 200pt)\n\
         #let last(value) = repr(value).trim(\"]\").trim(\")\").ends-with(\"break(\")\n\
         #assert(not last(qm.ink(qm.data, \"where\")), message: repr(qm.data.where))\n\
         #par[*At.* #qm.ink(qm.data, \"where\")]\n",
    );
    for (value, in_par) in [
        ("At cost", true),
        ("214 Wharf Street\nPortland, ME\n", true),
        ("One\n\nTwo\n", false),
    ] {
        let session = common::open(&quill, &serde_json::json!({ "where": value }));
        let clean = !session
            .warnings()
            .iter()
            .any(|d| d.message.contains("parbreak"));
        assert_eq!(clean, in_par, "{value:?}: {:?}", session.warnings());
    }
}
