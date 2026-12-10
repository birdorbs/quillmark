//! A DOCX render end to end: one package that carries the document's text.

use quillmark_core::backend::Backend;
use quillmark_core::types::{OutputFormat, RenderOptions};
use quillmark_typst::TypstBackend;
use serde_json::json;

mod common;
mod word;

/// Each part of the one artifact `plate` renders to as DOCX.
fn docx_parts(plate: &str, data: serde_json::Value) -> Vec<(String, Vec<u8>)> {
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  main:\n    fields:\n      prose: { type: richtext, shape: blocks }\n",
        ),
        plate,
    );
    let session = TypstBackend::default()
        .open(
            &quill,
            &data,
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("open");
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::Docx))
        .expect("render");
    assert_eq!(result.artifacts.len(), 1, "a DOCX render is one artifact");
    assert_eq!(result.artifacts[0].output_format, OutputFormat::Docx);
    word::unzip(&result.artifacts[0].bytes)
}

fn document_text(parts: &[(String, Vec<u8>)]) -> String {
    let (_, xml) = parts
        .iter()
        .find(|(n, _)| n == "word/document.xml")
        .expect("main part");
    let xml = String::from_utf8(xml.clone()).unwrap();
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    doc.descendants()
        .filter(|n| n.tag_name().name() == "t")
        .filter_map(|n| n.text())
        .collect()
}

#[test]
fn a_docx_render_carries_the_documents_text() {
    let parts = docx_parts(
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n#set page(width: 300pt, height: 200pt)\n#qm.data.prose\n",
        json!({ "prose": common::content("Hello *there* & welcome.") }),
    );
    assert!(document_text(&parts).contains("Hello there & welcome."));
}

fn part(parts: &[(String, Vec<u8>)], name: &str) -> String {
    let (_, xml) = parts
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("{name}"));
    String::from_utf8(xml.clone()).unwrap()
}

fn render(plate: &str) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let plate = format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}");
    let quill = common::quill_with_plate(&common::yaml(""), &plate);
    let session = TypstBackend::default()
        .open(
            &quill,
            &json!({}),
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("open");
    let result = session
        .render(&RenderOptions::default().with_output_format(OutputFormat::Docx))
        .expect("render");
    let codes = result
        .warnings
        .iter()
        .filter_map(|w| w.code.clone())
        .collect();
    (word::unzip(&result.artifacts[0].bytes), codes)
}

/// The `w:p` elements of `xml` with the text each holds.
fn paragraphs(xml: &str) -> Vec<(String, roxmltree::NodeId)> {
    let doc = roxmltree::Document::parse(xml).expect("well-formed");
    doc.descendants()
        .filter(|n| {
            n.tag_name().name() == "p" && n.ancestors().skip(1).all(|a| a.tag_name().name() != "p")
        })
        .map(|p| {
            let text: String = p
                .descendants()
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text())
                .collect();
            (text, p.id())
        })
        .collect()
}

const PAGE: &str =
    "#set page(width: 300pt, height: 300pt, margin: 30pt, numbering: \"1\", header: [Head])\n";

#[test]
fn a_wrapped_paragraph_is_one_word_paragraph_and_a_heading_takes_its_style() {
    let (parts, codes) = render(&format!(
        "{PAGE}= Title\nA paragraph with words enough that it wraps onto a second line of text \
         and then a third line here.\n\nLine one \\\nline two\n"
    ));
    let xml = part(&parts, "word/document.xml");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(texts.contains(&"Title".to_string()), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("A paragraph with") && t.ends_with("third line here.")),
        "{texts:?}"
    );
    assert!(texts.contains(&"Line oneline two".to_string()), "{texts:?}");
    assert!(xml.contains("<w:pStyle w:val=\"Heading1\"/>"));
    assert_eq!(xml.matches("<w:br/>").count(), 1);
    assert!(part(&parts, "word/styles.xml").contains("w:styleId=\"Heading1\""));
    assert!(part(&parts, "word/fontTable.xml").contains("<w:font w:name="));
    assert!(!codes.iter().any(|c| c == "docx::ink_dropped"), "{codes:?}");
}

