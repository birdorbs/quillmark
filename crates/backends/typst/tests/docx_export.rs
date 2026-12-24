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
            "schema:\n  main:\n    fields:\n      prose: { type: richtext, shape: blocks }\n",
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
fn margin_line_numbers_are_words_own_line_numbering() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt)\n\
         #set par.line(numbering-scope: \"page\")\n\
         #box[Unnumbered title]\n\n\
         #set par.line(numbering: \"1\")\n\
         A paragraph long enough that Typst sets it over several lines, each \
         with its number in the left margin, and on across a page break so \
         that the numbers there count from one again, as the scope says. More \
         words run it on to another line and then another one after that.\n",
    );
    let xml = w.xml("word/document.xml");
    let texts = w.texts();
    assert!(
        texts.iter().all(|t| t.parse::<u32>().is_err()),
        "no number is text: {texts:?}"
    );
    for (name, bytes) in &w.parts {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains("txbxContent"),
            "no number is a text box: {name}"
        );
    }
    assert!(
        xml.contains("<w:lnNumType w:countBy=\"1\"") && xml.contains("w:restart=\"newPage\""),
        "{xml}"
    );
    let title = xml.find("Unnumbered title").expect("title");
    let suppressed = xml[..title].rfind("<w:suppressLineNumbers/>");
    assert!(
        suppressed > xml[..title].rfind("<w:p>"),
        "the title is not numbered"
    );
    assert_eq!(xml.matches("<w:suppressLineNumbers/>").count(), 1);
    assert!(!w.has("docx::unstructured_text"), "{:?}", w.codes);
}

#[test]
fn a_stacks_spaced_lines_keep_a_line_pitch_and_room_for_an_overflowing_word() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #grid(columns: (40pt, 1fr),\n\
           pad(right: 30pt, align(right, stack([present], v(60pt), [2010]))),\n\
           [Body text beside the dates.])\n\
         #grid(columns: (40pt, 1fr), [present], [A label alone.])\n",
    );
    let body = w.body();
    assert!(
        body.iter().any(|p| p.text == "2010"),
        "a line set apart is its own paragraph"
    );
    for p in body.iter().filter(|p| p.text == "present") {
        assert!(p.line.unwrap() < 400, "a line pitch, not the gap");
    }
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let first_cell = doc.descendants().find(|n| n.tag_name().name() == "tcW");
    let width = first_cell.and_then(|n| n.attribute((word::W, "w")));
    let width: i64 = width.expect("a cell's width").parse().unwrap();
    let first = w.par("present");
    let room = width - first.ind_left.unwrap_or(0) - first.ind_right.unwrap_or(0);
    assert!(
        room > 600,
        "room for the word Typst lets overflow: {room} twips"
    );
    let beside = w.par("Body text beside the dates.");
    assert!(beside.space_before.unwrap_or(0) < 100);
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
fn a_rounded_highlight_is_its_texts_shading_alone() {
    let w = render(&format!(
        "{PAGE}Only the #highlight(radius: 2pt, fill: luma(230))[title and *bold* part] here.\n"
    ));
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("w:fill=\"E6E6E6\"").count(), 3, "{xml}");
    assert!(!xml.contains("<w:drawing>"), "{xml}");
    assert!(w.media("").is_empty());
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
}

#[test]
fn a_weight_only_a_picture_shows_is_not_reported_as_flattened() {
    let flattened = |text: &str| {
        let w = render(&format!(
            "#set page(width: 300pt, height: 300pt)\n{text}\n\nBody.\n"
        ));
        w.has("docx::font_weight_flattened")
    };
    let medium = "#text(weight: 500)[Stamp]";
    assert!(flattened(medium));
    assert!(!flattened(&format!("#rotate(20deg)[{medium}]")));
}

/// A static face prints at the one weight it has, whatever Word calls it.
#[test]
fn a_static_face_at_its_own_weight_is_not_reported_as_flattened() {
    let semibold = std::fs::read(
        quillmark_fixtures::quills_path("invoice").join("assets/fonts/Figtree-SemiBold.ttf"),
    )
    .expect("read Figtree");
    let quill = common::quill(
        &common::yaml(""),
        &[
            (
                "plate.typ",
                b"#text(font: \"Figtree\", weight: 600)[Heavy.]\n",
            ),
            ("assets/fonts/Figtree-SemiBold.ttf", &semibold),
        ],
    );
    let w = word::render_quill(&quill);
    assert_eq!(w.texts(), ["Heavy."]);
    assert!(w.codes.is_empty(), "{:?}", w.codes);
}

