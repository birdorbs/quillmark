//! Figures, statements, labels, references and bibliographies: each lowers to
//! the Typst element a plate styles, and a reference that resolves to nothing
//! draws as it was typed rather than failing the compile.

use quillmark_core::backend::Backend;
use quillmark_core::error::Diagnostic;
use quillmark_core::quill::Quill;
use quillmark_core::types::{OutputFormat, RenderOptions};
use quillmark_typst::TypstBackend;

mod common;
use common::glyphs;

const HEAD: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: auto, margin: 10pt)
"#;

const REFS: &str = "@article{lee, author={Lee, Ann}, title={One}, journal={J}, year={2020}}\n\
     @article{kim, author={Kim, Bo}, title={Two}, journal={J}, year={2021}}\n";

/// The body on a page, then `checks`: Typst that fails the compile when an
/// assertion in it does not hold.
fn quill(checks: &str) -> Quill {
    let plate = format!("{HEAD}\n#qm.data.at(\"$body\")\n{checks}");
    common::quill_with_plate(
        &common::yaml(
            "schema:\n  main:\n    body:\n    fields:\n      references: { type: bibliography }\n",
        ),
        &plate,
    )
}

fn render(quill: &Quill, markdown: &str, refs: &str) -> (String, Vec<Diagnostic>) {
    let data = serde_json::json!({ "$body": common::content(markdown), "references": refs });
    let session = TypstBackend::default()
        .open(
            quill,
            &data,
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .unwrap_or_else(|e| panic!("{markdown:?} compiles: {e}"));
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::Svg))
        .expect("render");
    let svg = String::from_utf8(result.artifacts[0].bytes.clone()).expect("utf8");
    (svg, result.warnings)
}

/// `markdown` compiles under `checks` with no warning.
fn holds(markdown: &str, refs: &str, checks: &str) {
    let (_, warnings) = render(&quill(checks), markdown, refs);
    assert!(warnings.is_empty(), "{markdown:?}: {warnings:?}");
}

const TABLE: &str = "| a | b |\n| - | - |\n| 1 | 2 |\n";

#[test]
fn a_captioned_table_is_a_labelled_table_figure() {
    holds(
        &format!("{TABLE}\n: The *caption*. {{#tbl:x}}\n\nSee @tbl:x."),
        "",
        r#"#context {
  let f = query(figure).first()
  assert.eq(query(figure).len(), 1)
  assert.eq(f.kind, table)
  assert(f.caption != none)
  assert(f.has("label"))
}"#,
    );
}

#[test]
fn a_statement_is_a_figure_of_its_kind() {
    holds(
        "<qm-statement kind=\"lemma\" label=\"lem:a\">\n\nIt holds.\n\n</qm-statement>\n\nBy @lem:a.",
        "",
        r#"#context {
  let f = query(figure.where(kind: "lemma"))
  assert.eq(f.len(), 1)
  assert(f.first().has("label"))
}"#,
    );
}

#[test]
fn a_label_numbers_its_equation_and_heading() {
    holds(
        "# One {#sec:one}\n\n$$x$$ {#eq:a}\n\n$$y$$\n\nFrom @eq:a.",
        "",
        r#"#context {
  let e = query(math.equation.where(block: true))
  assert.eq(e.map(e => e.has("label")), (true, false))
  assert.eq(e.map(e => e.numbering != none), (true, false))
  assert(query(heading).first().has("label"))
}"#,
    );
}

#[test]
fn an_unknown_reference_draws_as_typed_and_warns() {
    let typed = "See [@nobody].";
    let (svg, warnings) = render(&quill(""), typed, "");
    let (plain, _) = render(&quill(""), "See [\\@nobody].", "");
    assert_eq!(glyphs(&svg), glyphs(&plain));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

const DRAWN: &str = "#bibliography(bytes(qm.data.references), title: none)";

#[test]
fn a_citation_reaches_the_bibliography_the_plate_draws() {
    holds(
        "See [@lee; @kim] and @{lee}.",
        REFS,
        &format!(
            r#"{DRAWN}
#context assert.eq(query(cite).map(c => str(c.key)), ("lee", "kim", "lee"))"#
        ),
    );
}

#[test]
fn a_citation_with_no_drawn_bibliography_compiles() {
    let (svg, _) = render(
        &quill("#context assert.eq(query(cite).len(), 0)"),
        "See [@lee].",
        REFS,
    );
    let (plain, _) = render(&quill(""), "See [\\@lee].", "");
    assert_eq!(glyphs(&svg), glyphs(&plain));
}

#[test]
fn a_malformed_entry_drops_and_the_rest_are_cited() {
    let refs = format!("{REFS}@article{{bad, title = \n");
    let (_, warnings) = render(
        &quill(&format!(
            "{DRAWN}\n#context assert.eq(query(cite).len(), 1)"
        )),
        "See [@lee].",
        &refs,
    );
    assert!(!warnings.is_empty(), "the dropped entry is reported");
}