#[test]
fn lists_tables_and_footnotes_lower_to_their_word_structures() {
    let (parts, codes) = render(&format!(
        "{PAGE}- one\n- two\n\n+ first\n+ second\n\n\
         #table(columns: 2, table.header[H1][H2], [a], [b])\nNoted#footnote[The note.].\n"
    ));
    let xml = part(&parts, "word/document.xml");
    assert_eq!(xml.matches("<w:numPr>").count(), 4);
    let numbering = part(&parts, "word/numbering.xml");
    assert!(numbering.contains("w:val=\"bullet\""));
    assert!(numbering.contains("w:val=\"decimal\"") && numbering.contains("w:val=\"%1.\""));
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("<w:tblHeader/>").count(), 1);
    assert_eq!(xml.matches("<w:footnoteReference").count(), 1);
    let notes = part(&parts, "word/footnotes.xml");
    let entry: Vec<String> = paragraphs(&notes).into_iter().map(|p| p.0).collect();
    assert!(entry.iter().any(|t| t == " The note."), "{entry:?}");
    assert!(!codes.iter().any(|c| c == "docx::ink_dropped"), "{codes:?}");
}

#[test]
fn a_repeated_footnote_is_a_field_to_its_first_mark() {
    let (parts, codes) = render(&format!(
        "{PAGE}A#footnote(<x>) then B#footnote[Shared.] <x> and C#footnote[Other.].\n\n\
         #place(bottom + right, dy: -40pt)[Placed#footnote(<x>)]\n\nEnd.\n"
    ));
    let xml = part(&parts, "word/document.xml");
    assert_eq!(xml.matches("<w:footnoteReference").count(), 2);
    let notes = part(&parts, "word/footnotes.xml");
    let entries: Vec<String> = paragraphs(&notes)
        .into_iter()
        .map(|p| p.0)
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
    assert!(
        !codes.iter().any(|c| c == "docx::footnote_frozen"),
        "{codes:?}"
    );
}

#[test]
fn page_setup_chrome_and_numbers_become_section_properties_and_fields() {
    let (parts, codes) = render(&format!("{PAGE}one\n#pagebreak()\ntwo\n"));
    let xml = part(&parts, "word/document.xml");
    assert!(xml.contains("w:w=\"6000\" w:h=\"6000\""), "page size");
    assert!(xml.contains("w:top=\"600\""), "margins");
    assert!(xml.contains("<w:pageBreakBefore/>"));
    assert!(xml.contains("<w:pgNumType w:fmt=\"decimal\"/>"));
    let header = part(&parts, "word/header1.xml");
    assert!(header.contains("Head"));
    let footer = part(&parts, "word/footer1.xml");
    assert!(footer.contains("PAGE"), "{footer}");
    assert!(!codes.iter().any(|c| c == "docx::ink_dropped"), "{codes:?}");
}

#[test]
fn margin_line_numbers_are_words_own_line_numbering() {
    let (parts, codes) = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt)\n\
         #set par.line(numbering-scope: \"page\")\n\
         #box[Unnumbered title]\n\n\
         #set par.line(numbering: \"1\")\n\
         A paragraph long enough that Typst sets it over several lines, each \
         with its number in the left margin, and on across a page break so \
         that the numbers there count from one again, as the scope says. More \
         words run it on to another line and then another one after that.\n",
    );
    let xml = part(&parts, "word/document.xml");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(
        texts.iter().all(|t| t.parse::<u32>().is_err()),
        "no number is text: {texts:?}"
    );
    for (name, bytes) in &parts {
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
    assert!(
        !codes.iter().any(|c| c == "docx::unstructured_text"),
        "{codes:?}"
    );
}