/// The parts whose names start with `prefix`.
fn named(w: &word::Word, prefix: &str) -> Vec<String> {
    let names = w.parts.iter().map(|(name, _)| name);
    names
        .filter(|name| name.starts_with(prefix))
        .map(|name| w.xml(name))
        .collect()
}

#[test]
fn measured_pitch_distances_tables_and_a_first_page_float() {
    let w = render(&format!(
        "{PAGE}A paragraph with words enough that it wraps onto a second line of text here.\n\n\
         One line.\n\n\
         #table(columns: (auto, 1fr), fill: (x, y) => if y == 0 {{ gray }}, stroke: 0.5pt + red,\n\
         [Key], [Value])\n\
         #place(bottom, float: true)[Reserved band]\n"
    ));
    let xml = w.xml("word/document.xml");
    let lines: std::collections::BTreeSet<i64> = w
        .body()
        .iter()
        .filter(|p| !p.in_table && !p.runs.is_empty())
        .filter_map(|p| p.line)
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "a one-line paragraph takes the stride of its face: {lines:?}"
    );
    assert!(
        xml.contains("w:header=\"209\""),
        "the header's line starts where Typst sets it"
    );
    assert!(w.par("One line.").space_after.is_some_and(|v| v > 0));
    assert!(xml.contains("w:fill=\"AAAAAA\""), "the header row's fill");
    assert!(
        xml.contains("<w:tcBorders><w:top w:val=\"single\" w:sz=\"4\""),
        "{xml}"
    );
    assert_eq!(
        xml.matches("<w:noWrap/>").count(),
        1,
        "the auto column does not wrap"
    );
    assert!(xml.contains("<w:titlePg/>"));
    let footers = named(&w, "word/footer").concat();
    assert!(
        footers.contains("Reserved band"),
        "the float sits in the first-page footer"
    );
    assert!(!xml.contains("Reserved band"));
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
         table.cell(breakable: false)[whole], [row])\n\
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
fn a_level_with_no_indent_takes_its_first_labels_place() {
    let w = render(&format!(
        "{BARE}#qm.hints.list(((format: \"decimal\", suffix: \". \"),))[\n\
         #h(36pt)#qm.hints.label(1)[1.#h(4pt)]Indented.\n]\n"
    ));
    let numbering = w.xml("word/numbering.xml");
    assert!(numbering.contains("w:firstLine=\"720\""), "{numbering}");
    let xml = w.xml("word/document.xml");
    assert!(!xml.contains("<w:ind "), "the level carries it: {xml}");
}

#[test]
fn a_printed_label_in_a_drawn_enum_is_not_numbered_twice() {
    let w = render(&format!(
        "{BARE}#show enum: it => qm.hints.list(((format: \"decimal\", suffix: \". \"),), {{\n\
         for item in it.children {{ block[#qm.hints.label(1)[#(if it.start == auto {{ 1 }} else {{ it.start }}).#h(4pt)]#item.body] }}\n\
         }})\n\
         + First.\n\nBetween.\n\n#enum(start: 3)[Third.]\n"
    ));
    let xml = w.xml("word/document.xml");
    let texts = w.texts();
    assert!(texts.contains(&"First.".to_string()), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("3.") && t.ends_with("Third.")),
        "{texts:?}"
    );
    assert_eq!(
        xml.matches("<w:numPr>").count(),
        0,
        "the live number comes from the level style, and a printed one has none: {xml}"
    );
    assert!(w.has("docx::label_mismatch"), "{:?}", w.codes);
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
fn an_outline_entry_set_as_a_grid_keeps_its_text_its_contents_style_and_its_link() {
    for grid in [
        "columns: (auto, 1fr, auto), column-gutter: 1em, it.prefix(), it.body(), it.page()",
        "columns: (40pt, 1fr), it.prefix(), [#it.body()#box(width: 1fr, repeat[.])#it.page()]",
    ] {
        let w = render(&format!(
            "{PAGE}#set heading(numbering: \"1.\")\n\
             #show outline.entry: it => link(it.element.location(), grid({grid}))\n\
             #outline()\n= Alpha\nText.\n#pagebreak()\n== Beta\n"
        ));
        let entry = |style: &str, text: &str| {
            let of_style = |p: &word::Par| p.style.as_deref() == Some(style);
            w.body()
                .iter()
                .any(|p| of_style(p) && p.text.contains(text))
        };
        assert!(entry("TOC1", "Alpha"), "{grid}: {:?}", w.texts());
        assert!(entry("TOC2", "Beta"), "{grid}: {:?}", w.texts());
        let xml = w.xml("word/document.xml");
        assert_eq!(
            xml.matches("<w:hyperlink w:anchor=\"_Ref").count(),
            2,
            "{xml}"
        );
    }
}

