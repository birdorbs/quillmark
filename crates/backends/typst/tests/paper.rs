//! Figures, labels, references and bibliographies: each lowers to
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
        "<qm-figure>\n\n```\na\n```\n\n</qm-figure>",
        "<qm-figure columns=\"2\">\n\n```\na\n```\n\n: A\n\n```\nb\n```\n\n: B\n\n</qm-figure>",
        "<qm-figure>\n\n<qm-figure>\n\n<qm-figure>\n\nx\n\n</qm-figure>\n\n: C\n\n</qm-figure>\n\n: B\n\n<qm-figure>\n\ny\n\n</qm-figure>\n\n</qm-figure>\n\n: A",
    ] {
        compiles_under_a_figure_rule(markdown);
    }
}

#[test]
fn a_part_is_a_cell_lettered_under_its_figure() {
    let body = "<qm-figure columns=\"2\">\n\n| a |\n| - |\n\n: L {#tbl:l}\n\n| b |\n| - |\n\n: R {#tbl:r}\n\n</qm-figure>\n\n: Both. {#fig:g}\n\n";
    let beside = r#"#context {
  let at = query(figure.where(kind: "quillmark-part")).map(f => f.location().position())
  assert.eq((at.len(), at.at(0).y), (2, at.at(1).y))
  assert(at.at(0).x < at.at(1).x)
}"#;
    for (rule, number) in [
        ("", "1(b)"),
        (
            "#show figure.where(kind: \"quillmark-part\"): set figure(numbering: \"a\")\n",
            "1b",
        ),
    ] {
        let plate = format!("{HEAD}{rule}#qm.data.at(\"$body\")\n{beside}");
        let quill = common::quill_with_plate(&common::yaml(SCHEMA), &plate);
        let (svg, warnings) = render(&quill, &format!("{body}See @tbl:r."), "");
        assert!(warnings.is_empty(), "{warnings:?}");
        let (plain, _) = render(&quill, &format!("{body}See Figure {number}."), "");
        assert_eq!(glyphs(&svg), glyphs(&plain), "{number}");
    }
}

#[test]
fn an_unnumbered_equation_takes_no_number_from_the_rest() {
    let rule = "#set math.equation(numbering: \"(1)\")";
    let (svg, warnings) = under(rule, "$$x$$ {.unnumbered}\n\n$$y$$ {#eq:y}\n\nBy @eq:y.");
    assert!(warnings.is_empty(), "{warnings:?}");
    let (plain, _) = under("", "$$x$$\n\n$$y$$ {#eq:y}\n\nBy Equation 1.");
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

fn algorithm(label: &str, body: &str) -> String {
    format!("<qm-figure>\n\n{body}\n\n</qm-figure>\n\n: Sort. {{#{label} .algorithm}}\n\n")
}

/// The page of `markdown` under the rules `rules`, and its warnings.
fn under(rules: &str, markdown: &str) -> (String, Vec<Diagnostic>) {
    let plate = format!("{HEAD}{rules}\n#qm.data.at(\"$body\")");
    let quill = common::quill_with_plate(&common::yaml(SCHEMA), &plate);
    render(&quill, markdown, "")
}

#[test]
fn a_figure_of_a_custom_kind_takes_its_name_from_the_kind_or_the_plate() {
    let body = algorithm("alg:a", "1. Sort.");
    for (rules, name) in [
        ("", "Algorithm"),
        (
            "#show figure.where(kind: \"algorithm\"): set figure(supplement: [Alg.])",
            "Alg.",
        ),
        ("#set figure(supplement: [Fig.])", "Algorithm"),
    ] {
        let (svg, warnings) = under(rules, &format!("{body}By @alg:a."));
        assert!(warnings.is_empty(), "{warnings:?}");
        let (plain, _) = under(rules, &format!("{body}By {name} 1."));
        assert_eq!(glyphs(&svg), glyphs(&plain), "{rules}");
    }
}

/// Typst refuses a reference to a figure with no number, so the compile of
/// these is what holds.
#[test]
fn a_reference_to_a_kind_the_plate_does_not_number_draws_as_typed() {
    let off = "#show figure.where(kind: \"algorithm\"): set figure(numbering: none)";
    let panel = "```\na\n```\n\n: Panel. {#lst:part}\n\n```\nb\n```\n\n: Panel.";
    let body =
        algorithm("alg:a", "x") + &algorithm("alg:b", panel) + "```\nc\n```\n\n: C. {#lst:c}\n\n";
    let (svg, warnings) = under(
        off,
        &format!("{body}By @alg:a, [-@alg:a], @lst:part, @lst:c."),
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let typed = "By \\@alg:a, \\[-\\@alg:a\\], \\@lst:part, Listing 1.";
    let (plain, _) = under(off, &format!("{body}{typed}"));
    assert_eq!(glyphs(&svg), glyphs(&plain));
}

/// `markdown` on pages 120pt high compiles under `checks`, where `at(i)` is
/// the place of its equation `i`.
fn on_short_pages(markdown: &str, checks: &str) {
    let plate = format!(
        "{HEAD}#set page(height: 120pt)\n#qm.data.at(\"$body\")\n#context {{\n  let at(i) = query(math.equation).at(i).location().position()\n{checks}\n}}"
    );
    let quill = common::quill_with_plate(&common::yaml(SCHEMA), &plate);
    let (_, warnings) = render(&quill, markdown, "");
    assert!(warnings.is_empty(), "{markdown:?}: {warnings:?}");
}

fn rows(count: usize) -> String {
    let rows = "| b |\n".repeat(count);
    format!("| a |\n| - |\n| $x$ |\n{rows}| $y$ |\n\n: Rows. {{#tbl:rows}}\n\n")
}

#[test]
fn a_figure_taller_than_a_page_breaks_and_any_other_stays_whole() {
    for (markdown, broken) in [
        (rows(20), true),
        (format!("{}\n\nSee @tbl:rows.", rows(20)), true),
        (format!("a\n\nb\n\nc\n\n{}", rows(1)), false),
    ] {
        on_short_pages(
            &markdown,
            &format!("  assert.eq(at(0).page < at(1).page, {broken})\n  assert(at(1).y < 110pt)"),
        );
    }
}

/// `markdown` prints what `plain` does in APA, and draws `warned` warnings.
fn prints_in_apa(markdown: &str, plain: &str, warned: usize) {
    let quill =
        quill("#bibliography(bytes(qm.data.references), title: none, style: \"apa\", full: true)");
    let (svg, warnings) = render(&quill, markdown, REFS);
    assert_eq!(warnings.len(), warned, "{markdown}: {warnings:?}");
    let (plain, _) = render(&quill, plain, REFS);
    assert_eq!(glyphs(&svg), glyphs(&plain), "{markdown}");
}

#[test]
fn a_citation_in_the_sentence_joins_no_other() {
    for (markdown, plain) in [
        ("@{lee} [@kim].", "Lee (2020) (Kim, 2021)."),
        ("[@lee] @{kim}.", "(Lee, 2020) Kim (2021)."),
        ("@{lee} @{kim}.", "Lee (2020) Kim (2021)."),
        ("[@lee] [@kim].", "(Kim, 2021; Lee, 2020)."),
    ] {
        prints_in_apa(markdown, plain, 0);
        let cell = |text| format!("| a |\n| - |\n| {text} |");
        prints_in_apa(&cell(markdown), &cell(plain), 0);
    }
}

#[test]
fn a_citation_asked_for_without_its_author_prints_whole_and_warns() {
    prints_in_apa("[-@lee, p. 2].", "(Lee, 2020, p. 2).", 1);
}