#[test]
fn a_stacks_spaced_lines_keep_a_line_pitch_and_room_for_an_overflowing_word() {
    let (parts, _) = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #grid(columns: (40pt, 1fr),\n\
           pad(right: 30pt, align(right, stack([present], v(60pt), [2010]))),\n\
           [Body text beside the dates.])\n\
         #grid(columns: (40pt, 1fr), [present], [A label alone.])\n",
    );
    let xml = part(&parts, "word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let pars = paragraphs(&xml);
    let props = |text: &str| {
        let (_, id) = pars.iter().find(|(t, _)| t == text).expect(text);
        doc.get_node(*id).unwrap()
    };
    let twips = |p: roxmltree::Node, tag: &str, attr: &str| -> Option<i64> {
        p.descendants()
            .find(|n| n.tag_name().name() == tag)?
            .attributes()
            .find(|a| a.name() == attr)?
            .value()
            .parse()
            .ok()
    };
    assert!(
        pars.iter().any(|(t, _)| t == "2010"),
        "a line set apart is its own paragraph"
    );
    for p in pars.iter().filter(|(t, _)| t == "present") {
        let p = doc.get_node(p.1).unwrap();
        assert!(
            twips(p, "spacing", "line").unwrap() < 400,
            "a line pitch, not the gap"
        );
    }
    let first = props("present");
    let cell = first
        .ancestors()
        .find(|n| n.tag_name().name() == "tc")
        .expect("a cell");
    let room = twips(cell, "tcW", "w").unwrap()
        - twips(first, "ind", "left").unwrap_or(0)
        - twips(first, "ind", "right").unwrap_or(0);
    assert!(
        room > 600,
        "room for the word Typst lets overflow: {room} twips"
    );
    assert!(twips(props("Body text beside the dates."), "spacing", "before").unwrap_or(0) < 100);
}

#[test]
fn every_fixture_exports_with_all_its_text_placed() {
    for (name, quill, data) in common::typst_fixture_documents() {
        let session = TypstBackend::default()
            .open(
                &quill,
                &data,
                common::test_date(),
                quillmark_core::attachment::Attachments::new(),
            )
            .expect("open");
        let result = session
            .render(&RenderOptions::default().with_output_format(OutputFormat::Docx))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let codes: Vec<_> = result
            .warnings
            .iter()
            .filter_map(|w| w.code.clone())
            .collect();
        assert!(
            !codes
                .iter()
                .any(|c| c == "docx::ink_dropped" || c == "docx::probes_disabled"),
            "{name}: {:?}",
            result.warnings
        );
        let parts = word::unzip(&result.artifacts[0].bytes);
        for (n, bytes) in &parts {
            if n.ends_with(".xml") || n.ends_with(".rels") {
                let s = String::from_utf8(bytes.clone()).unwrap();
                roxmltree::Document::parse(&s).unwrap_or_else(|e| panic!("{name} {n}: {e}"));
            }
        }
    }
}

#[test]
fn a_highlight_rule_and_picture_keep_their_ink() {
    let (parts, codes) = render(&format!(
        "{PAGE}Before #highlight(fill: blue)[blue] and #box(circle(radius: 3pt, fill: red)) after.\n\
         #line(length: 100%)\n"
    ));
    let xml = part(&parts, "word/document.xml");
    assert!(
        xml.contains("w:fill=\"0074D9\""),
        "the highlight's own fill"
    );
    assert!(xml.contains("<w:pBdr><w:bottom"), "the rule is a border");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(
        texts.iter().any(|t| t == "Before blue and  after."),
        "{texts:?}"
    );
    assert!(
        xml.contains("<wp:inline"),
        "the circle is a picture in its paragraph"
    );
    assert!(parts.iter().any(|(n, _)| n.starts_with("word/media/")));
    assert!(codes.iter().any(|c| c == "docx::rasterized"), "{codes:?}");
    assert!(
        !codes
            .iter()
            .any(|c| c == "docx::ink_dropped" || c == "docx::shape_dropped"),
        "{codes:?}"
    );
}

#[test]
fn a_rounded_highlight_is_its_texts_shading_alone() {
    let (parts, codes) = render(&format!(
        "{PAGE}Only the #highlight(radius: 2pt, fill: luma(230))[title and *bold* part] here.\n"
    ));
    let xml = part(&parts, "word/document.xml");
    assert_eq!(xml.matches("w:fill=\"E6E6E6\"").count(), 3, "{xml}");
    assert!(!xml.contains("<w:drawing>"), "{xml}");
    assert!(!parts.iter().any(|(n, _)| n.starts_with("word/media/")));
    assert!(!codes.iter().any(|c| c == "docx::rasterized"), "{codes:?}");
}

