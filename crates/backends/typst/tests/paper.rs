//! Figures, labels, references and bibliographies: each lowers to
//! the Typst element a plate styles, and a reference that resolves to nothing
//! draws as it was typed rather than failing the compile.

use quillmark_core::error::Diagnostic;
use quillmark_core::quill::Quill;
use quillmark_core::types::{OutputFormat, RenderOptions};

mod common;
use common::glyphs;

const HEAD: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: auto, margin: 10pt)
"#;

const SCHEMA: &str = "schema:\n  document:\n    body:\n    bibliography:\n";

const REFS: &str = "@article{lee, author={Lee, Ann}, title={One}, journal={J}, year={2020}}\n\
     @article{kim, author={Kim, Bo}, title={Two}, journal={J}, year={2021}}\n";

/// The body on a page, then `checks`: Typst that fails the compile when an
/// assertion in it does not hold.
fn quill(checks: &str) -> Quill {
    let plate = format!("{HEAD}\n#qm.data.at(\"$body\")\n{checks}");
    common::quill_with_plate(&common::yaml(SCHEMA), &plate)
}

fn render(quill: &Quill, markdown: &str, refs: &str) -> (String, Vec<Diagnostic>) {
    let data = serde_json::json!({ "$body": common::content(markdown), "$bibliography": refs });
    let session =
        common::try_open(quill, &data).unwrap_or_else(|e| panic!("{markdown:?} compiles: {e}"));
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::SVG))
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

const DRAWN: &str = "#bibliography(qm.data.at(\"$bibliography\"), title: none)";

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

const CARDS: &str = "schema:\n  document: {}\n  sect: &card\n    title:\n    body:\n  plain: *card\n  thm: *card\n  silent:\n    body:\n";

/// Prints each kind's title its own way: a heading, with no number where the
/// template knows its words, a line of text, a caption, or not at all.
const PRINTS: &str = r#"
#set heading(numbering: "1.")
#outline()
#metadata(none)<cards>
#for c in qm.data.at("$cards") {
  let (kind, title) = (c.at("$kind"), c.at("$title", default: none))
  if kind == "sect" and title != "" {
    if title == [Many _thanks_] { heading(numbering: none, title) } else { heading(title) }
  } else if kind == "plain" { strong(title) }
  if kind == "thm" {
    figure(kind: "thm", supplement: [Theorem], numbering: "1", caption: title, c.at("$body"))
  } else { c.at("$body") }
}
#let words(it) = {
  if it.has("text") { it.text } else if it.has("children") { it.children.map(words).join() } else if it.has("body") { words(it.body) } else { " " }
}
"#;

/// What rendering `cards` under `checks` warns of, each as its code and path.
fn cards(cards: &str, checks: &str) -> Vec<(String, String)> {
    let plate = format!("{HEAD}{PRINTS}{checks}");
    let quill = common::quill_with_plate(&common::yaml(CARDS), &plate);
    let doc = quill.parse(&format!("~~~yaml\n$quill: t@0.1\n~~~\n\n{cards}"));
    let session = common::open_document(&quill, &doc.expect("parse").document);
    let session = session.unwrap_or_else(|e| panic!("{cards:?} compiles: {e}"));
    let options = RenderOptions::default().with_output_format(OutputFormat::SVG);
    let warnings = session.render(&options).expect("render").warnings;
    let at = |w: Diagnostic| (w.code.unwrap_or_default(), w.path.unwrap_or_default());
    warnings.into_iter().map(at).collect()
}

#[test]
fn a_reference_to_a_card_prints_as_its_title_does() {
    let warnings = cards(
        "# sect :: Law {#sec:law}\n\n[@sec:law; @sec:rich; @sec:thanks; @job:a; @thm:k]\n\n\
         # sect :: The *law* of $x$ {#sec:rich}\n\n# sect :: Many *thanks* {#sec:thanks}\n\n\
         # plain :: Designer {#job:a}\n\n# thm :: Kepler {#thm:k}\n\nAn ellipse.\n",
        r#"#context assert.eq(
  query(selector(link).after(<cards>)).map(words).map(t => t.replace("\u{a0}", " ")),
  ("Section 1", "Section 2", "Many thanks", "Designer", "Theorem 1"),
)"#,
    );
    assert_eq!(warnings, []);
}

#[test]
fn a_reference_names_its_own_cards_label_ahead_of_the_first() {
    let warnings = cards(
        "# sect :: A\n\n$$x$$ {#eq:1}\n\n@eq:1\n\n# sect :: B\n\n@eq:1\n\n$$y$$ {#eq:1}\n\n\
         # sect :: C\n\n@eq:1\n",
        r#"#context assert.eq(
  query(ref).map(r => counter(math.equation).at(query(r.target).first().location())),
  ((1,), (2,), (1,)),
)"#,
    );
    let duplicate = ("label::duplicate".into(), "cards.sect[1].body".into());
    assert_eq!(warnings, [duplicate]);
}

#[test]
fn a_reference_to_a_card_whose_title_is_not_printed_warns() {
    let warnings = cards(
        "# sect :: {#sec:blank}\n\n[@sec:blank]\n\n# silent :: Notes {#sec:silent}\n\n[@sec:silent]\n",
        "#context assert.eq(query(selector(link).after(<cards>)), ())",
    );
    let unprinted = |path: &str| ("ref::unprinted".to_string(), path.to_string());
    let expected = ["cards.sect[0].body", "cards.silent[1].body"].map(unprinted);
    assert_eq!(warnings, expected);
}

/// The label of a card of an undeclared kind is none of the document's: it
/// answers no reference, and leaves the name to a card the quill declares.
#[test]
fn a_label_on_a_card_of_an_undeclared_kind_names_nothing() {
    let unresolved = ("ref::unresolved".into(), "cards.sect[1].body".into());
    assert_eq!(
        cards(
            "# stray :: Other {#sec:other}\n\n# sect :: A\n\n[@sec:other]\n",
            ""
        ),
        [unresolved]
    );
    let shared = cards(
        "# stray :: First {#sec:law}\n\n# sect :: Law {#sec:law}\n\n# sect :: B\n\n[@sec:law]\n",
        r#"#context assert.eq(
  query(selector(link).after(<cards>)).map(words).map(t => t.replace("\u{a0}", " ")),
  ("Section 1",),
)"#,
    );
    assert_eq!(shared, []);
}
