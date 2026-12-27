//! A DOCX render end to end: one package that carries the document's text.

use quillmark_core::types::{OutputFormat, RenderOptions};
use serde_json::json;

mod common;
mod word;

use word::render;

#[test]
fn a_docx_render_carries_a_content_fields_text() {
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  document:\n    fields:\n      prose: { type: richtext, shape: blocks }\n",
        ),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.data.prose\n",
    );
    let data = json!({ "prose": common::content("Hello *there* & welcome.") });
    let w = word::render_data(&quill, &data);
    assert_eq!(w.texts(), ["Hello there & welcome."]);
}

const PAGE: &str =
    "#set page(width: 300pt, height: 300pt, margin: 30pt, numbering: \"1\", header: [Head])\n";

#[test]
fn a_wrapped_paragraph_is_one_word_paragraph_and_a_heading_takes_its_style() {
    let w = render(&format!(
        "{PAGE}= Title\nA paragraph with words enough that it wraps onto a second line of text \
         and then a third line here.\n\nLine one \\\nline two\n"
    ));
    let xml = w.xml("word/document.xml");
    let texts = w.texts();
    assert!(texts.contains(&"Title".to_string()), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("A paragraph with") && t.ends_with("third line here.")),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"Line one\nline two".to_string()),
        "{texts:?}"
    );
    assert!(xml.contains("<w:pStyle w:val=\"Heading1\"/>"));
    assert_eq!(xml.matches("<w:br/>").count(), 1);
    assert!(w.xml("word/styles.xml").contains("w:styleId=\"Heading1\""));
    assert!(w.xml("word/fontTable.xml").contains("<w:font w:name="));
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
}

#[test]
fn lists_tables_and_footnotes_lower_to_their_word_structures() {
    let w = render(&format!(
        "{PAGE}- one\n- two\n\n+ first\n+ second\n\n\
         #table(columns: 2, table.header[H1][H2], [a], [b])\nNoted#footnote[The note.].\n"
    ));
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<w:numPr>").count(), 4);
    let numbering = w.xml("word/numbering.xml");
    assert!(numbering.contains("w:val=\"bullet\""));
    assert!(numbering.contains("w:val=\"decimal\"") && numbering.contains("w:val=\"%1.\""));
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("<w:tblHeader/>").count(), 1);
    assert_eq!(xml.matches("<w:footnoteReference").count(), 1);
    let entries = word::texts(&w.part_paragraphs("word/footnotes.xml"));
    assert!(entries.iter().any(|t| t == " The note."), "{entries:?}");
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
}