#[test]
fn measured_pitch_distances_tables_and_a_first_page_float() {
    let (parts, codes) = render(&format!(
        "{PAGE}A paragraph with words enough that it wraps onto a second line of text here.\n\n\
         One line.\n\n\
         #table(columns: (auto, 1fr), fill: (x, y) => if y == 0 {{ gray }}, stroke: 0.5pt + red,\n\
         [Key], [Value])\n\
         #place(bottom, float: true)[Reserved band]\n"
    ));
    let xml = part(&parts, "word/document.xml");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let lines: std::collections::BTreeSet<&str> = doc
        .descendants()
        .filter(|n| {
            n.tag_name().name() == "spacing"
                && n.parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .tag_name()
                    .name()
                    == "body"
                && n.parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .children()
                    .any(|r| r.tag_name().name() == "r")
        })
        .filter_map(|n| {
            n.attributes()
                .find(|a| a.name() == "line")
                .map(|a| a.value())
        })
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "a one-line paragraph takes the stride of its face: {lines:?}"
    );
    assert!(
        xml.contains("w:header=\"400\""),
        "the header sits at the margin less its ascent"
    );
    let before_table = paragraphs(&xml)
        .into_iter()
        .find(|p| p.0 == "One line.")
        .map(|p| p.1)
        .unwrap();
    let spacing = doc
        .get_node(before_table)
        .unwrap()
        .descendants()
        .find(|n| n.tag_name().name() == "spacing")
        .unwrap();
    assert!(
        spacing
            .attribute((NS_W, "after"))
            .is_some_and(|v| v.parse::<i32>().unwrap() > 0)
    );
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
    let footers: String = parts
        .iter()
        .filter(|(n, _)| n.starts_with("word/footer"))
        .map(|(_, b)| String::from_utf8_lossy(b).to_string())
        .collect();
    assert!(
        footers.contains("Reserved band"),
        "the float sits in the first-page footer"
    );
    assert!(!xml.contains("Reserved band"));
    assert!(
        !codes
            .iter()
            .any(|c| c == "docx::ink_dropped" || c == "docx::shape_dropped"),
        "{codes:?}"
    );
}

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

#[test]
fn a_row_breaks_across_pages_in_word_where_it_does_in_typst() {
    let (parts, codes) = render(
        "#set page(width: 200pt, height: 200pt, margin: 20pt)\n\
         #table(columns: 2, rows: (auto, auto, 20pt, auto),\n\
         table.header[H][H], [Short], [#lorem(60)], [fixed], [row],\n\
         table.cell(breakable: false)[whole], [row])\n\
         #block(breakable: false, table(columns: 1, [kept]))\n",
    );
    let xml = part(&parts, "word/document.xml");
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
    assert!(!codes.iter().any(|c| c == "docx::ink_dropped"), "{codes:?}");
}

fn fixture_parts(name: &str) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let quill = quillmark::quill_from_path(quillmark_fixtures::quills_path(name)).expect("loads");
    let doc = quill.example_document().expect("an example");
    let data = quill
        .compile_checked(&doc, common::test_date())
        .expect("data");
    let result = TypstBackend::default()
        .open(
            &quill,
            &data,
            common::test_date(),
            quillmark_core::attachment::Attachments::new(),
        )
        .expect("open")
        .render(&RenderOptions::default().with_output_format(OutputFormat::Docx))
        .expect("render");
    let codes = result
        .warnings
        .iter()
        .filter_map(|w| w.code.clone())
        .collect();
    (word::unzip(&result.artifacts[0].bytes), codes)
}

fn style_of(xml: &str, text: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(xml).unwrap();
    let (_, id) = paragraphs(xml).into_iter().find(|p| p.0 == text)?;
    doc.get_node(id)?
        .descendants()
        .find(|n| n.tag_name().name() == "pStyle")
        .and_then(|n| n.attribute((NS_W, "val")))
        .map(str::to_string)
}

