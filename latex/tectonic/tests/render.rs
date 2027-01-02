//! Documents through a real Tectonic. `QUILLMARK_TECTONIC` names the module and
//! `QUILLMARK_TEX_BUNDLE` a bundle (README.md), so these are ignored by default.

use std::path::Path;
use std::sync::OnceLock;

use quillmark::{Engine, OutputFormat, Quill, RenderOptions};
use quillmark_core::error::RenderError;
use quillmark_core::quill::FileTreeNode;
use quillmark_core::session::LiveSession;
use quillmark_latex::LatexBackend;
use quillmark_latex_tectonic::TectonicEngine;

const TODAY: &str = "2026-12-23";

fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let path = |name| std::env::var(name).unwrap_or_else(|_| panic!("{name} is set"));
        let tectonic = TectonicEngine::new(
            Path::new(&path("QUILLMARK_TECTONIC")),
            Path::new(&path("QUILLMARK_TEX_BUNDLE")),
        )
        .expect("the module loads");
        let mut engine = Engine::new();
        engine.register_backend(Box::new(LatexBackend::new(
            tectonic.with_time_limit(std::time::Duration::from_secs(5)),
        )));
        engine
    })
}

fn quill() -> Quill {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("quills/status_report");
    quillmark::quill_from_path(dir).expect("loads")
}

/// The status report with `body` between the plate's `\begin` and `\end`.
fn with_plate(body: &str) -> Quill {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("quills/status_report");
    let mut tree = quillmark::tree_from_path(dir).expect("reads");
    let contents = format!(
        "\\documentclass{{article}}\n\\usepackage{{quillmark}}\n\\begin{{document}}\n{body}\n\\end{{document}}\n"
    );
    tree.insert(
        "plate.tex",
        FileTreeNode::File {
            contents: contents.into_bytes(),
        },
    )
    .expect("replaces the plate");
    Quill::from_tree(tree).expect("loads")
}

fn open(quill: &Quill, markdown: &str) -> Result<LiveSession, RenderError> {
    let doc = quill.parse(markdown).expect("parses").document;
    engine().open(quill, &doc, TODAY.parse().expect("a date"))
}

fn codes(session: &LiveSession) -> Vec<&str> {
    session
        .warnings()
        .iter()
        .filter_map(|d| d.code.as_deref())
        .collect()
}

#[test]
#[ignore = "needs a Tectonic module and a TeX bundle"]
fn a_report_renders_to_pdf_and_png_and_an_edit_marks_its_page() {
    let source = include_str!("../quills/status_report.md");
    let quill = quill();
    let mut session = open(&quill, source).expect("typesets");
    assert_eq!(codes(&session), [] as [&str; 0]);
    for (format, magic) in [
        (OutputFormat::PDF, &b"%PDF"[..]),
        (OutputFormat::PNG, b"\x89PNG"),
    ] {
        let options = RenderOptions::default().with_output_format(format);
        let result = session.render(&options).expect("renders");
        assert_eq!(result.artifacts.len(), 1);
        assert!(result.artifacts[0].bytes.starts_with(magic));
    }
    let same = quill.parse(source).expect("parses").document;
    assert_eq!(
        session.update(&same).expect("typesets").dirty_pages,
        [] as [usize; 0]
    );
    let edited = source.replace("Jane Doe", "Joan Roe");
    let edited = quill.parse(&edited).expect("parses").document;
    assert_eq!(session.update(&edited).expect("typesets").dirty_pages, [0]);
}

#[test]
#[ignore = "needs a Tectonic module and a TeX bundle"]
fn text_written_as_tex_prints_and_runs_nothing() {
    let hostile = r"\input{/etc/passwd} \end{document} } { % # $ & _ ^^5c ^ ~ [x] \\ \par";
    let yaml = hostile.replace('\'', "''");
    let markdown: String = hostile
        .chars()
        .flat_map(|c| [c.is_ascii_punctuation().then_some('\\'), Some(c)])
        .flatten()
        .collect();
    let source = format!(
        "~~~\n$quill: status_report\nproject: '{yaml}'\n~~~\n\n# {markdown}\n\n- {markdown}\n\n\
         | {markdown} |\n|---|\n| {markdown} |\n\n`{hostile}`\n\n```\n{hostile}\n```\n\n\
         Before[^1] and $\\def\\x{{\\x}}\\x$ and $\\input{{x}}$.\n\n[^1]: {markdown}\n"
    );
    let session = open(&quill(), &source).expect("typesets");
    assert_eq!(codes(&session), ["latex::unsupported_tex"]);
}

#[test]
#[ignore = "needs a Tectonic module and a TeX bundle"]
fn lists_and_quotes_typeset_at_the_deepest_nesting_content_holds() {
    let mut lists = String::new();
    for depth in 0..quillmark_content::MAX_NESTING_DEPTH {
        lists.push_str(&format!("{}- level {depth}\n", "  ".repeat(depth)));
    }
    let quotes = format!("{} deep", ">".repeat(quillmark_content::MAX_NESTING_DEPTH));
    let source = format!("~~~\n$quill: status_report\n~~~\n\n{lists}\n---\n\n{quotes}\n");
    open(&quill(), &source).expect("typesets");
}

#[test]
#[ignore = "needs a Tectonic module and a TeX bundle"]
fn a_plate_error_is_a_diagnostic_at_its_line() {
    let refused = |body: &str| {
        let result = open(&with_plate(body), "~~~\n$quill: status_report\n~~~\n");
        let error = result.err().expect("is refused");
        let diag = error.diagnostics()[0].clone();
        (
            diag.code.unwrap_or_default(),
            diag.location.map(|l| (l.file, l.line)),
        )
    };
    let at = |line| {
        (
            "latex::compile".to_string(),
            Some(("plate.tex".to_string(), line)),
        )
    };
    assert_eq!(refused("Text.\n\\nosuchcommand"), at(5));
    assert_eq!(refused("\\qm{typo}"), at(4));
    assert_eq!(
        refused("\\def\\x{\\x}\\x"),
        ("latex::engine".to_string(), None)
    );
}

#[test]
#[ignore = "needs a Tectonic module and a TeX bundle"]
fn a_quill_passes_its_check_and_a_document_that_prints_nothing_is_one_page() {
    let check = engine().check(&quill(), TODAY.parse().expect("a date"));
    assert!(check.diagnostics.is_empty(), "{:?}", check.diagnostics);
    let session = open(&with_plate(""), "~~~\n$quill: status_report\n~~~\n").expect("typesets");
    assert_eq!(session.page_count(), 1);
}

#[test]
#[ignore = "needs a Tectonic module and a TeX bundle"]
fn a_click_on_a_field_answers_it_and_every_field_of_the_report_is_reached() {
    let markdown = include_str!("../quills/status_report.md");
    let session = open(&quill(), markdown).expect("typesets");
    let regions = session.regions();
    for field in [
        "state",
        "project",
        "lead",
        "$body",
        "$cards.milestone.1.title",
    ] {
        let region = regions.iter().find(|r| r.field == field);
        let [x0, y0, x1, y1] = region.unwrap_or_else(|| panic!("{field} is placed")).rect;
        let hit = session.field_at(0, (x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.0);
        assert_eq!(hit.as_deref(), Some(field));
    }
    let missed: Vec<_> = session
        .coverage()
        .into_iter()
        .filter(|c| c.covered_by.is_none())
        .collect();
    assert!(missed.is_empty(), "{missed:?}");
}