#[test]
fn a_repeated_footnote_is_a_field_to_its_first_mark() {
    let w = render(&format!(
        "{PAGE}A#footnote(<x>) then B#footnote[Shared.] <x> and C#footnote[Other.].\n\n\
         #place(bottom + right, dy: -40pt)[Placed#footnote(<x>)]\n\nEnd.\n"
    ));
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<w:footnoteReference").count(), 2);
    let entries: Vec<String> = word::texts(&w.part_paragraphs("word/footnotes.xml"))
        .into_iter()
        .filter(|t| !t.trim().is_empty())
        .collect();
    assert_eq!(entries, [" Shared.", " Other."]);
    let name = xml
        .split("<w:bookmarkStart ")
        .nth(1)
        .and_then(|s| s.split("w:name=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .expect("a bookmark on the first mark");
    let marked = xml
        .split(&format!("w:name=\"{name}\"/>"))
        .nth(1)
        .expect("marked");
    let end = marked.find("<w:bookmarkEnd").expect("the bookmark ends");
    assert!(marked[..end].contains("<w:footnoteReference"));
    assert_eq!(xml.matches(&format!("NOTEREF {name} ")).count(), 2);
    assert!(!w.has("docx::footnote_frozen"), "{:?}", w.codes);
}

#[test]
fn page_setup_chrome_and_numbers_become_section_properties_and_fields() {
    let w = render(&format!("{PAGE}one\n#pagebreak()\ntwo\n"));
    let xml = w.xml("word/document.xml");
    assert!(xml.contains("w:w=\"6000\" w:h=\"6000\""), "page size");
    assert!(xml.contains("w:top=\"600\""), "margins");
    assert!(xml.contains("<w:pageBreakBefore/>"));
    assert!(xml.contains("<w:pgNumType w:fmt=\"decimal\"/>"));
    let header = w.xml("word/header1.xml");
    assert!(header.contains("Head"));
    let footer = w.xml("word/footer1.xml");
    assert!(footer.contains("PAGE"), "{footer}");
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
}

#[test]
fn every_fixture_exports_with_all_its_text_placed() {
    for (name, quill, data) in common::typst_fixture_documents() {
        let w = word::render_data(&quill, &data);
        assert!(
            !w.has("docx::ink_dropped") && !w.has("docx::probes_disabled"),
            "{name}: {:?}",
            w.warnings
        );
        for (part, _) in &w.parts {
            if part.ends_with(".xml") || part.ends_with(".rels") {
                roxmltree::Document::parse(&w.xml(part))
                    .unwrap_or_else(|e| panic!("{name} {part}: {e}"));
            }
        }
    }
}

#[test]
fn a_highlight_rule_and_picture_keep_their_ink() {
    let w = render(&format!(
        "{PAGE}Before #highlight(fill: blue)[blue] and #box(circle(radius: 3pt, fill: red)) after.\n\
         #line(length: 100%)\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(
        xml.contains("w:fill=\"0074D9\""),
        "the highlight's own fill"
    );
    assert!(xml.contains("<w:pBdr><w:bottom"), "the rule is a border");
    let texts = w.texts();
    assert!(
        texts.iter().any(|t| t == "Before blue and  after."),
        "{texts:?}"
    );
    assert!(
        xml.contains("<wp:inline"),
        "the circle is a picture in its paragraph"
    );
    assert!(!w.media("").is_empty());
    assert!(w.has("docx::rasterized"), "{:?}", w.codes);
    assert!(
        !w.has("docx::ink_dropped") && !w.has("docx::shape_dropped"),
        "{:?}",
        w.codes
    );
}

#[test]
fn a_row_breaks_across_pages_in_word_where_it_does_in_typst() {
    let w = render(
        "#set page(width: 200pt, height: 200pt, margin: 20pt)\n\
         #table(columns: 2, rows: (auto, auto, 20pt, auto),\n\
         table.header[H][H], [Short], [#lorem(60)], [fixed], [row],\n\
         table.cell(breakable: false)[whole], [row],\n\
         ..([held], [tight]).map(block.with(breakable: false)),\n\
         block(breakable: false)[loose], [row])\n\
         #block(breakable: false, table(columns: 1, [kept]))\n",
    );
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let rows: Vec<(String, bool)> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "tr")
        .map(|tr| {
            let first = tr
                .descendants()
                .find(|n| n.tag_name().name() == "tc")
                .unwrap();
            let text = first
                .descendants()
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text())
                .collect();
            let split = tr.descendants().any(|n| n.tag_name().name() == "cantSplit");
            (text, split)
        })
        .collect();
    let kept = |t: &str| rows.iter().find(|r| r.0 == t).map(|r| r.1);
    assert_eq!(kept("H"), Some(true), "{rows:?}");
    assert_eq!(kept("Short"), Some(false), "{rows:?}");
    assert_eq!(kept("fixed"), Some(true), "{rows:?}");
    assert_eq!(kept("whole"), Some(true), "{rows:?}");
    assert_eq!(kept("held"), Some(true), "{rows:?}");
    assert_eq!(kept("loose"), Some(false), "{rows:?}");
    assert_eq!(kept("kept"), Some(true), "{rows:?}");
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
}

#[test]
fn hints_number_paragraphs_live_and_name_their_roles_tabs_chrome_keep_and_font() {
    let quill = quillmark::quill_from_path(quillmark_fixtures::quills_path("numbered_letter"))
        .expect("loads");
    let example = quill.example_document().expect("an example");
    let data = quill
        .compile_checked(&example, common::test_date())
        .expect("data");
    let w = word::render_data(&quill, &data);
    let xml = w.xml("word/document.xml");
    let texts = w.texts();
    assert!(
        texts.contains(&"This is the last one.".to_string()),
        "{texts:?}"
    );
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("2.") || t.starts_with("a.")),
        "{texts:?}"
    );
    assert_eq!(
        w.par("This is the last one.").style.as_deref(),
        Some("LetterParagraph1")
    );
    assert_eq!(
        w.par("A sub-paragraph sits under its parent, as the branch sits under us.")
            .style
            .as_deref(),
        Some("LetterParagraph2")
    );
    let numbering = w.xml("word/numbering.xml");
    assert!(
        numbering.contains("<w:lvlText w:val=\"%1.  \"/>"),
        "{numbering}"
    );
    assert!(numbering.contains("<w:numFmt w:val=\"lowerLetter\"/><w:pStyle w:val=\"LetterParagraph2\"/><w:suff w:val=\"nothing\"/><w:lvlText w:val=\"%2.  \"/>"));
    assert_eq!(
        xml.matches("<w:numPr>").count(),
        0,
        "the number comes from the level style"
    );

    assert_eq!(
        w.par("FROM:\tBirdorbs Head Office").style.as_deref(),
        Some("LetterHeading")
    );
    assert!(!xml.contains("<w:tbl>"), "a tabbed grid is not a table");
    let styles = w.xml("word/styles.xml");
    assert!(styles.contains("w:styleId=\"LetterHeading\"><w:name w:val=\"Letter Heading\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"LetterBody\"/>"), "{styles}");
    assert!(
        styles.contains("<w:tab w:val=\"left\" w:pos=\"1440\"/>"),
        "the label column's edge"
    );
    assert!(styles.contains("w:styleId=\"LetterBody\""));

    let header = w.xml("word/header1.xml");
    assert!(header.contains("NUMBERED LETTER"));
    assert!(!xml.contains("NUMBERED LETTER"));
    assert!(w.par("Respectfully,").keep_next);
    let fonts = w.xml("word/fontTable.xml");
    assert!(
        fonts.contains("<w:font w:name=\"Arial\"><w:altName w:val=\"Roboto\"/>"),
        "a hinted face with no clone is named as its alt: {fonts}"
    );
    assert!(!xml.contains("w:ascii=\"Roboto\""), "the runs name the alt");
    assert!(
        !w.codes.iter().any(|c| [
            "docx::font_not_embedded",
            "docx::hint_unknown",
            "docx::hint_unclosed",
            "docx::hint_unchecked",
            "docx::label_mismatch",
            "docx::ink_dropped"
        ]
        .contains(&c.as_str())),
        "{:?}",
        w.codes
    );
}