#[test]
fn hints_number_paragraphs_live_and_name_their_roles_tabs_chrome_keep_and_font() {
    let (parts, codes) = fixture_parts("numbered_letter");
    let xml = part(&parts, "word/document.xml");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(
        texts.contains(&"The second paragraph is the last one.".to_string()),
        "{texts:?}"
    );
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("2.") || t.starts_with("a.")),
        "{texts:?}"
    );
    assert_eq!(
        style_of(&xml, "The second paragraph is the last one.").as_deref(),
        Some("LetterParagraph1")
    );
    assert_eq!(
        style_of(&xml, "A sub-paragraph sits under its parent\u{2019}s text.").as_deref(),
        Some("LetterParagraph2")
    );
    let numbering = part(&parts, "word/numbering.xml");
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

    let from = paragraphs(&xml)
        .into_iter()
        .find(|p| p.0 == "FROM:123 Example Office");
    assert!(from.is_some(), "the grid line is one paragraph: {texts:?}");
    assert_eq!(
        style_of(&xml, "FROM:123 Example Office").as_deref(),
        Some("LetterHeading")
    );
    assert!(!xml.contains("<w:tbl>"), "a tabbed grid is not a table");
    let styles = part(&parts, "word/styles.xml");
    assert!(styles.contains("w:styleId=\"LetterHeading\"><w:name w:val=\"Letter Heading\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"LetterBody\"/>"), "{styles}");
    assert!(
        styles.contains("<w:tab w:val=\"left\" w:pos=\"1440\"/>"),
        "the label column's edge"
    );
    assert!(styles.contains("w:styleId=\"LetterBody\""));

    let header = part(&parts, "word/header1.xml");
    assert!(header.contains("NUMBERED LETTER"));
    assert!(!xml.contains("NUMBERED LETTER"));
    let keep = paragraphs(&xml)
        .into_iter()
        .find(|p| p.0 == "Respectfully,")
        .unwrap()
        .1;
    let doc = roxmltree::Document::parse(&xml).unwrap();
    assert!(
        doc.get_node(keep)
            .unwrap()
            .descendants()
            .any(|n| n.tag_name().name() == "keepNext")
    );
    let fonts = part(&parts, "word/fontTable.xml");
    assert!(
        fonts.contains("<w:font w:name=\"Arial\"><w:altName w:val=\"Roboto\"/>"),
        "a hinted face with no clone is named as its alt: {fonts}"
    );
    assert!(!xml.contains("w:ascii=\"Roboto\""), "the runs name the alt");
    assert!(
        !codes.iter().any(|c| [
            "docx::font_not_embedded",
            "docx::hint_unknown",
            "docx::hint_unclosed",
            "docx::hint_unchecked",
            "docx::label_mismatch",
            "docx::ink_dropped"
        ]
        .contains(&c.as_str())),
        "{codes:?}"
    );
}

const HINTS: &str = "#let hints = qm.hints\n#set page(width: 300pt, height: 300pt, margin: 30pt)\n";

#[test]
fn a_label_that_is_not_what_word_would_print_stays_printed_and_is_reported() {
    for (suffix, label) in [(". ", "3."), (") ", "1.")] {
        let (parts, codes) = render(&format!(
            "{HINTS}#hints.list(((format: \"decimal\", suffix: \"{suffix}\"),))[\n\
             #hints.label(1)[{label}#h(4pt)]Printed.\n]\n"
        ));
        let xml = part(&parts, "word/document.xml");
        let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with(label) && t.ends_with("Printed.")),
            "{texts:?}"
        );
        assert!(
            codes.iter().any(|c| c == "docx::label_mismatch"),
            "{codes:?}"
        );
    }
}

#[test]
fn a_level_with_no_indent_takes_its_first_labels_place() {
    let (parts, _) = render(&format!(
        "{HINTS}#hints.list(((format: \"decimal\", suffix: \". \"),))[\n\
         #h(36pt)#hints.label(1)[1.#h(4pt)]Indented.\n]\n"
    ));
    let numbering = part(&parts, "word/numbering.xml");
    assert!(numbering.contains("w:firstLine=\"720\""), "{numbering}");
    let xml = part(&parts, "word/document.xml");
    assert!(!xml.contains("<w:ind "), "the level carries it: {xml}");
}

#[test]
fn a_printed_label_in_a_drawn_enum_is_not_numbered_twice() {
    let (parts, codes) = render(&format!(
        "{HINTS}#show enum: it => hints.list(((format: \"decimal\", suffix: \". \"),), {{\n\
         for item in it.children {{ block[#hints.label(1)[#(if it.start == auto {{ 1 }} else {{ it.start }}).#h(4pt)]#item.body] }}\n\
         }})\n\
         + First.\n\nBetween.\n\n#enum(start: 3)[Third.]\n"
    ));
    let xml = part(&parts, "word/document.xml");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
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
    assert!(
        codes.iter().any(|c| c == "docx::label_mismatch"),
        "{codes:?}"
    );
}