#[test]
fn an_unlisted_heading_keeps_its_outline_level_where_no_outline_collects_it() {
    let w = render(&format!(
        "{PAGE}#heading(outlined: false)[Projects]\nText.\n"
    ));
    let styles = w.xml("word/styles.xml");
    let unlisted = styles
        .split("<w:style ")
        .find(|s| s.contains("w:styleId=\"UnlistedHeading1\""))
        .expect("the unlisted style");
    assert!(
        unlisted.contains("<w:outlineLvl w:val=\"0\"/>"),
        "{unlisted}"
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
fn colour_gutters_and_justified_breaks_keep_their_look_in_word() {
    let w = render(
        "#set page(width: 300pt, height: 200pt)\n\
         #set par(justify: true)\n\
         #text(fill: oklch(rgb(\"#c0392b\")))[Warm] \\\n Next line.\n\n\
         #table(columns: 2, column-gutter: 20pt, stroke: none, inset: 0pt, [A], [B])\n",
    );
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let colour = doc
        .descendants()
        .find(|n| n.tag_name().name() == "color")
        .and_then(|n| n.attributes().find(|a| a.name() == "val"))
        .map(|a| a.value().to_string())
        .expect("a coloured run");
    let channels: Vec<i32> = (0..3)
        .map(|i| i32::from_str_radix(&colour[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    for (got, want) in channels.iter().zip([0xc0, 0x39, 0x2b]) {
        assert!(
            (got - want).abs() <= 1,
            "an oklch fill is written as sRGB: {colour}"
        );
    }
    let first_cell_right = doc
        .descendants()
        .find(|n| n.tag_name().name() == "tcMar")
        .and_then(|m| m.children().find(|c| c.tag_name().name() == "right"))
        .and_then(|r| r.attributes().find(|a| a.name() == "w").map(|a| a.value()))
        .expect("a cell margin");
    assert_eq!(
        first_cell_right, "400",
        "the 20pt gutter keeps the first column's text off the second"
    );
    assert!(
        w.xml("word/settings.xml")
            .contains("doNotExpandShiftReturn"),
        "a justified line that ends in a line break is not stretched"
    );
}

#[test]
fn a_blocks_bottom_line_is_padded_from_words_line_box() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #block(width: 100%, stroke: (bottom: 0.75pt), inset: (bottom: 3pt))[Heading]\n\
         Body text after the heading.\n",
    );
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let bottom = doc
        .descendants()
        .find(|n| {
            n.tag_name().name() == "bottom"
                && n.parent()
                    .is_some_and(|p| p.has_tag_name((word::W, "pBdr")))
        })
        .expect("the block's line is a border");
    let space: u32 = bottom
        .attribute((word::W, "space"))
        .expect("a padding")
        .parse()
        .unwrap();
    assert!(
        space < 3,
        "Word pads from the line box's bottom, below Typst's text: {space}"
    );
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

#[test]
fn word_shows_every_fifth_line_number_where_typst_does() {
    let w = render(
        "#set page(width: 300pt, height: 400pt, margin: 40pt)\n\
         #set par.line(numbering: n => if calc.rem(n, 5) == 0 [#n])\n\
         #lorem(150)\n",
    );
    let xml = w.xml("word/document.xml");
    assert!(xml.contains("<w:lnNumType w:countBy=\"5\""), "{xml}");
}

#[test]
fn a_first_page_foot_float_keeps_its_clearance_from_words_body() {
    let footer_line = |clearance: &str| -> u32 {
        let w = render(&format!(
            "#set page(width: 300pt, height: 400pt, margin: 40pt)\n\
             #place(bottom, float: true, clearance: {clearance})[#line(length: 30%) Note]\n\
             {}\n",
            "Words that run on over many lines of the page. ".repeat(40)
        ));
        let footer = w.xml("word/footer1.xml");
        let at = footer.find("w:line=\"").expect("a spacer line") + 8;
        footer[at..footer[at..].find('"').unwrap() + at]
            .parse()
            .unwrap()
    };
    let (tight, clear) = (footer_line("0pt"), footer_line("40pt"));
    assert!(clear >= tight + 20 * 25, "{tight} {clear}");
}

#[test]
fn a_small_line_under_a_large_one_in_a_block_keeps_its_own_line_height() {
    let w = render(
        "#set page(width: 400pt, height: 300pt, margin: 30pt)\n\
         #block(table(columns: 1fr, inset: 0pt, stroke: none, row-gutter: 4mm,\n\
           text(32pt)[Mark Downscott],\n\
           text(10pt, style: \"italic\")[A one-line summary]))\n",
    );
    let xml = w.xml("word/document.xml");
    let at = xml.find("A one-line summary").expect("the summary");
    let spacing = xml[..at].rfind("w:line=\"").expect("a line height") + 8;
    let line: u32 = xml[spacing..spacing + xml[spacing..].find('"').unwrap()]
        .parse()
        .unwrap();
    assert!(line < 20 * 18, "{line}");
}

#[test]
fn a_page_number_in_the_header_of_a_document_the_probes_would_move_is_a_page_field() {
    let w = word::render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, header: context if here().page() > 1 [Title #h(1fr) #counter(page).display()])\n\
         = Heading\n\
         One two three four five #linebreak(justify: true) six seven.\n\n\
         #pagebreak()\nSecond.\n#pagebreak()\nThird.\n",
    );
    assert!(w.has("docx::probes_disabled"), "{:?}", w.codes);
    let headers = named(&w, "word/header");
    assert!(headers.iter().any(|h| h.contains(" PAGE ")), "{headers:?}");
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_header_number_that_is_not_each_pages_count_stays_text_where_its_page_carries_no_probe() {
    let w = word::render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, header: context if here().page() > 1 [Title #h(1fr) 3], \
         foreground: [], background: [])\n\
         = Heading\n#pagebreak()\nSecond.\n#pagebreak()\nThird.\n",
    );
    assert!(w.has("docx::margins_assumed"), "{:?}", w.codes);
    let headers = named(&w, "word/header");
    assert!(!headers.iter().any(|h| h.contains(" PAGE ")), "{headers:?}");
    assert!(headers.iter().any(|h| h.contains(">3<")), "{headers:?}");
}

/// The `w:pPr` of the first paragraph whose text is `text`.
fn par_props(xml: &str, text: &str) -> String {
    let at = xml
        .find(&format!(">{text}<"))
        .unwrap_or_else(|| panic!("{text}"));
    let start = xml[..at].rfind("<w:pPr>").expect("pPr");
    let end = start + xml[start..].find("</w:pPr>").expect("pPr end");
    xml[start..end].to_string()
}

#[test]
fn a_heading_a_show_rule_sets_as_text_in_a_box_keeps_the_box_and_its_alignment() {
    let w = render(&format!(
        "{PAGE}#{{\n\
         show text: set align(center)\n\
         show heading: it => text(weight: \"bold\", it.body)\n\
         rect(width: 100%, stroke: 0.7pt)[\n  #heading[Annexes]\n]\n\
         }}\nAfter.\n"
    ));
    let props = par_props(&w.xml("word/document.xml"), "Annexes");
    assert!(props.contains("<w:pBdr><w:top"), "{props}");
    assert!(props.contains("<w:jc w:val=\"center\"/>"), "{props}");
}

#[test]
fn space_that_opens_a_line_after_a_break_is_a_tab_to_where_typst_sets_the_text() {
    let w = render(&format!("{PAGE}State of Grace \\\n#h(80pt) § \\\nCounty\n"));
    let xml = w.xml("word/document.xml");
    let props = par_props(&xml, "State of Grace");
    assert!(
        props.contains("<w:tab w:val=\"left\" w:pos=\"1600\"/>"),
        "{props}"
    );
    let line = &xml[xml.find("<w:br/>").unwrap()..xml.find(">§<").unwrap()];
    assert!(line.contains("<w:tab/>"), "{line}");
}

#[test]
fn a_rule_along_a_column_typst_sizes_to_nothing_draws_nothing_in_word() {
    let w = render(&format!(
        "{PAGE}#table(columns: (auto, 1fr), stroke: (bottom: 0.6pt),\n\
         inset: (x, _) => if x == 0 {{ (left: -25pt, rest: 10pt) }} else {{ 10pt }},\n\
         [1], [Topic], [2], [Other])\n"
    ));
    let xml = w.xml("word/document.xml");
    let cell = |text: &str| {
        let at = xml.find(&format!(">{text}<")).expect(text);
        let start = xml[..at].rfind("<w:tcBorders>").expect("borders");
        xml[start..start + xml[start..].find("</w:tcBorders>").unwrap()].to_string()
    };
    assert!(
        cell("1").contains("<w:bottom w:val=\"nil\"/>"),
        "{}",
        cell("1")
    );
    assert!(
        cell("Topic").contains("<w:bottom w:val=\"single\""),
        "{}",
        cell("Topic")
    );
}