const BARE: &str = "#set page(width: 300pt, height: 300pt, margin: 30pt)\n";

#[test]
fn a_label_that_is_not_what_word_would_print_stays_printed_and_is_reported() {
    for (suffix, label) in [(". ", "3."), (") ", "1.")] {
        let w = render(&format!(
            "{BARE}#qm.hints.list(((format: \"decimal\", suffix: \"{suffix}\"),))[\n\
             #qm.hints.label(1)[{label}#h(4pt)]Printed.\n]\n"
        ));
        let texts = w.texts();
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with(label) && t.ends_with("Printed.")),
            "{texts:?}"
        );
        assert!(w.has("docx::label_mismatch"), "{:?}", w.codes);
    }
}

#[test]
fn an_unknown_hint_and_one_left_open_are_reported_and_cost_only_their_paragraph() {
    let w = render(&format!(
        "{BARE}#metadata((kind: \"__qm_hint__\", hint: \"mystery\"))<__qm_hint__>\
         Open #metadata((kind: \"__qm_hint__\", hint: \"role\", edge: \"open\", name: \"Lost\"))<__qm_hint__> here.\n\n\
         After it.\n"
    ));
    let texts = w.texts();
    assert!(texts.contains(&"After it.".to_string()), "{texts:?}");
    assert_eq!(w.par("After it.").style, None);
    assert!(w.has("docx::hint_unknown"), "{:?}", w.codes);
    assert!(w.has("docx::hint_unclosed"), "{:?}", w.codes);
}

#[test]
fn a_misspelt_or_mistyped_hint_fails_the_compile_with_its_message() {
    for (hint, message) in [
        (
            "#qm.hints.role(\"X\", nxt: \"Y\")[text]",
            "unexpected argument: nxt",
        ),
        (
            "#qm.hints.list(((suffix: [.]),))[text]",
            "hints.list level: suffix must be str, got content",
        ),
        (
            "#qm.hints.font(\"A\", alt: 3)",
            "hints.font: alt must be str, got int",
        ),
    ] {
        let plate = format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{BARE}{hint}\n");
        let quill = common::quill_with_plate(&common::yaml(""), &plate);
        let err = common::try_open(&quill, &json!({}))
            .and_then(|s| s.render(&RenderOptions::default().with_output_format(OutputFormat::PDF)))
            .err()
            .expect("a compile error");
        assert!(format!("{err:?}").contains(message), "{hint}: {err:?}");
    }
}