#[test]
fn an_unknown_hint_and_one_left_open_are_reported_and_cost_only_their_paragraph() {
    let (parts, codes) = render(&format!(
        "{HINTS}#metadata((kind: \"__qm_hint__\", hint: \"mystery\"))<__qm_hint__>\
         Open #metadata((kind: \"__qm_hint__\", hint: \"role\", edge: \"open\", name: \"Lost\"))<__qm_hint__> here.\n\n\
         After it.\n"
    ));
    let xml = part(&parts, "word/document.xml");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(texts.contains(&"After it.".to_string()), "{texts:?}");
    assert_eq!(style_of(&xml, "After it."), None);
    assert!(codes.iter().any(|c| c == "docx::hint_unknown"), "{codes:?}");
    assert!(
        codes.iter().any(|c| c == "docx::hint_unclosed"),
        "{codes:?}"
    );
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
        let plate = format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{HINTS}{hint}\n");
        let quill = common::quill_with_plate(&common::yaml(""), &plate);
        let err = TypstBackend::default()
            .open(
                &quill,
                &json!({}),
                common::test_date(),
                quillmark_core::attachment::Attachments::new(),
            )
            .and_then(|s| s.render(&RenderOptions::default().with_output_format(OutputFormat::Pdf)))
            .err()
            .expect("a compile error");
        assert!(format!("{err:?}").contains(message), "{hint}: {err:?}");
    }
}

/// The strings of the helper's `#let {name} = ( .. )` table: its keys, or its
/// items where it has none.
fn helper_table(name: &str) -> Vec<String> {
    let src = include_str!("../src/hints.typ");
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
        let (parts, codes) = render(&format!(
            "{HINTS}#hints.list(((suffix: \".\"), ({level})))[\n#hints.label(1)[1.]Printed.\n]\n"
        ));
        assert!(
            !codes.iter().any(|c| c == "docx::hint_unknown"),
            "{codes:?}"
        );
        part(&parts, "word/numbering.xml")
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
    let (parts, codes) = render(&format!(
        "{PAGE}#outline()\n= Intro\nText.\n== Sub\n#pagebreak()\n= Second\n"
    ));
    let xml = part(&parts, "word/document.xml");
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
    assert_eq!(
        style_of(&xml, "Contents").as_deref(),
        Some("UnlistedHeading1")
    );
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(
        texts.contains(&"Intro1".to_string()) && texts.contains(&"Second2".to_string()),
        "{texts:?}"
    );
    assert_eq!(style_of(&xml, "Sub1").as_deref(), Some("TOC2"));
    assert_eq!(
        xml.matches("<w:tab w:val=\"right\" w:leader=\"dot\"")
            .count(),
        3
    );
    let styles = part(&parts, "word/styles.xml");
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
        !codes
            .iter()
            .any(|c| c == "docx::toc_frozen" || c == "docx::ink_dropped"),
        "{codes:?}"
    );
}

#[test]
fn an_outline_entry_set_as_a_grid_keeps_its_contents_style_and_its_link() {
    let (parts, _) = render(&format!(
        "{PAGE}#set heading(numbering: \"1.\")\n\
         #show outline.entry: it => link(it.element.location(), \
         grid(columns: (auto, 1fr, auto), column-gutter: 1em, it.prefix(), it.body(), it.page()))\n\
         #outline()\n= Intro\nText.\n#pagebreak()\n= Second\n"
    ));
    let xml = part(&parts, "word/document.xml");
    assert_eq!(
        xml.matches("<w:pStyle w:val=\"TOC1\"/>").count(),
        2,
        "{xml}"
    );
    assert_eq!(
        xml.matches("<w:hyperlink w:anchor=\"_Ref").count(),
        2,
        "{xml}"
    );
}

