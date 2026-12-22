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

const SCHEMA: &str =
    "schema:\n  main:\n    body:\n    fields:\n      references: { type: bibliography }\n";

const REFS: &str = "@article{lee, author={Lee, Ann}, title={One}, journal={J}, year={2020}}\n\
     @article{kim, author={Kim, Bo}, title={Two}, journal={J}, year={2021}}\n";

/// The body on a page, then `checks`: Typst that fails the compile when an
/// assertion in it does not hold.
fn quill(checks: &str) -> Quill {
    let plate = format!("{HEAD}\n#qm.data.at(\"$body\")\n{checks}");
    common::quill_with_plate(&common::yaml(SCHEMA), &plate)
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

fn statement(kind: &str, label: &str) -> String {
    format!("<qm-statement kind=\"{kind}\" label=\"{label}\">\n\nx\n\n</qm-statement>\n\n")
}

/// As a journal template writes one: it numbers whatever figure it meets.
const FIGURE_RULE: &str =
    "#show figure: it => [#numbering(it.numbering, ..it.counter.get())] + it.body + it.caption\n";

/// A template's figure rule compiles over `markdown`.
fn compiles_under_a_figure_rule(markdown: &str) {
    let plate = format!("{HEAD}{FIGURE_RULE}#qm.data.at(\"$body\")");
    let quill = common::quill_with_plate(&common::yaml(SCHEMA), &plate);
    let (_, warnings) = render(&quill, markdown, "");
    assert!(warnings.is_empty(), "{markdown:?}: {warnings:?}");
}

#[test]
fn a_template_s_figure_rule_meets_no_figure_without_a_number() {
    for markdown in [
        statement("proof", "a").as_str(),
        statement("theorem", "a").as_str(),
        "<qm-figure>\n\n```\na\n```\n\n</qm-figure>",
        "<qm-figure columns=\"2\">\n\n```\na\n```\n\n: A\n\n```\nb\n```\n\n: B\n\n</qm-figure>",
        "<qm-figure label=\"a\">\n\n<qm-figure label=\"b\">\n\n<qm-figure label=\"c\">\n\nx\n\n</qm-figure>\n\n</qm-figure>\n\n<qm-figure>\n\ny\n\n</qm-figure>\n\n</qm-figure>",
    ] {
        compiles_under_a_figure_rule(markdown);
    }
}

#[test]
fn statements_count_by_kind_or_together() {
    let body: String = [
        ("theorem", "a"),
        ("lemma", "b"),
        ("proof", "c"),
        ("lemma", "d"),
    ]
    .map(|(kind, label)| statement(kind, label))
    .concat();
    let seen = |set: &str, want: &str| {
        let plate = format!(
            "{HEAD}#qm.statements.update(({set} draw: it => [#metadata((it.kind, it.number))<seen>]))\n\
             #qm.data.at(\"$body\")\n\
             #context assert.eq(query(<seen>).map(m => m.value), ({want}))\n\
             #context assert.eq(query(figure), ())"
        );
        render(
            &common::quill_with_plate(&common::yaml(SCHEMA), &plate),
            &body,
            "",
        );
    };
    seen(
        "",
        r#"("theorem", "1"), ("lemma", "1"), ("proof", none), ("lemma", "2")"#,
    );
    seen(
        r#"counters: (lemma: "theorem"), numbering: "I","#,
        r#"("theorem", "I"), ("lemma", "II"), ("proof", none), ("lemma", "III")"#,
    );
}

#[test]
fn a_reference_to_a_statement_prints_its_name_and_number() {
    let body = statement("lemma", "lem:a") + &statement("lemma", "lem:b");
    let quill = quill("");
    let (svg, warnings) = render(&quill, &format!("{body}By @lem:b, [-@lem:b]."), "");
    assert!(warnings.is_empty(), "{warnings:?}");
    let (plain, _) = render(&quill, &format!("{body}By Lemma 2, 2."), "");
    assert_eq!(glyphs(&svg), glyphs(&plain));
}

#[test]
fn a_part_is_lettered_under_its_figure() {
    let body = "<qm-figure label=\"fig:g\" columns=\"2\">\n\n```\na\n```\n\n: L {#fig:l}\n\n```\nb\n```\n\n: R {#fig:r}\n\nNote.\n\n</qm-figure>\n\n";
    let quill = quill(
        r#"#context {
  let at = query(figure.where(kind: "quillmark-part")).map(f => f.location().position())
  assert.eq((at.len(), at.at(0).y), (2, at.at(1).y))
  assert(at.at(0).x < at.at(1).x)
}"#,
    );
    let (svg, warnings) = render(&quill, &format!("{body}See @fig:r."), "");
    assert!(warnings.is_empty(), "{warnings:?}");
    let (plain, _) = render(&quill, &format!("{body}See Figure 1b."), "");
    assert_eq!(glyphs(&svg), glyphs(&plain));
}

#[test]
fn a_figure_carries_its_placement_and_span() {
    let figure = |attrs| format!("```\na\n```\n\n: C {{{attrs}}}");
    for (attrs, placement, scope) in [
        ("#lst:a", "none", "column"),
        ("#lst:a placement=top", "top", "column"),
        ("#lst:a span=page", "auto", "parent"),
        ("#lst:a placement=bottom span=page", "bottom", "parent"),
    ] {
        holds(
            &figure(attrs),
            "",
            &format!(
                "#context {{\n  let f = query(figure).first()\n  assert.eq((f.placement, f.scope), ({placement}, \"{scope}\"))\n}}"
            ),
        );
    }
}

#[test]
fn a_labelled_equation_in_a_cell_or_a_note_is_numbered() {
    holds(
        "| a |\n| - |\n| $$x$$ {#eq:c} |\n\nBy @eq:c and @eq:n.[^1]\n\n[^1]: $$y$$ {#eq:n}",
        "",
        "#context assert.eq(query(ref).map(r => str(r.target)), (\"eq:c\", \"eq:n\"))",
    );
}

#[test]
fn a_value_that_is_no_content_is_an_error() {
    let data = serde_json::json!({ "$body": { "text": "a", "blocks": 1 } });
    let opened = TypstBackend::default().open(
        &quill(""),
        &data,
        common::test_date(),
        quillmark_core::attachment::Attachments::new(),
    );
    assert_eq!(
        opened.err().expect("refused").diagnostics()[0]
            .code
            .as_deref(),
        Some("typst::emit")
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