/// The strings of the helper's `#let {name} = ( .. )` table: its keys, or its
/// items where it has none.
fn helper_table(name: &str) -> Vec<String> {
    let src = include_str!("../../../quillmark-docx/src/from_typst/hints.typ");
    let from = src
        .find(&format!("#let {name} = ("))
        .unwrap_or_else(|| panic!("{name}"));
    let body = &src[from..];
    let body = &body[body.find('(').unwrap() + 1..body.find(")\n").unwrap()];
    body.split(',')
        .map(|item| item.split(':').next().unwrap().trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn every_level_field_and_format_the_helper_accepts_changes_the_word_numbering() {
    let numbering = |level: &str| {
        let w = render(&format!(
            "{BARE}#qm.hints.list(((suffix: \".\"), ({level})))[\n#qm.hints.label(1)[1.]Printed.\n]\n"
        ));
        assert!(!w.has("docx::hint_unknown"), "{:?}", w.codes);
        w.xml("word/numbering.xml")
    };
    let plain = numbering(":");
    let values = [
        ("format", "\"upper-roman\""),
        ("prefix", "\"(\""),
        ("suffix", "\")\""),
        ("underline", "true"),
        ("visible", "false"),
        ("indent", "36pt"),
    ];
    assert_eq!(
        helper_table("_level-fields"),
        values.map(|(field, _)| field.to_string()),
        "a level field the helper accepts has a value here"
    );
    for (field, value) in values {
        assert_ne!(numbering(&format!("{field}: {value}")), plain, "{field}");
    }
    let formats = helper_table("_formats");
    let written: std::collections::BTreeSet<String> = formats
        .iter()
        .map(|f| numbering(&format!("format: \"{f}\"")))
        .collect();
    assert_eq!(written.len(), formats.len(), "{formats:?}");
}

#[test]
fn an_outline_is_a_toc_field_over_its_entries_and_its_title_is_unlisted() {
    let w = render(&format!(
        "{PAGE}#outline()\n= Intro\nText.\n== Sub\n#pagebreak()\n= Second\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(
        xml.contains(
            "<w:instrText xml:space=\"preserve\"> TOC \\o \"1-9\" \\h \\z \\u </w:instrText>"
        ),
        "{xml}"
    );
    assert!(!xml.contains("w:fldLock"));
    assert_eq!(
        xml.matches("<w:hyperlink w:anchor=\"_Ref").count(),
        3,
        "{xml}"
    );
    assert_eq!(xml.matches("<w:bookmarkStart").count(), 3, "{xml}");
    assert_eq!(w.par("Contents").style.as_deref(), Some("UnlistedHeading1"));
    let texts = w.texts();
    assert!(
        texts.contains(&"Intro\t1".to_string()) && texts.contains(&"Second\t2".to_string()),
        "{texts:?}"
    );
    assert_eq!(w.par("Sub\t1").style.as_deref(), Some("TOC2"));
    assert_eq!(
        xml.matches("<w:tab w:val=\"right\" w:leader=\"dot\"")
            .count(),
        3
    );
    let styles = w.xml("word/styles.xml");
    assert!(styles.contains("<w:name w:val=\"toc 2\"/>"));
    let unlisted = styles
        .split("<w:style ")
        .find(|s| s.contains("w:styleId=\"UnlistedHeading1\""))
        .expect("the unlisted style");
    assert!(
        unlisted.contains("<w:keepNext/>") && !unlisted.contains("outlineLvl"),
        "{unlisted}"
    );
    assert!(
        !w.has("docx::toc_frozen") && !w.has("docx::ink_dropped"),
        "{:?}",
        w.codes
    );
}

#[test]
fn a_document_the_probes_would_move_keeps_its_text_and_its_pages_setup() {
    let w = word::render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, columns: 2)\n\
         = Heading\n\
         One two three four five #linebreak(justify: true) six seven.\n\n\
         A second paragraph.\n",
    );
    assert!(w.has("docx::probes_disabled"), "{:?}", w.codes);
    assert!(!w.has("docx::margins_assumed"), "{:?}", w.codes);
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let page = &w.sections()[0];
    assert_eq!((page.margin_left, page.columns), (600, Some(2)));
    let body = w.body();
    assert_eq!(body.len(), 3, "{:?}", word::texts(&body));
    assert_eq!(body[0].style.as_deref(), Some("Heading1"));
}

#[test]
fn word_numbers_the_lines_typst_numbers_in_typsts_face() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 40pt)\n\
         #set par.line(numbering: n => text(7pt)[#n])\n\
         #line(length: 100%)\n\
         #align(center, block[Author \\ Affiliation])\n\
         A paragraph after the rule.\n",
    );
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let suppressed: Vec<bool> = doc
        .descendants()
        .filter(|n| n.has_tag_name((word::W, "p")))
        .map(|p| {
            p.descendants()
                .any(|n| n.has_tag_name((word::W, "suppressLineNumbers")))
        })
        .collect();
    let texts = w.texts();
    assert_eq!(texts.len(), suppressed.len());
    for (t, s) in texts.iter().zip(&suppressed) {
        assert_eq!(
            *s,
            t.trim().is_empty(),
            "{t:?} is numbered as Typst numbers it"
        );
    }
    assert!(
        suppressed.contains(&true),
        "the rule is a paragraph: {texts:?}"
    );
    let styles = w.xml("word/styles.xml");
    let at = styles
        .find("w:styleId=\"LineNumber\"")
        .expect("a line number style");
    assert!(
        styles[at..]
            .split("</w:style>")
            .next()
            .unwrap()
            .contains("<w:sz w:val=\"14\"/>")
    );
}