#[test]
fn an_unlisted_heading_keeps_its_outline_level_where_no_outline_collects_it() {
    let (parts, _) = render(&format!(
        "{PAGE}#heading(outlined: false)[Projects]\nText.\n"
    ));
    let styles = part(&parts, "word/styles.xml");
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
fn an_outline_whose_page_numbers_carry_a_prefix_is_locked() {
    let (parts, codes) = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, numbering: (..n) => \"A-\" + str(n.pos().first()))\n\
         #outline()\n= Intro\n",
    );
    let xml = part(&parts, "word/document.xml");
    assert!(xml.contains("w:fldLock=\"1\""), "{xml}");
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
    assert!(texts.contains(&"IntroA-1".to_string()), "{texts:?}");
    assert!(codes.iter().any(|c| c == "docx::toc_frozen"), "{codes:?}");
}

#[test]
fn a_document_the_probes_would_move_is_read_without_them_and_keeps_its_text() {
    let w = word::render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         = Heading\n\
         One two three four five #linebreak(justify: true) six seven.\n\n\
         A second paragraph.\n",
    );
    assert!(w.has("docx::probes_disabled"), "{:?}", w.codes);
    assert!(w.has("docx::margins_assumed"), "{:?}", w.codes);
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let body = w.body();
    assert_eq!(body.len(), 3, "{:?}", word::texts(&body));
    assert_eq!(body[0].style.as_deref(), Some("Heading1"));
}

#[test]
fn colour_gutters_and_justified_breaks_keep_their_look_in_word() {
    let (parts, _) = render(
        "#set page(width: 300pt, height: 200pt)\n\
         #set par(justify: true)\n\
         #text(fill: oklch(rgb(\"#c0392b\")))[Warm] \\\n Next line.\n\n\
         #table(columns: 2, column-gutter: 20pt, stroke: none, inset: 0pt, [A], [B])\n",
    );
    let xml = part(&parts, "word/document.xml");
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
        part(&parts, "word/settings.xml").contains("doNotExpandShiftReturn"),
        "a justified line that ends in a line break is not stretched"
    );
}

#[test]
fn a_blocks_bottom_line_is_padded_from_words_line_box() {
    let (parts, _) = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #block(width: 100%, stroke: (bottom: 0.75pt), inset: (bottom: 3pt))[Heading]\n\
         Body text after the heading.\n",
    );
    let xml = part(&parts, "word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let bottom = doc
        .descendants()
        .find(|n| {
            n.tag_name().name() == "bottom"
                && n.parent().is_some_and(|p| {
                    p.has_tag_name((
                        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                        "pBdr",
                    ))
                })
        })
        .expect("the block's line is a border");
    let space: u32 = bottom
        .attribute((
            "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
            "space",
        ))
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
    let (parts, _) = render(
        "#set page(width: 300pt, height: 300pt, margin: 40pt)\n\
         #set par.line(numbering: n => text(7pt)[#n])\n\
         #line(length: 100%)\n\
         #align(center, block[Author \\ Affiliation])\n\
         A paragraph after the rule.\n",
    );
    let xml = part(&parts, "word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let suppressed: Vec<bool> = doc
        .descendants()
        .filter(|n| n.has_tag_name((w, "p")))
        .map(|p| {
            p.descendants()
                .any(|n| n.has_tag_name((w, "suppressLineNumbers")))
        })
        .collect();
    let texts: Vec<String> = paragraphs(&xml).into_iter().map(|p| p.0).collect();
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
    let styles = part(&parts, "word/styles.xml");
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
    let (parts, _) = render(
        "#set page(width: 300pt, height: 400pt, margin: 40pt)\n\
         #set par.line(numbering: n => if calc.rem(n, 5) == 0 [#n])\n\
         #lorem(150)\n",
    );
    let xml = part(&parts, "word/document.xml");
    assert!(xml.contains("<w:lnNumType w:countBy=\"5\""), "{xml}");
}

#[test]
fn a_first_page_foot_float_keeps_its_clearance_from_words_body() {
    let footer_line = |clearance: &str| -> u32 {
        let (parts, _) = render(&format!(
            "#set page(width: 300pt, height: 400pt, margin: 40pt)\n\
             #place(bottom, float: true, clearance: {clearance})[#line(length: 30%) Note]\n\
             {}\n",
            "Words that run on over many lines of the page. ".repeat(40)
        ));
        let footer = part(&parts, "word/footer1.xml");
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
    let (parts, _) = render(
        "#set page(width: 400pt, height: 300pt, margin: 30pt)\n\
         #block(table(columns: 1fr, inset: 0pt, stroke: none, row-gutter: 4mm,\n\
           text(32pt)[John Doe],\n\
           text(10pt, style: \"italic\")[A one-line summary]))\n",
    );
    let xml = part(&parts, "word/document.xml");
    let at = xml.find("A one-line summary").expect("the summary");
    let spacing = xml[..at].rfind("w:line=\"").expect("a line height") + 8;
    let line: u32 = xml[spacing..spacing + xml[spacing..].find('"').unwrap()]
        .parse()
        .unwrap();
    assert!(line < 20 * 18, "{line}");
}

#[test]
fn a_page_number_in_the_header_of_a_document_read_without_probes_is_a_page_field() {
    let w = word::render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, header: context if here().page() > 1 [Title #h(1fr) #counter(page).display()])\n\
         = Heading\n\
         One two three four five #linebreak(justify: true) six seven.\n\n\
         #pagebreak()\nSecond.\n#pagebreak()\nThird.\n",
    );
    assert!(w.has("docx::probes_disabled"), "{:?}", w.codes);
    let headers: Vec<String> = w
        .parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/header"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .collect();
    assert!(headers.iter().any(|h| h.contains(" PAGE ")), "{headers:?}");
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_header_number_that_is_not_each_pages_count_stays_text_where_probes_are_disabled() {
    let w = word::render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, header: context if here().page() > 1 [Title #h(1fr) 3])\n\
         = Heading\n\
         One two three four five #linebreak(justify: true) six seven.\n\n\
         #pagebreak()\nSecond.\n#pagebreak()\nThird.\n",
    );
    assert!(w.has("docx::probes_disabled"), "{:?}", w.codes);
    let headers: Vec<String> = w
        .parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/header"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .collect();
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
    let (parts, _) = render(&format!(
        "{PAGE}#{{\n\
         show text: set align(center)\n\
         show heading: it => text(weight: \"bold\", it.body)\n\
         rect(width: 100%, stroke: 0.7pt)[\n  #heading[Annexes]\n]\n\
         }}\nAfter.\n"
    ));
    let props = par_props(&part(&parts, "word/document.xml"), "Annexes");
    assert!(props.contains("<w:pBdr><w:top"), "{props}");
    assert!(props.contains("<w:jc w:val=\"center\"/>"), "{props}");
}

#[test]
fn space_that_opens_a_line_after_a_break_is_a_tab_to_where_typst_sets_the_text() {
    let (parts, _) = render(&format!("{PAGE}State of Grace \\\n#h(80pt) § \\\nCounty\n"));
    let xml = part(&parts, "word/document.xml");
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
    let (parts, _) = render(&format!(
        "{PAGE}#table(columns: (auto, 1fr), stroke: (bottom: 0.6pt),\n\
         inset: (x, _) => if x == 0 {{ (left: -25pt, rest: 10pt) }} else {{ 10pt }},\n\
         [1], [Topic], [2], [Other])\n"
    ));
    let xml = part(&parts, "word/document.xml");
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

#[test]
fn a_title_a_negative_inset_pulls_up_in_a_cell_takes_a_shorter_exact_line() {
    let (parts, _) = render(&format!(
        "{PAGE}#grid(columns: (1fr, auto),\n\
         block(inset: (y: -6pt), text(size: 30pt)[Invoice]), [No. 4])\nAfter.\n"
    ));
    let props = par_props(&part(&parts, "word/document.xml"), "Invoice");
    let line: u32 = props
        .split("w:line=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("an exact line");
    assert!(line < 560, "{props}");
}

#[test]
fn a_document_that_ends_in_a_page_break_keeps_its_empty_last_page() {
    let (parts, _) = render(&format!("{PAGE}Only.\n#pagebreak()\n"));
    let xml = part(&parts, "word/document.xml");
    let tail = &xml[xml.find(">Only.<").expect("Only.")..];
    assert!(tail.contains("<w:pageBreakBefore/>"), "{tail}");
}
