//! The structure a DOCX render writes: paragraphs, styles, sections and
//! anchors, read back from the package.

mod common;
mod word;

use word::render;

const PAGE: &str = "#set page(width: 300pt, height: 300pt, margin: 30pt)\n";

/// A 1 x 1 PNG.
const DOT: &str = "bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130))";

#[test]
fn a_list_starts_at_its_first_items_number_and_one_out_of_sequence_is_printed() {
    let w = render(&format!("{PAGE}7. seven\n+ eight\n"));
    let numbering = w.xml("word/numbering.xml");
    assert!(numbering.contains(r#"<w:start w:val="7"/>"#), "{numbering}");
    assert_eq!(w.texts(), ["seven", "eight"]);
    assert!(!w.has("docx::list_marker_replaced"), "{:?}", w.codes);

    let w = render(&format!("{PAGE}1. one\n5. five\n"));
    let texts = w.texts();
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("5.") && t.ends_with("five")),
        "{texts:?}"
    );
    assert!(w.has("docx::list_marker_replaced"), "{:?}", w.codes);
}

/// What Word numbers a paragraph with: its `w:num`, level, the level's
/// definition and the num's start override.
#[derive(Debug)]
struct Numbered {
    num: String,
    level: String,
    format: String,
    start: Option<String>,
    restart: Option<String>,
    left: Option<i64>,
}

fn attr(n: roxmltree::Node, name: &str) -> Option<String> {
    n.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value().to_string())
}

fn val(n: roxmltree::Node, tag: &str) -> Option<String> {
    n.descendants()
        .find(|d| d.has_tag_name(tag))
        .and_then(|d| attr(d, "val"))
}

/// The `w:p` whose text runs read `text`, tabs left out.
fn par<'a>(document: &'a roxmltree::Document, text: &str) -> roxmltree::Node<'a, 'a> {
    document
        .descendants()
        .filter(|p| p.has_tag_name("p"))
        .find(|p| {
            p.descendants()
                .filter(|t| t.has_tag_name("t"))
                .filter_map(|t| t.text())
                .collect::<String>()
                == text
        })
        .unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

fn numbered(w: &word::Word, text: &str) -> Option<Numbered> {
    let numbering = w.xml("word/numbering.xml");
    let numbering = roxmltree::Document::parse(&numbering).expect("well-formed");
    let document = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&document).expect("well-formed");
    let p = par(&document, text);
    let pr = p.descendants().find(|d| d.has_tag_name("numPr"))?;
    let (num, level) = (val(pr, "numId")?, val(pr, "ilvl")?);
    let instance = numbering
        .descendants()
        .find(|n| n.has_tag_name("num") && attr(*n, "numId") == Some(num.clone()))
        .expect("a num");
    let restart = instance
        .children()
        .find(|o| o.has_tag_name("lvlOverride") && attr(*o, "ilvl") == Some(level.clone()))
        .and_then(|o| val(o, "startOverride"));
    let abstract_id = val(instance, "abstractNumId");
    let lvl = numbering
        .descendants()
        .find(|n| n.has_tag_name("abstractNum") && attr(*n, "abstractNumId") == abstract_id)
        .and_then(|a| {
            a.children()
                .find(|l| l.has_tag_name("lvl") && attr(*l, "ilvl") == Some(level.clone()))
        })
        .expect("a level definition");
    let left = lvl
        .descendants()
        .find(|d| d.has_tag_name("ind"))
        .and_then(|d| attr(d, "left"))
        .and_then(|v| v.parse().ok());
    Some(Numbered {
        num,
        level,
        format: val(lvl, "numFmt").expect("a format"),
        start: val(lvl, "start"),
        restart,
        left,
    })
}

#[test]
fn sibling_nested_lists_each_start_at_their_own_number() {
    let w = render(&format!(
        "{PAGE}1. one\n  1. a\n  + b\n+ two\n  3. c\n  + d\n+ three\n  1. e\n"
    ));
    let n = |t: &str| numbered(&w, t).expect("numbered");
    let (a, b, c, d, e) = (n("a"), n("b"), n("c"), n("d"), n("e"));
    assert_eq!(a.start.as_deref(), Some("1"));
    assert_eq!(c.start.as_deref(), Some("3"));
    assert_eq!(e.start.as_deref(), Some("1"));
    assert_eq!(a.num, b.num);
    assert_eq!(c.num, d.num);
    assert_ne!(a.num, c.num);
    assert!(!w.has("docx::list_marker_replaced"), "{:?}", w.codes);
}

#[test]
fn each_list_counts_in_a_numbering_of_its_own() {
    let deep: String = (0..12)
        .map(|i| {
            format!(
                "{}{} level {i}\n",
                "  ".repeat(i),
                if i % 2 == 0 { "-" } else { "+" }
            )
        })
        .collect();
    let w = render(&format!(
        "{PAGE}+ one\n  - bullet\n+ two\n  + numbered\n\n- item\n  + x\n  + y\n\n  between\n\n  + z\n\n{deep}"
    ));
    let n = |t: &str| numbered(&w, t).expect("numbered");
    assert_eq!(n("bullet").format, "bullet");
    assert_eq!(n("numbered").format, "decimal");
    let (x, z) = (n("x"), n("z"));
    assert_ne!(x.num, z.num);
    assert_eq!(z.restart.as_deref(), Some("1"));
    let levels: Vec<Numbered> = (0..12).map(|i| n(&format!("level {i}"))).collect();
    for (i, l) in levels.iter().enumerate() {
        assert_eq!(l.format == "bullet", i % 2 == 0, "level {i}: {l:?}");
    }
    assert!(
        levels.windows(2).all(|p| p[1].left > p[0].left),
        "{levels:?}"
    );
}

#[test]
fn an_item_opening_with_a_nested_list_keeps_its_number() {
    let w = render(&format!("{PAGE}#enum([f1], enum([f1.1], [f1.2]), [f3])\n"));
    let n = |t: &str| numbered(&w, t).expect("numbered");
    let (f1, opening, rest, f3) = (n("f1"), n("1.f1.1"), n("f1.2"), n("f3"));
    assert_eq!((&opening.num, &opening.level), (&f1.num, &f1.level));
    assert_eq!((&f3.num, &f3.level), (&f1.num, &f1.level));
    assert_ne!(rest.num, f1.num);
    assert_eq!(rest.restart.as_deref(), Some("2"));
}

#[test]
fn a_list_items_later_blocks_keep_its_text_indent() {
    let w = render(&format!(
        "{PAGE}- first para\n\n  second para\n+ with code\n\n  ```\n  code\n  ```\n"
    ));
    let pars = w.body();
    let left = |t: &str| pars.iter().find(|p| p.text == t).and_then(|p| p.ind_left);
    let item = |t| numbered(&w, t).expect("numbered").left;
    assert_eq!(left("second para"), item("first para"));
    assert_eq!(left("code"), item("with code"));
    assert!(numbered(&w, "second para").is_none());
}

#[test]
fn a_list_marker_set_left_of_the_text_hangs_there() {
    let level = |indent: i32| {
        let w = render(&format!(
            "{PAGE}#list(indent: {indent}pt, body-indent: 6pt, [Alpha], [Beta])\n"
        ));
        let numbering = w.xml("word/numbering.xml");
        let numbering = roxmltree::Document::parse(&numbering).expect("well-formed");
        let ind = numbering
            .descendants()
            .find(|n| n.has_tag_name("ind"))
            .expect("the level's indent");
        let twips = |name| attr(ind, name).unwrap().parse::<i64>().unwrap();
        (twips("left"), twips("hanging"))
    };
    let (left, hanging) = level(10);
    assert_eq!(level(-10), (left - 400, hanging));
}

#[test]
fn a_list_number_word_cannot_count_is_printed_and_reported() {
    let w = render(&format!(
        "{PAGE}#enum(numbering: \"*\", [First], [Second])\n"
    ));
    let texts = w.texts();
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with('*') && t.ends_with("First"))
            && texts
                .iter()
                .any(|t| t.starts_with('†') && t.ends_with("Second")),
        "{texts:?}"
    );
    assert!(w.has("docx::list_marker_replaced"), "{:?}", w.codes);
}

#[test]
fn the_document_language_is_the_default_and_a_run_in_another_states_its_own() {
    let w = render(&format!(
        "{PAGE}#set text(lang: \"de\")\nGuten Tag, ihr alle zusammen. \
         #text(lang: \"fr\", region: \"ca\")[Bonjour] und tschüss.\n"
    ));
    let styles = w.xml("word/styles.xml");
    let defaults = &styles[..styles.find("</w:docDefaults>").expect("defaults")];
    assert!(
        defaults.contains(r#"<w:lang w:val="de-DE"/>"#),
        "{defaults}"
    );
    assert!(
        w.xml("docProps/core.xml")
            .contains("<dc:language>de-DE</dc:language>")
    );
    let doc = w.xml("word/document.xml");
    let langs: Vec<&str> = doc
        .match_indices(r#"<w:lang w:val=""#)
        .map(|(i, m)| &doc[i + m.len()..][..doc[i + m.len()..].find('"').unwrap()])
        .collect();
    assert_eq!(langs, ["fr-CA"]);
    let run = &doc[..doc.find("Bonjour").expect("the French run")];
    assert!(run.rfind("<w:r>").unwrap() < run.rfind(r#"w:val="fr-CA""#).unwrap());
}

#[test]
fn a_rule_in_the_flow_is_a_border_kept_with_its_heading_and_a_placed_one_is_a_shape() {
    let w = render(&format!(
        "{PAGE}#show heading: it => block(sticky: true)[#it.body #block(line(length: 100%))]\n\
         = Experience\nSome text.\n"
    ));
    let body = w.body();
    let at = body
        .iter()
        .position(|p| p.text == "Experience")
        .expect("the heading");
    assert!(body[at].keep_next && !body[at].rule);
    assert!(body[at + 1].rule && body[at + 1].text.is_empty());
    assert!(
        body[at + 1].keep_next,
        "a sticky block keeps its rule with what follows"
    );
    assert_eq!(body[at + 2].text, "Some text.");

    let anchored = |w: &word::Word| {
        w.body()
            .into_iter()
            .flat_map(|p| p.drawings)
            .filter(|d| d.anchored)
            .count()
    };
    for plate in [
        "#place(top, dy: 100pt, line(length: 50%))\nText.\n",
        "#line(start: (0pt, 0pt), end: (100pt, 20pt))\nText.\n",
    ] {
        let w = render(&format!("{PAGE}{plate}"));
        assert!(w.body().iter().all(|p| !p.rule), "{plate}");
        assert!(anchored(&w) > 0, "{plate}");
        assert!(!w.has("docx::shape_dropped"), "{plate}: {:?}", w.codes);
    }
    let w = render(&format!(
        "{PAGE}#underline[under] #strike[struck] #highlight[lit]\n\
         #table(columns: 2, [a], [b])\n"
    ));
    assert_eq!(anchored(&w), 0);
    assert!(!w.has("docx::shape_dropped"), "{:?}", w.codes);
}

#[test]
fn a_drawing_above_a_table_stays_on_the_page_the_table_starts_on() {
    let w = render(&format!(
        "{PAGE}#block(height: 60pt, place(top + left, rect(width: 100pt, height: 50pt)[Letterhead]))\n\
         #table(..range(40).map(i => [Row #i]))\nAfter.\n"
    ));
    let pars = w.body();
    let holder = pars
        .iter()
        .position(|p| p.drawings.iter().any(|d| d.text == "Letterhead"));
    let row = pars.iter().position(|p| p.text == "Row 0");
    assert!(holder.is_some() && holder < row, "{holder:?} {row:?}");
}

#[test]
fn a_page_that_sets_one_of_foreground_and_background_keeps_its_margins() {
    let fg = "foreground: place(top + right, dx: -5pt, dy: 5pt)[DRAFT]";
    let bg = "background: rect(width: 100%, height: 100%, fill: luma(240))";
    for (sets, margin) in [
        (fg.to_string(), 400),
        (bg.to_string(), 400),
        (format!("{fg}, {bg}"), 1440),
    ] {
        let w = render(&format!(
            "#set page(width: 300pt, height: 300pt, margin: 20pt, {sets})\n\
             Body text.\n\n#pad(left: 20pt)[Indented text.]\n"
        ));
        let s = &w.sections()[0];
        assert_eq!((s.margin_top, s.margin_left), (margin, margin), "{sets}");
        assert_eq!(
            w.has("docx::margins_assumed"),
            margin == 1440,
            "{sets}: {:?}",
            w.codes
        );
        if margin == 400 {
            assert_eq!(w.par("Body text.").ind_left, None, "{sets}");
            assert_eq!(w.par("Indented text.").ind_left, Some(400), "{sets}");
        }
    }
}

#[test]
fn sibling_blocks_are_paragraphs_of_their_own() {
    let w = render(&format!(
        "{PAGE}#block[First paragraph in its own block.]\n\
         #block[Second paragraph in its own block.]\n\
         #block[A third, #underline[underlined] in its block.]\n"
    ));
    assert_eq!(
        w.texts(),
        [
            "First paragraph in its own block.",
            "Second paragraph in its own block.",
            "A third, underlined in its block.",
        ]
    );
    assert!(
        w.xml("word/document.xml")
            .contains("<w:u w:val=\"single\"/>")
    );
    assert!(!w.has("docx::shape_dropped"), "{:?}", w.codes);
}

#[test]
fn paragraphs_in_aligned_inline_boxes_keep_their_text_and_right_edge() {
    let w = render(&format!(
        r#"{PAGE}
#show heading.where(level: 2): it => it.body
#block[Meeting #box(width: 1fr)[#align(right)[#par[January]]]]
#block[#heading(level: 2, outlined: false)[Role]#box(width: 1fr)[#align(right)[#par[Serifton]]]]
#block[#heading(level: 2, outlined: false)[Prior]#linebreak()#box(width: 1fr)[#align(right)[#par[Separate]]]]
#block[#heading(level: 2)[Listed]#box(width: 1fr)[#align(right)[#par[Details]]]]
#block[Position #box(width: 1fr)[#align(right)[#par[First#h(36pt)Second]]]]
"#,
    ));
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let row = par(&doc, "Meeting January");
    let tab = row
        .descendants()
        .find(|n| n.has_tag_name("tab") && attr(*n, "val") == Some("right".into()))
        .expect("right tab stop");
    assert_eq!(attr(tab, "pos").as_deref(), Some("4800"));
    assert!(
        row.descendants()
            .any(|n| n.has_tag_name("tab") && n.parent().is_some_and(|p| p.has_tag_name("r")))
    );
    assert!(
        !xml.contains("txbxContent"),
        "a box beside text is no text box"
    );
    let texts = w.texts();
    assert!(texts.iter().any(|t| t.trim() == "Role"), "{texts:?}");
    assert_eq!(val(par(&doc, "Serifton"), "jc").as_deref(), Some("right"));
    par(&doc, "Prior");
    par(&doc, "Separate");
    assert_eq!(
        val(par(&doc, "Listed"), "pStyle").as_deref(),
        Some("Heading2")
    );
    par(&doc, "Details");

    let with_internal_gap = par(&doc, "Position FirstSecond");
    let stops: Vec<_> = with_internal_gap
        .descendants()
        .filter(|n| n.has_tag_name("tab"))
        .filter_map(|n| attr(n, "val"))
        .collect();
    assert_eq!(stops, ["left", "right"]);
}

#[test]
fn a_cells_own_alignment_wins_over_the_alignment_around_its_grid() {
    let w = render(&format!(
        "{PAGE}#set align(center)\n\
         #grid(columns: 2, gutter: 8pt, align: (right, left), [*Label:*], [Value])\n\
         #set align(left)\n\
         #grid(columns: (3cm, 4cm), align: (right, left), [*Name:*], grid.cell(align: center)[Middle])\n\
         #table(columns: (2cm, 5cm), stroke: none, [], [\n  #set align(end)\n  Total:\n])\n"
    ));
    for (text, jc) in [
        ("Label:", Some("right")),
        ("Value", None),
        ("Name:", Some("right")),
        ("Middle", Some("center")),
        ("Total:", Some("right")),
    ] {
        let p = w.par(text);
        assert!(p.in_table, "{text}");
        assert_eq!(p.jc.as_deref(), jc, "{text}");
        assert_eq!(p.ind_left, None, "{text}");
    }
}

#[test]
fn a_heading_whose_show_rule_breaks_the_page_keeps_its_style() {
    let w = render(&format!(
        "{PAGE}#show heading.where(level: 1): it => {{ pagebreak(weak: true); it }}\n\
         = First chapter\n\
         Some text.\n\
         = Second chapter\n\
         More text.\n\
         == A section\n\
         Even more.\n"
    ));
    let pars = w.body();
    let shape: Vec<(&str, Option<&str>, bool, usize)> = pars
        .iter()
        .map(|p| {
            (
                p.text.as_str(),
                p.style.as_deref(),
                p.page_break_before,
                p.page,
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            ("First chapter", Some("Heading1"), false, 0),
            ("Some text.", None, false, 0),
            ("Second chapter", Some("Heading1"), true, 1),
            ("More text.", None, false, 1),
            ("A section", Some("Heading2"), false, 1),
            ("Even more.", None, false, 1),
        ]
    );
}

/// Each section's number format and restart, and what its default footer
/// prints: the lines and fields of its paragraphs and text boxes.
fn numbering(w: &word::Word) -> Vec<(Option<String>, Option<i64>, Vec<String>, Vec<String>)> {
    w.sections()
        .into_iter()
        .map(|s| {
            let footer = s
                .footers
                .iter()
                .find(|(kind, _)| kind == "default")
                .map(|(_, part)| w.part_paragraphs(part))
                .unwrap_or_default();
            (
                s.number_format,
                s.number_start,
                printed(&footer),
                footer
                    .iter()
                    .flat_map(|p| {
                        let boxed = p.drawings.iter().flat_map(|d| d.fields.clone());
                        p.fields.iter().cloned().chain(boxed)
                    })
                    .collect(),
            )
        })
        .collect()
}

/// The lines a header or footer part prints, in its paragraphs and its
/// text boxes.
fn printed(part: &[word::Par]) -> Vec<String> {
    part.iter()
        .flat_map(|p| {
            let boxed = p.drawings.iter().flat_map(|d| d.lines.clone());
            Some(p.text.clone())
                .filter(|t| !t.is_empty())
                .into_iter()
                .chain(boxed)
        })
        .collect()
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn roman_front_matter_and_an_arabic_body_are_two_sections() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, numbering: \"i\")\n\
         Front one.\n#pagebreak()\nFront two.\n\
         #set page(numbering: \"1\")\n#counter(page).update(1)\n\
         Body one.\n#pagebreak()\nBody two.\n",
    );
    assert_eq!(
        numbering(&w),
        [
            (
                Some("lowerRoman".into()),
                None,
                strings(&["i"]),
                strings(&["PAGE"])
            ),
            (
                Some("decimal".into()),
                Some(1),
                strings(&["1"]),
                strings(&["PAGE"])
            ),
        ]
    );
    let ends: Vec<(String, bool)> = w
        .body()
        .into_iter()
        .map(|p| (p.text, p.ends_section))
        .collect();
    assert_eq!(
        ends,
        [
            ("Front one.".into(), false),
            ("Front two.".into(), true),
            ("Body one.".into(), false),
            ("Body two.".into(), false),
        ]
    );
}

#[test]
fn a_page_wide_float_atop_two_columns_is_a_one_column_section_before_them() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, columns: 2)\n\
         #place(top, float: true, scope: \"parent\")[Title across]\n\
         #place(top, float: true)[Atop one column]\n\
         Body text.\n",
    );
    let sections: Vec<(Option<String>, Option<i64>)> = w
        .sections()
        .into_iter()
        .map(|s| (s.start, s.columns))
        .collect();
    assert_eq!(
        sections,
        [
            (Some("nextPage".into()), None),
            (Some("continuous".into()), Some(2))
        ]
    );
    let ends: Vec<(String, bool)> = w
        .body()
        .into_iter()
        .map(|p| (p.text, p.ends_section))
        .collect();
    assert_eq!(
        ends,
        [
            ("Title across".into(), true),
            ("Atop one column".into(), false),
            ("Body text.".into(), false),
        ]
    );
}

/// Each hyperlink to a bookmark, by its text, with the text of the
/// paragraph that holds the bookmark it names.
fn cross_references(w: &word::Word) -> Vec<(String, String)> {
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let text = |n: roxmltree::Node| -> String {
        n.descendants()
            .filter(|t| t.has_tag_name("t"))
            .filter_map(|t| t.text())
            .collect()
    };
    doc.descendants()
        .filter(|h| h.has_tag_name("hyperlink"))
        .filter_map(|h| {
            let anchor = attr(h, "anchor")?;
            let mark = doc.descendants().find(|b| {
                b.has_tag_name("bookmarkStart") && attr(*b, "name").as_deref() == Some(&anchor)
            })?;
            let par = mark.ancestors().find(|p| p.has_tag_name("p"))?;
            Some((text(h), text(par)))
        })
        .collect()
}

#[test]
fn a_reference_links_to_a_bookmark_on_what_it_names() {
    let w = render(&format!(
        "{PAGE}#set heading(numbering: \"1.\")\n#set math.equation(numbering: \"(1)\")\n\
         = Methods <methods>\n\
         $ a + b = c $ <sum>\n\
         #figure(rect(width: 20pt, height: 10pt), caption: [A box]) <box>\n\
         See @methods, @sum and @box.\n"
    ));
    assert_eq!(
        cross_references(&w),
        [
            ("Section\u{a0}1".into(), "1. Methods".into()),
            ("Equation\u{a0}1".into(), "a+b=c#(1)".into()),
            ("Figure\u{a0}1".into(), "Figure\u{a0}1: A box".into()),
        ]
    );
    assert!(!w.has("docx::link_internal"), "{:?}", w.codes);
}

#[test]
fn every_target_in_a_paragraph_has_its_bookmark() {
    let w = render(&format!(
        "{PAGE}Start #metadata(1)<m1>alpha #metadata(2)<m2>beta #metadata(3)<m3>gamma.\n\n\
         #link(<m3>)[M3] #link(<m1>)[M1] #link(<m2>)[M2]\n"
    ));
    let to = |text: &str| (text.to_string(), "Start alpha beta gamma.".to_string());
    assert_eq!(cross_references(&w), [to("M3"), to("M1"), to("M2")]);
    let xml = w.xml("word/document.xml");
    let names: Vec<&str> = xml
        .split("w:name=\"_Ref")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .collect();
    assert_eq!(names, ["3", "2", "1"], "the same on every export");
}

#[test]
fn a_face_word_does_not_have_is_embedded_obfuscated() {
    let w = render(&format!("{PAGE}Plain *bold* _italic_.\n"));
    assert!(!w.has("docx::font_not_embedded"), "{:?}", w.codes);
    let table = w.xml("word/fontTable.xml");
    let table = roxmltree::Document::parse(&table).expect("well-formed");
    let embeds: Vec<String> = table
        .descendants()
        .filter(|n| n.tag_name().name().starts_with("embed"))
        .map(|n| n.tag_name().name().to_string())
        .collect();
    assert_eq!(embeds, ["embedRegular", "embedBold", "embedItalic"]);
    assert!(
        w.xml("word/settings.xml")
            .contains("<w:embedTrueTypeFonts/>")
    );
    let part = &w
        .parts
        .iter()
        .find(|(name, _)| name == "word/fonts/font1.odttf")
        .expect("font part")
        .1;
    assert_ne!(&part[..4], b"\x00\x01\x00\x00", "the head is obfuscated");
}

#[test]
fn small_capitals_are_words_small_caps() {
    let w = render(&format!("{PAGE}Plain #smallcaps[Introduction] text.\n"));
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let small: Vec<String> = doc
        .descendants()
        .filter(|r| r.has_tag_name("r"))
        .filter(|r| r.descendants().any(|d| d.has_tag_name("smallCaps")))
        .flat_map(|r| r.descendants().filter(|t| t.has_tag_name("t")))
        .filter_map(|t| t.text().map(str::to_string))
        .collect();
    assert_eq!(small, ["Introduction"]);
}

#[test]
fn an_underline_or_strike_around_paragraphs_formats_each_and_draws_nothing() {
    let w = render(&format!(
        "{PAGE}#underline[Under one\n\nUnder two]\n\n#strike[Struck one\n\nStruck two]\n"
    ));
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    for (text, tag) in [
        ("Under one", "u"),
        ("Under two", "u"),
        ("Struck one", "strike"),
        ("Struck two", "strike"),
    ] {
        assert!(
            par(&doc, text).descendants().any(|d| d.has_tag_name(tag)),
            "{text}"
        );
    }
    assert_eq!(w.body().iter().flat_map(|p| &p.drawings).count(), 0);
}

#[test]
fn a_run_in_heading_is_a_heading_paragraph_whose_hidden_mark_joins_the_text_after_it() {
    let w = render(&format!(
        "{PAGE}#show heading: it => [#strong(it.body) #h(0.5em)]\n\
         Before.\n\n= Run In\nThe text after it.\n\nAfter.\n"
    ));
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let heading = par(&doc, "Run In ");
    assert_eq!(val(heading, "pStyle").as_deref(), Some("Heading1"));
    let mark = heading
        .descendants()
        .find(|d| d.has_tag_name("pPr"))
        .and_then(|p| p.children().find(|d| d.has_tag_name("rPr")))
        .expect("a paragraph mark's properties");
    assert!(mark.children().any(|d| d.has_tag_name("vanish")));
    assert!(mark.children().any(|d| d.has_tag_name("specVanish")));
    let text = w.par("The text after it.");
    assert_eq!(text.style, None);
    assert_eq!(text.ind_first, None);
    assert_eq!(text.space_before, Some(0));
    assert_eq!(w.par("Before.").style, None);
}

#[test]
fn chapter_numbers_restart_a_section_each_with_its_prefix_as_text() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #let chapter(c) = (..n) => str(c) + \"-\" + str(n.pos().first())\n\
         #set page(numbering: chapter(1))\n\
         One A.\n#pagebreak()\nOne B.\n\
         #set page(numbering: chapter(2))\n#counter(page).update(1)\n\
         Two A.\n#pagebreak()\nTwo B.\n",
    );
    assert_eq!(
        numbering(&w),
        [
            (
                Some("decimal".into()),
                None,
                strings(&["1-1"]),
                strings(&["PAGE"])
            ),
            (
                Some("decimal".into()),
                Some(1),
                strings(&["2-1"]),
                strings(&["PAGE"])
            ),
        ]
    );
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_number_word_cannot_count_stays_text_and_is_reported() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, numbering: \"α\")\n\
         One.\n#pagebreak()\nTwo.\n",
    );
    let sections = numbering(&w);
    assert_eq!(sections.len(), 1);
    assert!(sections[0].3.is_empty(), "{sections:?}");
    assert!(w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

const SHORT: &str = "#set page(width: 300pt, height: 200pt, margin: 40pt, footer: context [";

#[test]
fn page_n_of_m_is_one_section_with_a_page_field_and_a_page_count_field() {
    let w = render(&format!(
        "{SHORT}Page #counter(page).display() of #counter(page).final().first()])\n\
         One.\n#pagebreak()\nTwo.\n#pagebreak()\nThree.\n"
    ));
    assert_eq!(
        numbering(&w),
        [(
            Some("decimal".into()),
            None,
            strings(&["Page 1 of 3"]),
            strings(&["PAGE", "NUMPAGES"])
        )]
    );
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_lone_pages_number_is_a_page_field_however_the_plate_reads_it() {
    let page: &[&str] = &["PAGE"];
    for (lets, shown, fields) in [
        ("", "counter(page).display()", page),
        (
            "",
            "counter(page).display(\"1 of 1\", both: true)",
            &["PAGE", "NUMPAGES"],
        ),
        ("#let pg() = counter(page).display()\n", "pg()", page),
        ("#let pages = counter(page)\n", "pages.get().first()", page),
        ("", "here().page()", page),
        ("", "here().position().page", page),
        ("", "numbering(\"1\", ..counter(page).get())", page),
        (
            "",
            "pdf.artifact(kind: \"page-number\", counter(page).display())",
            page,
        ),
        ("#let issue = (page: 1)\n", "issue.page", &[]),
    ] {
        let w = render(&format!(
            "{lets}{SHORT}Page #{shown} · 1 Jul 2026])\nOne.\n"
        ));
        let sections = numbering(&w);
        assert_eq!(sections[0].3, strings(fields), "{shown}: {sections:?}");
        assert!(!w.has("docx::page_number_frozen"), "{shown}: {:?}", w.codes);
    }
}

#[test]
fn a_word_that_counts_a_page_too_is_not_its_number() {
    let pages = "One.\n".to_string() + &"#pagebreak()\nMore.\n".repeat(16);
    let w = render(&format!(
        "{SHORT}#counter(page).display(\"p. i\")])\n{pages}"
    ));
    let sections = numbering(&w);
    assert_eq!(sections.len(), 1, "page 16 prints `p. xvi`: {sections:?}");
    assert_eq!(sections[0].3, strings(&["PAGE \\* roman"]));

    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, footer: context align(right, \
         pdf.artifact(kind: \"page-number\", strong(\"A\") + \"-\" + \
         str(counter(page).get().first()))))\nOne.\n#pagebreak()\nTwo.\n",
    );
    let sections = numbering(&w);
    assert_eq!(sections.len(), 1, "{sections:?}");
    assert_eq!(sections[0].3, strings(&["PAGE"]), "the letter is text");
}

#[test]
fn a_page_number_the_quill_tags_in_its_header_is_a_page_field() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, header: [Annex 2 #h(1fr) \
         Page #pdf.artifact(kind: \"page-number\", context counter(page).display())])\n\
         One.\n#pagebreak()\nTwo.\n",
    );
    let sections = w.sections();
    assert_eq!(sections.len(), 1);
    let (_, part) = sections[0]
        .headers
        .iter()
        .find(|(kind, _)| kind == "default")
        .expect("a default header");
    let fields: Vec<String> = w
        .part_paragraphs(part)
        .iter()
        .flat_map(|p| {
            p.fields
                .iter()
                .cloned()
                .chain(p.drawings.iter().flat_map(|d| d.fields.clone()))
        })
        .collect();
    assert_eq!(fields, strings(&["PAGE"]));
}

/// Each body paragraph's text, the page it starts, and the text of the
/// objects anchored to it.
fn anchors(w: &word::Word) -> Vec<(String, usize, Vec<String>)> {
    w.body()
        .into_iter()
        .map(|p| {
            (
                p.text,
                p.page,
                p.drawings.into_iter().map(|d| d.text).collect(),
            )
        })
        .collect()
}

fn anchored(text: &str, page: usize, boxes: &[&str]) -> (String, usize, Vec<String>) {
    (text.into(), page, strings(boxes))
}

#[test]
fn a_fixed_page_between_flowing_pages_holds_its_own_objects() {
    let w = render(&format!(
        "{PAGE}Before.\n#pagebreak()\n\
         #place(top + left, dx: 20pt, dy: 30pt)[Fixed]\n\
         #pagebreak()\nAfter.\n"
    ));
    assert_eq!(
        anchors(&w),
        [
            anchored("Before.", 0, &[]),
            anchored("", 1, &["Fixed"]),
            anchored("After.", 2, &[]),
        ]
    );
}

#[test]
fn a_custom_outline_entry_leads_to_its_prefixed_number_and_is_locked() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, \
         numbering: (..n) => \"1-\" + str(n.pos().first()))\n\
         #show outline.entry: it => block(link(it.element.location(), \
         [#it.body() #box(width: 1fr, repeat[.]) #it.page()]))\n\
         #outline()\n= Intro\nText.\n#pagebreak()\n= Second\n",
    );
    let entries: Vec<(String, Option<String>)> = w
        .body()
        .into_iter()
        .filter(|p| p.style.as_deref().is_some_and(|s| s.starts_with("TOC")))
        .map(|p| (p.text, p.style))
        .collect();
    assert_eq!(
        entries,
        [
            ("Intro\t1-1".to_string(), Some("TOC1".to_string())),
            ("Second\t1-2".to_string(), Some("TOC1".to_string())),
        ]
    );
    let xml = w.xml("word/document.xml");
    assert!(xml.contains("w:fldLock=\"1\""));
    assert!(w.has("docx::toc_frozen"), "{:?}", w.codes);
    assert!(!w.has("docx::link_internal"), "{:?}", w.codes);
}

/// The text of each paragraph the footnotes print.
fn notes(w: &word::Word) -> Vec<String> {
    w.part_paragraphs("word/footnotes.xml")
        .iter()
        .map(|p| p.text.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

#[test]
fn the_footnote_rule_is_left_to_word_and_reaches_no_header() {
    let w = render(&format!(
        "{PAGE}First page text.#footnote[A note.]\n#pagebreak()\n\
         Second page text, no note.\n#pagebreak()\n\
         Third page text.#footnote[Another note.]\n"
    ));
    let sections = w.sections();
    assert_eq!(sections.len(), 1);
    assert!(sections[0].headers.is_empty(), "{:?}", sections[0].headers);
    assert!(sections[0].footers.is_empty(), "{:?}", sections[0].footers);
    assert!(!sections[0].title_page);
    assert!(w.body_drawings().is_empty());
    assert_eq!(notes(&w), ["A note.", "Another note."]);
    let notes = w.part_paragraphs("word/footnotes.xml");
    let first = notes.iter().find(|p| p.text.contains("A note"));
    assert_eq!(first.and_then(|p| p.space_before), Some(0));
    assert!(!w.has("docx::shape_dropped"), "{:?}", w.codes);
}

#[test]
fn a_table_with_no_cells_writes_no_table() {
    let w = render(&format!(
        "{PAGE}Before.\n#table(columns: 2)\n#grid(columns: 2)\nAfter.\n"
    ));
    assert!(!w.xml("word/document.xml").contains("<w:tbl>"));
    assert_eq!(w.texts(), ["Before.", "After."]);
}

/// The footnote references of every part that stand outside the main
/// story: in another part, or in a text box of the body.
fn stray_references(w: &word::Word) -> usize {
    w.parts
        .iter()
        .filter(|(name, _)| name.ends_with(".xml"))
        .map(|(name, bytes)| {
            let xml = String::from_utf8_lossy(bytes);
            let doc = roxmltree::Document::parse(&xml).expect("well-formed");
            doc.descendants()
                .filter(|n| n.tag_name().name() == "footnoteReference")
                .filter(|n| {
                    name != "word/document.xml"
                        || n.ancestors().any(|a| a.tag_name().name() == "txbxContent")
                })
                .count()
        })
        .sum()
}

#[test]
fn a_footnote_marked_in_a_placed_box_keeps_its_number_and_ends_the_section() {
    let w = render(&format!(
        "{PAGE}Body.\n#place(top + right, box(width: 4cm)[Boxed#footnote[Boxed note.]])\n"
    ));
    assert_eq!(stray_references(&w), 0);
    assert!(w.has("docx::footnote_frozen"), "{:?}", w.codes);
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let boxed = w.body_drawings();
    assert!(boxed.iter().any(|(_, d)| d.text == "Boxed1"), "{boxed:?}");
    let note = w.par("1 Boxed note.");
    assert_eq!(note.runs[0].vert.as_deref(), Some("superscript"));
    assert_eq!(w.texts().last().map(String::as_str), Some("1 Boxed note."));
}

#[test]
fn a_footnote_marked_in_a_header_keeps_its_number_as_printed_text() {
    let w = render(&format!(
        "{PAGE}#set page(header: [Head#footnote[Header note.]])\nBody#footnote[Body note.].\n"
    ));
    assert_eq!(stray_references(&w), 0);
    assert!(w.has("docx::footnote_frozen"), "{:?}", w.codes);
    let header = &w.sections()[0].headers[0].1;
    assert_eq!(printed(&w.part_paragraphs(header)), ["Head1"]);
    let notes = notes(&w);
    assert!(notes.iter().any(|t| t == "2 Body note."), "{notes:?}");
}

/// The number format and restart Word counts footnotes by, and each reference
/// of the body with the mark it takes in place of its number.
fn footnote_marks(w: &word::Word) -> (Vec<(String, String)>, Vec<Option<String>>) {
    let count = |part: &str| -> Vec<(String, String)> {
        let xml = w.xml(part);
        let doc = roxmltree::Document::parse(&xml).expect("well-formed");
        doc.descendants()
            .filter(|n| n.has_tag_name("footnotePr"))
            .flat_map(|n| n.children())
            .filter_map(|n| Some((n.tag_name().name().to_string(), attr(n, "val")?)))
            .collect()
    };
    let body = count("word/document.xml");
    assert_eq!(
        body,
        count("word/settings.xml"),
        "the section and the document agree"
    );
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let marks = doc
        .descendants()
        .filter(|n| n.has_tag_name("footnoteReference"))
        .map(|n| {
            attr(n, "customMarkFollows")?;
            n.next_sibling()?.text().map(str::to_string)
        })
        .collect();
    (body, marks)
}

#[test]
fn footnotes_count_in_word_as_they_print_or_keep_their_marks() {
    let value = |name: &str, val: &str| (name.to_string(), val.to_string());

    let none = render(&format!("{PAGE}No notes.\n"));
    assert_eq!(footnote_marks(&none), (vec![], vec![]));

    let stars = render(&format!(
        "{PAGE}#set footnote(numbering: \"*\")\nA#footnote[One.] B#footnote[Two.]\n"
    ));
    assert_eq!(
        footnote_marks(&stars),
        (vec![value("numFmt", "chicago")], vec![None, None])
    );
    assert!(!stars.has("docx::footnote_frozen"), "{:?}", stars.codes);

    let paged = render(&format!(
        "{PAGE}#set page(header: counter(footnote).update(0))\n\
         A#footnote[One.]\n#pagebreak()\nB#footnote[Two.] C#footnote[Three.]\n"
    ));
    assert_eq!(
        footnote_marks(&paged),
        (vec![value("numRestart", "eachPage")], vec![None; 3])
    );

    let mixed = render(&format!(
        "{PAGE}#[#set footnote(numbering: \"*\")\nAuthor#footnote[Fund.]]\n\
         #counter(footnote).update(0)\n\nA#footnote[One.] B#footnote[Two.]\n"
    ));
    assert_eq!(
        footnote_marks(&mixed),
        (vec![], vec![Some("*".into()), None, None])
    );
    assert!(mixed.has("docx::footnote_frozen"), "{:?}", mixed.codes);
    assert_eq!(notes(&mixed), ["* Fund.", "One.", "Two."]);
}

#[test]
fn a_footnote_marked_in_a_footnote_keeps_its_number_and_follows_the_note() {
    let w = render(&format!("{PAGE}Body#footnote[Outer#footnote[Inner.]].\n"));
    assert_eq!(stray_references(&w), 0);
    assert!(w.has("docx::footnote_frozen"), "{:?}", w.codes);
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<w:footnoteReference").count(), 1);
    assert_eq!(notes(&w), ["Outer2", "2 Inner."]);
}

#[test]
fn a_failed_update_leaves_the_word_export_of_the_served_document() {
    use quillmark_core::types::{OutputFormat, RenderOptions};
    let quill = common::quill_with_plate(
        &common::yaml("schema:\n  document:\n    fields:\n      title: { type: text }\n"),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #if qm.data.title == [boom] { panic(\"boom\") }\n\
         #block[Title #qm.data.title]\n#block[Second block.]\n",
    );
    let mut session = common::open(&quill, &serde_json::json!({ "title": "ok" }));
    let docx = RenderOptions::default().with_output_format(OutputFormat::DOCX);
    let before = session.render(&docx).expect("render");
    assert!(
        session
            .update(&common::document(
                &quill,
                &serde_json::json!({ "title": "boom" })
            ))
            .is_err()
    );
    let after = session.render(&docx).expect("render");
    let codes = |r: &quillmark_core::error::RenderResult| -> Vec<Option<String>> {
        r.warnings.iter().map(|w| w.code.clone()).collect()
    };
    assert_eq!(codes(&after), codes(&before));
    let texts = |r: &quillmark_core::error::RenderResult| {
        word::paragraphs(
            &String::from_utf8(
                word::unzip(&r.artifacts[0].bytes)
                    .into_iter()
                    .find(|(n, _)| n == "word/document.xml")
                    .expect("document")
                    .1,
            )
            .expect("utf-8"),
        )
        .into_iter()
        .map(|p| p.text)
        .collect::<Vec<_>>()
    };
    assert_eq!(texts(&after), ["Title ok", "Second block."]);
}

/// Each SVG the package holds.
fn svgs(w: &word::Word) -> Vec<String> {
    let svgs = w.media(".svg").into_iter();
    svgs.map(|b| String::from_utf8_lossy(b).into_owned())
        .collect()
}

/// A page's first line sits lower in Word than in Typst, and the space after
/// it gives that back, so every later line stands where Typst sets it.
#[test]
fn each_line_down_a_page_stands_in_word_where_typst_sets_it() {
    let cases: &[(&str, &[&str])] = &[
        (
            "Above.\n#table(columns: 1, rows: 40pt, inset: 8pt, stroke: 4pt, [Cell])\nAfter.\n\nLast.",
            &["Cell", "After.", "Last."],
        ),
        (
            "Above.\n#table(columns: 2, stroke: 4pt, table.cell(rowspan: 2)[Tall], [One], \
             text(20pt)[Two])\nAfter.",
            &["One", "Two", "After."],
        ),
        (
            "Over.\n#rect(width: 40pt, height: 20pt)\nUnder.\n\
             #line(length: 50%, stroke: 0.1pt)\nLast.",
            &["Under.", "Last."],
        ),
        (
            "Before.\n\n```\nfirst line\nsecond line\n```\nAfter.",
            &["first line", "second line", "After."],
        ),
        (
            "Top.\n\n#block[Inside.]\n#quote(block: true, attribution: [Someone])[Quoted.]\n\n\
             #figure(block[The body.], caption: [The caption.])\n\nAfter.",
            &["Inside.", "Quoted.", "The body.", "After."],
        ),
        (
            "Top.\n\n- one\n  - two\n- three\n\n+ first\n+ second\n\nAfter.",
            &["one", "two", "three", "first", "second", "After."],
        ),
        (
            "Top.\n= Heading\nText.\n== Sub\nMore.",
            &["Heading", "Text.", "Sub", "More."],
        ),
        ("#outline()\n= Heading\nText.", &["Heading", "Text."]),
        (
            "Top.\n\n#v(9pt)\n#set par(spacing: 5.5pt)\nOne.\n\nTwo.\n\nThree.\n\nFour.\n\nFive.",
            &["One.", "Two.", "Three.", "Four.", "Five."],
        ),
    ];
    for (body, lines) in cases {
        let quill = word::plain(&format!("{PAGE}{body}\n"));
        let w = word::render_quill(&quill);
        for line in *lines {
            let low =
                w.word_baseline(line) - (word::typst_baseline(&quill, line) - word::top_margin(&w));
            assert!(
                low.abs() < 0.15,
                "Word sets {line:?} {low:+.2} pt from Typst's place: {body}"
            );
        }
    }
}

const BIB: &str = "@book{knuth, author={Donald Knuth}, title={Literate Programming}, publisher={CSLI}, year={1992}}\n@book{lamport, author={Leslie Lamport}, title={LaTeX}, publisher={Addison-Wesley}, year={1986}}\n";

fn bibliography(style: &str) -> String {
    format!("#bibliography(bytes({:?}), style: {style:?})\n", BIB)
}

#[test]
fn a_citation_links_to_its_bibliography_entry() {
    let w = render(&format!("{PAGE}See @knuth.\n{}", bibliography("ieee")));
    let refs = cross_references(&w);
    assert!(
        refs.iter()
            .any(|(link, par)| link == "[1]" && par.contains("D. Knuth")),
        "{refs:?}"
    );
    assert!(!w.has("docx::link_internal"), "{:?}", w.codes);
}

#[test]
fn a_fractional_spacing_is_left_out_in_the_body_and_in_a_cell() {
    let w = render(&format!("{PAGE}Top.\n#v(12pt)\nBottom.\n"));
    assert!(!w.has("docx::spacing_dropped"), "{:?}", w.codes);
    for doc in [
        "Top.\n\nNext.\n\nMiddle.\n#v(1fr)\nBottom.\n",
        "#table(rows: 200pt, [Top.\n\nNext.\n\nMiddle.\n#v(1fr)\nBottom.])\n",
    ] {
        let w = render(&format!("{PAGE}{doc}"));
        assert!(w.has("docx::spacing_dropped"), "{doc}: {:?}", w.codes);
        assert!(!w.has("docx::probes_disabled"), "{doc}: {:?}", w.codes);
        let middle = w.par("Middle.").space_before.expect("space before");
        let bottom = w.par("Bottom.").space_before.expect("space before");
        assert_eq!(bottom, middle, "{doc}");
    }
}

#[test]
fn a_box_keeps_the_hyphens_typed_in_it() {
    let w = render(&format!(
        "{PAGE}Write to #box(\"legal-notices@regional-office.example\").\n"
    ));
    assert_eq!(
        w.texts(),
        ["Write to legal-notices@regional-office.example."]
    );
}

#[test]
fn a_link_to_a_position_keeps_its_text_and_is_reported() {
    let w = render(&format!(
        "{PAGE}As #link((page: 1, x: 0pt, y: 0pt))[the scope] says, and #link(\"https://example.com\")[the site].\n"
    ));
    assert!(w.has("docx::link_internal"), "{:?}", w.codes);
    assert!(
        w.texts()
            .iter()
            .any(|t| t == "As the scope says, and the site."),
        "{:?}",
        w.texts()
    );
    let body = w.xml("word/document.xml");
    assert_eq!(body.matches("<w:hyperlink").count(), 1, "{body}");
}

#[test]
fn a_content_sized_column_holds_its_figures_as_word_draws_them() {
    let column = |figures: &str| {
        let w = render(&format!(
            "{PAGE}#set text(number-width: {figures})\n#table(columns: 1, inset: 0pt, [111111])\n"
        ));
        let xml = w.xml("word/document.xml");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let width = doc
            .descendants()
            .find(|n| n.has_tag_name("gridCol"))
            .and_then(|n| attr(n, "w"));
        width.expect("a column").parse::<i64>().unwrap()
    };
    assert_eq!(column("\"proportional\""), column("auto"));
}

#[test]
fn a_link_to_a_script_or_to_a_local_or_inline_target_keeps_its_text_and_is_reported() {
    for (target, scheme) in [
        (" JavaScript:alert(1)", "javascript:"),
        ("\\tvbscript:msgbox", "vbscript:"),
        ("FILE:///etc/passwd", "file:"),
        ("data:text/html,x", "data:"),
    ] {
        let w = render(&format!(
            "{PAGE}Press #link(\"{target}\")[here] or #link(\"https://example.com/file:x\")[there].\n"
        ));
        assert!(w.has("docx::link_script"), "{target}: {:?}", w.codes);
        assert_eq!(w.texts(), ["Press here or there."]);
        let body = w.xml("word/document.xml");
        assert_eq!(body.matches("<w:hyperlink").count(), 1, "{body}");
        let rels = w.xml("word/_rels/document.xml.rels").to_ascii_lowercase();
        let rels = rels.replace("https://example.com/file:x", "");
        assert!(!rels.contains(scheme), "{rels}");
    }
}

#[test]
fn a_term_and_its_description_are_one_paragraph_with_the_term_kept() {
    let w = render(&format!(
        "{PAGE}/ Alpha: The first description.\n/ Beta: The second description.\n"
    ));
    let items: Vec<_> = w
        .body()
        .into_iter()
        .filter(|p| p.text.contains("description"))
        .collect();
    assert_eq!(items.len(), 2, "{:?}", w.texts());
    for (item, term) in items.iter().zip(["Alpha", "Beta"]) {
        assert!(item.text.starts_with(term), "{:?}", item.text);
        assert!(
            item.runs.iter().any(|r| r.text == term && r.bold),
            "{:?}",
            item.runs
        );
    }
}

#[test]
fn a_code_blocks_lines_take_words_preformatted_style_and_keep_their_colours() {
    let w = render(&format!(
        "{PAGE}Before.\n\n```rust\nfn main() {{}}\nlet x = 1;\n```\n"
    ));
    let body = w.body();
    let [before, code @ ..] = body.as_slice() else {
        panic!("empty body");
    };
    assert_eq!(before.text, "Before.");
    assert_eq!(before.style, None);
    assert!(before.runs.iter().all(|r| !r.no_proof));
    assert_eq!(code.len(), 2);
    for p in code {
        assert!(p.runs.iter().all(|r| r.no_proof), "{:?}", p.runs);
        assert_eq!(p.style.as_deref(), Some("HTMLPreformatted"), "{}", p.text);
        assert!(p.runs.iter().any(|r| r.color.is_some()), "{:?}", p.runs);
    }
    let styles = w.xml("word/styles.xml");
    assert!(
        styles.contains("w:styleId=\"HTMLPreformatted\"><w:name w:val=\"HTML Preformatted\"/>"),
        "{styles}"
    );
}

#[test]
fn a_block_quote_and_a_caption_take_words_own_styles() {
    let w = render(&format!(
        "{PAGE}#quote(block: true, attribution: [Someone])[Quoted words.]\n\n\
         #figure(block[The body.], caption: [The caption.])\n\nAfter.\n"
    ));
    assert_eq!(w.par("Quoted words.").style.as_deref(), Some("Quote"));
    assert_eq!(w.par("\u{2014} Someone").style.as_deref(), Some("Quote"));
    let caption = w.par("Figure\u{a0}1: The caption.");
    assert_eq!(caption.style.as_deref(), Some("Caption"));
    assert!(w.par("The body.").keep_next);
    assert_eq!(w.par("After.").style, None);
    let styles = w.xml("word/styles.xml");
    assert!(styles.contains("w:styleId=\"Quote\""), "{styles}");
    assert!(
        styles.contains("w:styleId=\"Caption\"><w:name w:val=\"caption\"/>"),
        "{styles}"
    );
}

/// Where Word sets the second line of each pair, by the export's model,
/// against Typst's place for it below the margin. A page's first line can
/// sit lower in Word than in Typst, and each gap after it gives back what
/// it can hold, so the second line sits no lower than the first does, and
/// never higher than Typst sets it.
fn gaps(w: &word::Word, quill: &quillmark_core::quill::Quill, pairs: &[(&str, &str)]) {
    let top = word::top_margin(w);
    let low = |text: &str| w.word_baseline(text) - (word::typst_baseline(quill, text) - top);
    for (a, b) in pairs {
        let (low_a, low_b) = (low(a), low(b));
        assert!(
            low_b > -0.25 && low_b < low_a.max(0.0) + 0.25,
            "{a:?} to {b:?}: Word sets {a:?} {low_a:+.2} pt and {b:?} {low_b:+.2} pt from Typst's place"
        );
    }
}

#[test]
fn two_grids_a_gap_apart_keep_the_gap_and_stay_two_tables() {
    let plate = format!(
        "{PAGE}#grid(columns: (auto, 1fr), [One], [Left])\n#v(20pt)\n\
         #grid(columns: (auto, 1fr), [Two], [Right])\nAfter.\n"
    );
    let w = render(&plate);
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<w:tbl>").count(), 2);
    assert!(!xml.contains("</w:tbl><w:tbl>"), "the tables touch");
    let quill = word::plain(&plate);
    gaps(&w, &quill, &[("One", "Two"), ("Two", "After.")]);
}

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

/// Each `m:oMath` of the body: its math text, the OMML elements it holds,
/// and the alignment of the `m:oMathPara` around it, where one is.
fn office_math(w: &word::Word) -> Vec<(String, Vec<String>, Option<String>)> {
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    doc.descendants()
        .filter(|n| n.has_tag_name((M, "oMath")))
        .map(|m| {
            let text = m
                .descendants()
                .filter(|t| t.has_tag_name((M, "t")))
                .filter_map(|t| t.text())
                .collect();
            let kinds = m
                .descendants()
                .filter(|e| e.tag_name().namespace() == Some(M))
                .map(|e| e.tag_name().name().to_string())
                .collect();
            let jc = m
                .parent()
                .filter(|p| p.has_tag_name((M, "oMathPara")))
                .and_then(|p| p.descendants().find(|c| c.has_tag_name((M, "jc"))))
                .and_then(|jc| jc.attribute((M, "val")))
                .map(str::to_string);
            (text, kinds, jc)
        })
        .collect()
}

#[test]
fn inline_math_is_office_math_on_its_line_and_the_next_paragraph_keeps_its_pitch() {
    let w = render(&format!(
        "{PAGE}Inline $x_i + y^2$ in a line.\n\nThe next paragraph.\n"
    ));
    let math = w.par("Inline  in a line.");
    let next = w.par("The next paragraph.");
    assert_eq!(math.line, next.line);
    assert!(math.drawings.is_empty(), "{:?}", math.drawings);
    let [(text, kinds, jc)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(text, "xi+y2");
    assert!(kinds.contains(&"sSub".into()) && kinds.contains(&"sSup".into()));
    assert_eq!(*jc, None, "inline, not a math paragraph");
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
}

#[test]
fn a_function_name_is_a_word_function_and_text_keeps_its_spaces() {
    let w = render(&format!(
        "{PAGE}$ lim_(x -> 0) (sin x) / x = cases(x & \"if\" x > 0, 0 & \"else\") $\n"
    ));
    let [(text, kinds, _)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(
        kinds.iter().filter(|k| *k == "func").count(),
        2,
        "{kinds:?}"
    );
    assert!(text.contains("if x"), "{text:?}");
    let xml = w.xml("word/document.xml");
    assert!(
        !xml.contains("<m:mcJc m:val=\"right\"/>"),
        "cases set flush left"
    );
}

#[test]
fn display_math_is_one_centred_math_paragraph() {
    let w = render(&format!(
        "{PAGE}Before.\n\n$ x = (a + b) / 2 $\n\nAfter the display.\n"
    ));
    assert_eq!(
        w.texts()
            .iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>(),
        ["Before.", "After the display."]
    );
    let [(text, kinds, jc)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(text, "x=a+b2");
    assert!(kinds.contains(&"f".into()), "{kinds:?}");
    assert_eq!(jc.as_deref(), Some("center"));
}

#[test]
fn a_numbered_equation_is_words_numbered_display_and_one_word_cannot_hold_is_a_picture() {
    let w = render(&format!(
        "{PAGE}#set math.equation(numbering: \"(1)\")\n\
         $ sum_(i=1)^n i $ <sum>\n\n$ #box[boxed] + 1 $\n\nSee @sum.\n"
    ));
    let [(text, kinds, jc)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(text, "i=1ni#(1)");
    assert!(kinds.contains(&"nary".into()), "{kinds:?}");
    assert_eq!(kinds[1], "eqArr", "{kinds:?}");
    assert_eq!(jc.as_deref(), Some("center"), "set in display style");
    let xml = w.xml("word/document.xml");
    let at = xml.find("<m:oMathPara>").expect("a math paragraph");
    let bookmark = xml[..at].rfind("w:bookmarkStart").expect("a bookmark");
    assert!(!xml[bookmark..at].contains("<w:p>"), "on the equation");
    assert!(xml.contains("<w:hyperlink w:anchor=\"_Ref1\">"), "{xml}");
    let pictured = w
        .body()
        .into_iter()
        .find(|p| !p.drawings.is_empty())
        .expect("a picture paragraph");
    assert!(w.has("docx::rasterized"), "{:?}", w.codes);
    assert!(
        pictured.drawings[0]
            .descr
            .as_deref()
            .is_some_and(|d| d.contains("boxed")),
        "{:?}",
        pictured.drawings[0].descr
    );
}

#[test]
fn a_figures_body_keeps_with_its_caption_and_the_caption_with_nothing() {
    let w = render(&format!(
        "{PAGE}#figure(block[The body.], caption: [Caption.])\n\nAfter.\n"
    ));
    let keeps: Vec<bool> = w.body().iter().map(|p| p.keep_next).collect();
    assert_eq!(keeps, [true, false, false], "{:?}", w.texts());
}

/// The text a header or footer part shows, in its paragraphs and text
/// boxes.
fn chrome_text(w: &word::Word, part: &str) -> String {
    w.part_paragraphs(part)
        .iter()
        .map(|p| {
            p.text.clone()
                + &p.drawings
                    .iter()
                    .map(|d| d.text.clone())
                    .collect::<String>()
        })
        .collect()
}

#[test]
fn a_section_with_no_footer_writes_an_empty_one_rather_than_inherit() {
    let w = render(&format!(
        "{PAGE}#set page(footer: [Foot A])\nFirst page.\n#pagebreak()\nSecond page.\n\
         #set page(footer: none)\nThird page, with no footer.\n"
    ));
    let sections = w.sections();
    assert_eq!(sections.len(), 2);
    let text = |part: &str| chrome_text(&w, part);
    let first: Vec<String> = sections[0].footers.iter().map(|(_, p)| text(p)).collect();
    assert_eq!(first, ["Foot A"]);
    let [(kind, part)] = &sections[1].footers[..] else {
        panic!("{:?}", sections[1].footers)
    };
    assert_eq!(kind, "default");
    assert_eq!(text(part), "");
    assert_eq!(sections[1].start.as_deref(), Some("nextPage"));
}

#[test]
fn a_running_header_that_changes_mid_flow_breaks_the_section_on_the_same_page() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 36pt, header: context {\n  \
         let hs = query(heading.where(level: 1).before(here()))\n  \
         if hs.len() > 0 [Running #hs.last().body] else [Front]\n})\n\
         = Alpha\n#lorem(70)\n\n= Beta\n#lorem(60)\n\n= Gamma\nShort.\n",
    );
    let sections = w.sections();
    assert!(sections.len() >= 2, "{} sections", sections.len());
    for s in &sections[1..] {
        assert_eq!(s.start.as_deref(), Some("continuous"));
    }
    assert!(w.body().iter().all(|p| !p.page_break_before));
    let headers: Vec<String> = sections
        .iter()
        .flat_map(|s| &s.headers)
        .map(|(_, p)| chrome_text(&w, p))
        .collect();
    assert!(headers.iter().any(|h| h == "Running Beta"), "{headers:?}");
}

#[test]
fn a_hint_on_what_it_cannot_apply_to_is_reported() {
    let misused = |body: &str| {
        let w = render(&format!("#let hints = qm.hints\n{PAGE}{body}\n"));
        w.has("docx::hint_unchecked")
    };
    assert!(misused(
        "#hints.label(1)[1.#h(4pt)]A label outside any list."
    ));
    assert!(misused("#hints.tabbed[A paragraph, not a grid.]"));
    assert!(misused("#hints.chrome[A paragraph, not a place.]"));
    assert!(!misused(
        "#hints.tabbed[#grid(columns: (auto, 1fr), [FROM:], [Here])]\n\
         #hints.chrome[#place(top + right)[Mark]]\n\
         #hints.list(((format: \"decimal\", suffix: \". \"),))[\n\
         #hints.label(1)[1.#h(4pt)]In a list.\n]"
    ));
}

#[test]
fn form_and_signature_fields_are_reported_as_left_out_with_their_pages_and_kinds() {
    let w = render(&format!(
        "{PAGE}Name: #qm.form-field(\"name\", type: \"text\", value: \"Ann\")\n\
         #pagebreak()\n\
         Signed: #qm.form-field(\"sig\", type: \"signature\")\n"
    ));
    let d = w
        .warnings
        .iter()
        .find(|d| d.code.as_deref() == Some("docx::form_field_declined"))
        .expect("form_field_declined");
    assert_eq!(d.args["count"], serde_json::json!(2));
    assert_eq!(d.args["pages"], serde_json::json!([1, 2]));
    assert_eq!(d.args["kinds"], serde_json::json!(["signature", "text"]));
    assert!(!render(&format!("{PAGE}No fields.\n")).has("docx::form_field_declined"));
}

#[test]
fn columns_in_the_flow_are_a_continuous_section_of_their_own() {
    let w = render(&format!(
        "{PAGE}Before.\n\n#columns(2)[Left column text.\n#colbreak()\nRight column text.]\n"
    ));
    assert!(!w.has("docx::columns_flattened"), "{:?}", w.codes);
    let sections = w.sections();
    let columns: Vec<Option<i64>> = sections.iter().map(|s| s.columns).collect();
    assert_eq!(columns, [None, Some(2)]);
    assert_eq!(sections[1].start.as_deref(), Some("continuous"));
    let cell = render(&format!(
        "{PAGE}#table(columns: 1)[#columns(2)[Left.\n#colbreak()\nRight.]]\n"
    ));
    assert!(cell.has("docx::columns_flattened"), "{:?}", cell.codes);
}

#[test]
fn a_colbreak_is_a_column_break_and_columns_keep_the_gap_after_a_table() {
    let w = render(&format!(
        "{PAGE}#table(columns: 1)[Grid.]\n\
         #columns(2)[Left column text.\n#colbreak()\nRight column text.]\n"
    ));
    let doc = w.xml("word/document.xml");
    let right = doc.find(">Right column text.<").expect("the right column");
    let left = doc.find(">Left column text.<").expect("the left column");
    let break_at = doc
        .find("<w:br w:type=\"column\"/>")
        .expect("a column break");
    assert!(left < break_at && break_at < right, "{doc}");
    let held = &doc[doc.find("</w:tbl>").unwrap()..left];
    assert_eq!(held.matches("<w:p>").count(), 3, "{held}");
}

#[test]
fn a_break_to_an_odd_or_even_page_starts_a_section_of_that_parity() {
    let w = render(&format!(
        "{PAGE}One.\n#pagebreak(to: \"odd\")\nThree.\n#pagebreak(to: \"even\")\n\
         #table(columns: 2)[A][B]\n"
    ));
    let starts: Vec<Option<String>> = w.sections().into_iter().map(|s| s.start).collect();
    assert_eq!(
        starts,
        [
            Some("nextPage".to_string()),
            Some("oddPage".to_string()),
            Some("evenPage".to_string())
        ]
    );
    assert!(!w.xml("word/document.xml").contains("pageBreakBefore"));
    assert_eq!(w.par("Three.").space_before, Some(0));
}

/// The left tab stops of the paragraph holding `text`, in twips.
fn stops(w: &word::Word, text: &str, kind: &str) -> Vec<i64> {
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let p = doc
        .descendants()
        .filter(|n| n.has_tag_name("p"))
        .find(|p| {
            p.descendants()
                .filter(|n| n.has_tag_name("t"))
                .filter_map(|n| n.text())
                .collect::<String>()
                .contains(text)
        })
        .unwrap_or_else(|| panic!("no paragraph holding {text:?}"));
    p.descendants()
        .filter(|n| n.has_tag_name("tab") && n.attribute((word::W, "val")) == Some(kind))
        .filter_map(|n| n.attributes().find(|a| a.name() == "pos"))
        .map(|a| a.value().parse().expect("twips"))
        .collect()
}

#[test]
fn a_run_set_flush_against_the_edge_after_a_gap_is_at_a_right_tab_stop() {
    let w = render(&format!(
        "{PAGE}Role #h(1fr) Dates \\\n Place #h(1fr) Remote\n\n\
         Short #h(2cm) mid #h(1fr) End\n\n\
         Name #h(1fr) Date #h(1cm)\n\n\
         #stack(dir: ltr, spacing: 1fr, [JOHN DOE], [12 Nov 2026])\n\n\
         #grid(columns: (1fr, 1fr), [Left #h(1fr) 2019], [Right #h(1fr) 2021])\n"
    ));
    assert_eq!(stops(&w, "Remote", "right"), [4800]);
    assert!(stops(&w, "Remote", "left").is_empty());
    assert_eq!(stops(&w, "End", "right"), [4800]);
    assert_eq!(stops(&w, "End", "left").len(), 1);
    assert_eq!(stops(&w, "12 Nov 2026", "right"), [4800]);
    assert!(stops(&w, "NameDate", "right").is_empty());
    assert_eq!(stops(&w, "NameDate", "left").len(), 1);
    assert_eq!(stops(&w, "2019", "right"), [2400]);
    assert_eq!(stops(&w, "2021", "right"), [2400]);

    let w = render(&format!(
        "{PAGE}#set page(columns: 2)\nName #h(1fr) Date\n#colbreak()\nOther #h(1fr) Year\n"
    ));
    let column = stops(&w, "NameDate", "right");
    assert_eq!(column.len(), 1, "{column:?}");
    assert!(column[0] < 2400, "{column:?}");
    assert_eq!(stops(&w, "OtherYear", "right"), column);
}

/// The `w:tcBorders` sides of the cell holding `text` that draw a line.
fn cell_lines(xml: &str, text: &str) -> Vec<String> {
    let cell = &xml[..xml.find(&format!(">{text}<")).expect(text)];
    let cell = &cell[cell.rfind("<w:tc>").expect("a cell")..];
    let borders = cell
        .split("<w:tcBorders>")
        .nth(1)
        .and_then(|b| b.split("</w:tcBorders>").next())
        .unwrap_or_default();
    borders
        .split("<w:")
        .filter(|side| side.contains("w:val=\"single\""))
        .filter_map(|side| side.split(' ').next())
        .map(str::to_string)
        .collect()
}

#[test]
fn a_tables_own_lines_are_its_cells_borders() {
    let w = render(&format!(
        "{PAGE}#table(columns: 3, stroke: none, table.hline(), [a], [b], [c], \
         table.hline(start: 2), [d], [e], [f], table.vline(x: 1, start: 1))\n\n\
         #grid(columns: 2, stroke: 1pt, [g], [h], grid.hline(y: 1, stroke: none))\n"
    ));
    let xml = w.xml("word/document.xml");
    let lines = |text| cell_lines(&xml, text);
    assert_eq!(lines("a"), ["top"]);
    assert_eq!(lines("c"), ["top", "bottom"]);
    assert_eq!(lines("d"), ["right"]);
    assert_eq!(lines("e"), ["left"]);
    assert_eq!(lines("f"), ["top"]);
    assert_eq!(lines("g"), ["top", "left", "right"]);
}

#[test]
fn an_image_inside_a_box_in_a_line_of_text_is_placed() {
    let w = render(&format!(
        "{PAGE}#let dot = image({DOT}, width: 20pt)\n\
         #block[Signed #box(block(dot))]\n"
    ));
    let pictures: Vec<_> = w
        .body()
        .into_iter()
        .flat_map(|p| p.drawings)
        .filter(|d| d.picture)
        .collect();
    assert_eq!(pictures.len(), 1, "{:?}", w.codes);
    assert_eq!(pictures[0].width, 20 * 12700);
}

#[test]
fn right_to_left_text_is_stored_in_reading_order_and_marked_right_to_left() {
    let fonts = "#set text(font: (\"TeX Gyre Termes\", \"Liberation Mono\"))\n";
    let w = word::render_hosted(&format!(
        "{PAGE}{fonts}#set text(lang: \"he\")\n\
         שלום _עולם_ זה 42 מבחן עם #text(lang: \"en\")[English *words*] כאן.\n\n\
         #align(left)[שמאל]\n\n\
         שם#h(0.3em)ערך #h(1em)סוף\n\n\
         #set text(lang: \"en\")\n\
         English then עברית _אחת_ שתיים then English.\n"
    ));
    let hebrew = w.par("שלום עולם זה 42 מבחן עם English words כאן.");
    assert!(hebrew.bidi);
    let run = |text: &str| {
        hebrew
            .runs
            .iter()
            .find(|r| r.text.contains(text))
            .unwrap_or_else(|| panic!("no run {text:?} in {:?}", hebrew.runs))
    };
    assert!(run("שלום").rtl && run("עולם").rtl);
    assert!(!run("words").rtl);
    assert_eq!(
        w.par("שמאל").jc.as_deref(),
        Some("right"),
        "left in a right-to-left paragraph is its end"
    );
    w.par("שם ערך סוף");
    assert!(!w.par("English then עברית אחת שתיים then English.").bidi);
    assert!(!w.has("docx::direction_dropped"), "{:?}", w.codes);

    let w = word::render_hosted(&format!("{PAGE}{fonts}#set text(lang: \"he\")\n- פריט\n"));
    assert!(w.has("docx::direction_dropped"), "{:?}", w.codes);
}

#[test]
fn a_task_box_is_a_ballot_box_character_ahead_of_its_items_text() {
    let w = render(&format!(
        "{PAGE}- #qm._qm-task(false)[open]\n- #qm._qm-task(true)[done]\n- #qm._qm-task(true)[]\n"
    ));
    let body = w.body();
    let texts: Vec<&str> = body.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["\u{2610} open", "\u{2612} done", "\u{2612}"]);
    assert!(body.iter().all(|p| p.drawings.is_empty()), "{body:#?}");
}

/// The `w:shd` fill of each `tag` (`pPr` or `rPr`) under the paragraph
/// whose text is `text`.
fn fills(w: &word::Word, text: &str, tag: &str) -> Vec<String> {
    let document = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&document).expect("well-formed");
    par(&document, text)
        .descendants()
        .filter(|n| n.has_tag_name(tag))
        .filter_map(|n| n.children().find(|c| c.has_tag_name("shd")))
        .filter_map(|n| attr(n, "fill"))
        .collect()
}

#[test]
fn a_painted_block_of_text_is_shaded_paragraphs_set_where_typst_set_them() {
    let body = |paint: &str| {
        format!(
            "{PAGE}Before #box(fill: yellow)[inline] it.\n\n\
             #block({paint}inset: 8pt)[One\n\nTwo]\n\nAfter.\n"
        )
    };
    let plain = render(&body(""));
    let w = render(&body("fill: luma(230), radius: 4pt, "));
    assert!(w.body().iter().all(|p| p.drawings.is_empty()));
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
    assert_eq!(fills(&w, "Before inline it.", "rPr"), ["FFDC00"]);
    assert_eq!(fills(&w, "One", "pPr"), ["E6E6E6"]);
    assert_eq!(fills(&w, "Two", "pPr"), ["E6E6E6"]);
    assert!(fills(&w, "After.", "pPr").is_empty());

    let before = |w: &word::Word, text: &str| {
        let body = w.body();
        let p = body.iter().find(|p| p.text == text).expect("paragraph");
        p.space_before.expect("space before")
    };
    let document = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&document).expect("well-formed");
    let edge = |side: &str| {
        let b = par(&document, "One")
            .descendants()
            .find(|n| n.has_tag_name(side))
            .expect("a border");
        let num = |name: &str| {
            attr(b, name)
                .and_then(|v| v.parse::<i64>().ok())
                .expect(name)
        };
        num("space") * 20 + (num("sz") * 20 + 4) / 8
    };
    for (text, edges) in [("One", edge("top")), ("Two", 0), ("After.", edge("bottom"))] {
        let (painted, plain) = (before(&w, text), before(&plain, text));
        assert!(
            (painted + edges - plain).abs() <= 1,
            "{text}: {painted} {plain}"
        );
    }
}

#[test]
fn a_drawn_curve_is_a_word_shape_of_its_outline() {
    let w = render(&format!(
        "{PAGE}#figure(circle(radius: 20pt, stroke: 1pt), caption: [Round])\n\
         #polygon(fill: luma(220), (0pt, 20pt), (20pt, 0pt), (40pt, 20pt))\n"
    ));
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<a:custGeom>").count(), 2, "{xml}");
    assert!(xml.contains("<a:cubicBezTo>") && xml.contains("<a:lnTo>"));
    assert!(!w.body_drawings().iter().any(|(_, d)| d.picture));
}

#[test]
fn a_heading_a_show_rule_sets_in_a_block_keeps_its_style_on_the_paragraph_printing_its_body() {
    let w = render(&format!(
        "{PAGE}#show heading.where(level: 1): it => block[#v(10pt) #smallcaps(it.body) #v(10pt)]\n\
         #show heading.where(level: 2): it => block(inset: 4pt, strong(it.body))\n\
         #show heading.where(level: 3): it => block[Part #parbreak() #it.body]\n\
         = Introduction\n\
         Body.\n\
         == Scope\n\
         More body.\n\
         === Label\n"
    ));
    assert_eq!(w.par("Introduction").style.as_deref(), Some("Heading1"));
    assert_eq!(w.par("Scope").style.as_deref(), Some("Heading2"));
    assert_eq!(w.par("Body.").style, None);
    assert_eq!(w.par("Label").style.as_deref(), Some("Heading3"));
    let part = w.par("Part");
    assert_eq!(part.style, None);
    assert!(part.keep_next);
}

#[test]
fn a_footnote_alone_in_its_paragraph_is_a_word_footnote() {
    let w = render(&format!(
        "{PAGE}Some text.\n\n#footnote[Alone.]\n\nText#footnote[After text.] then.\n\n\
         #footnote[Leading.] starts this.\n\n#footnote[First lone.]#footnote[Second lone.]\n\n\
         - #footnote[Listed.]\n\n#table(columns: 2, [Cell], footnote[Celled.])\n\nMore text.\n"
    ));
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let doc = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&doc).expect("well-formed");
    let marked = doc
        .descendants()
        .filter(|n| n.has_tag_name("p"))
        .filter(|p| {
            p.descendants()
                .any(|r| r.tag_name().name() == "footnoteReference")
        })
        .count();
    let notes = word::texts(&w.part_paragraphs("word/footnotes.xml"));
    let notes: Vec<&str> = notes
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(
        notes,
        [
            "Alone.",
            "After text.",
            "Leading.",
            "First lone.",
            "Second lone.",
            "Listed.",
            "Celled."
        ]
    );
    assert_eq!(marked, 6);
}

/// The drawings of the header of `kind` in each section.
fn header_drawings(w: &word::Word, kind: &str) -> Vec<Vec<word::Drawing>> {
    w.sections()
        .iter()
        .map(|s| {
            s.headers
                .iter()
                .filter(|(k, _)| k == kind)
                .flat_map(|(_, part)| w.part_paragraphs(part))
                .flat_map(|p| p.drawings)
                .collect()
        })
        .collect()
}

#[test]
fn a_page_background_is_a_header_shape_behind_the_text_of_the_pages_that_draw_it() {
    const BAND: &str = "place(right + top, rect(fill: red, height: 100%, width: 60pt))";
    let long = "Lorem ipsum dolor sit amet. ".repeat(60);
    let w = render(&format!(
        "{PAGE}#set page(background: {BAND})\n#grid(columns: (1fr, 60pt), [{long}], [Side.])\n"
    ));
    let bands = header_drawings(&w, "default");
    assert_eq!(bands.len(), 1, "{bands:?}");
    assert_eq!(bands[0].len(), 1, "{bands:?}");
    assert!(bands[0][0].behind);
    assert!(w.body_drawings().is_empty());

    let w = render(&format!(
        "{PAGE}#set page(background: context if here().page() == 1 {{ {BAND} }})\n\
         One.\n#pagebreak()\nTwo.\n#pagebreak()\nThree.\n"
    ));
    assert_eq!(header_drawings(&w, "first")[0].len(), 1);
    assert!(header_drawings(&w, "default")[0].is_empty());

    let w = render(&format!(
        "{PAGE}#set page(background: {BAND})\nOne.\n#pagebreak()\nTwo.\n\
         #set page(background: rect(fill: blue, width: 40pt, height: 40pt))\nThree.\n"
    ));
    let widths: Vec<Vec<i64>> = header_drawings(&w, "default")
        .iter()
        .map(|s| s.iter().map(|d| d.width).collect())
        .collect();
    assert_eq!(widths.len(), 2, "{widths:?}");
    assert_ne!(widths[0], widths[1]);
}

#[test]
fn a_shape_in_a_table_cell_is_anchored_in_a_paragraph_of_that_cell() {
    let long = "Lorem ipsum dolor sit amet. ".repeat(60);
    let w = render(&format!(
        "{PAGE}#grid(columns: (1fr, 80pt), column-gutter: 10pt,\n\
         [{long}\n\n#rect(width: 30pt, height: 10pt, fill: red)\n\nBelow the first.],\n\
         [Side.\n\n#rect(width: 40pt, height: 10pt, fill: red)])\n\nAfter.\n"
    ));
    let held: Vec<(word::Par, word::Drawing)> = w
        .body()
        .into_iter()
        .flat_map(|p| p.drawings.clone().into_iter().map(move |d| (p.clone(), d)))
        .collect();
    assert_eq!(held.len(), 2, "{held:?}");
    for (p, d) in &held {
        assert!(p.in_table, "{p:?}");
        assert_eq!(d.x, Some(("column".into(), 0)));
    }
    let offset = |text: &str| {
        let (_, d) = held
            .iter()
            .find(|(p, _)| p.text == text)
            .unwrap_or_else(|| panic!("no drawing in {text:?}: {held:?}"));
        let (from, y) = d.y.clone().expect("anchored");
        assert_eq!(from, "paragraph");
        (y, d.height)
    };
    let below = w.par("Below the first.");
    let (y, height) = offset("Below the first.");
    let above = below.space_before.expect("space before") * 635;
    assert!(
        y >= 0 && y + height <= above,
        "{y} + {height} against {above}"
    );
    let (y, _) = offset("Side.");
    assert!(y > 0, "{y}");
}

#[test]
fn a_table_in_a_table_cell_keeps_the_gap_above_it() {
    let w = render(&format!(
        "{PAGE}#grid(columns: (1fr, 1fr), [Main.],\n\
         [Text above.\n#block(above: 30pt, table(columns: 1, [In]))])\n"
    ));
    let above = w.par("Text above.");
    assert!(above.in_table);
    let after = above.space_after.expect("space after");
    assert!((400..700).contains(&after), "{above:?}");
}

#[test]
fn a_vector_picture_carries_an_svg_copy_with_its_text_outlined_and_a_gradient_stays_a_png() {
    let svg = r#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 200 100'><circle cx='50' cy='50' r='30' fill='orange'/><text x='100' y='60' font-size='20'>label</text></svg>"#;
    let w = render(&format!(
        "{PAGE}#curve(curve.move((0pt, 0pt)), curve.cubic((20pt, 40pt), (60pt, -40pt), (80pt, 0pt)), stroke: (paint: blue, dash: \"dashed\"))\n\n\
         #rotate(20deg, text(fill: red)[Turned])\n\n\
         #image(bytes(\"{svg}\"), width: 4cm, height: 1cm, fit: \"stretch\")\n\n\
         #rect(width: 2cm, height: 1cm, fill: gradient.radial(red, blue))\n"
    ));
    let svgs = svgs(&w);
    assert_eq!((w.media(".png").len(), svgs.len()), (4, 3));
    assert!(
        svgs.iter()
            .all(|s| s.starts_with("<svg") && !s.contains("<text"))
    );
    assert!(
        svgs.iter()
            .any(|s| s.contains("viewBox=\"0 0 200 100\" preserveAspectRatio=\"none\""))
    );
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<asvg:svgBlip").count(), 3);
    assert!(w.xml("[Content_Types].xml").contains("Extension=\"svg\""));
    assert!(
        w.xml("word/_rels/document.xml.rels")
            .contains("Target=\"media/image")
    );
}

#[test]
fn a_numbering_function_that_prints_a_counted_pattern_is_words_own_list() {
    let w = render(&format!(
        "{PAGE}#set enum(numbering: n => text(fill: rgb(\"#e94845\"))[#n.])\n+ It also\n+ works with\n+ numbered lists!\n"
    ));
    assert!(!w.has("docx::list_marker_replaced"), "{:?}", w.codes);
    let numbering = w.xml("word/numbering.xml");
    assert!(
        numbering.contains("<w:lvlText w:val=\"%1.\"/>"),
        "{numbering}"
    );
    assert!(numbering.contains("E94845"), "{numbering}");
}

#[test]
fn the_documents_title_takes_words_title_style_and_no_outline_level() {
    let w = render(&format!(
        "{PAGE}#set document(title: [Report])\n#title()\n\nBody.\n"
    ));
    assert_eq!(w.par("Report").style.as_deref(), Some("Title"));
    let styles = w.xml("word/styles.xml");
    let styles = roxmltree::Document::parse(&styles).unwrap();
    let title = styles
        .descendants()
        .find(|s| s.has_tag_name("style") && attr(*s, "styleId").as_deref() == Some("Title"))
        .expect("a Title style");
    assert!(val(title, "outlineLvl").is_none());
    assert_eq!(w.par("Body.").style, None);
}

#[test]
fn a_gif_keeps_its_own_bytes_and_a_redrawn_image_keeps_its_alt_text() {
    let gif = "(71, 73, 70, 56, 57, 97, 1, 0, 1, 0, 128, 0, 0, 0, 0, 0, 255, 255, 255, 33, 249, 4, 1, 0, 0, 0, 0, 44, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 68, 1, 0, 59)";
    let descrs = |w: &word::Word| -> Vec<Option<String>> {
        w.body_drawings()
            .into_iter()
            .map(|(_, d)| d.descr)
            .collect()
    };
    let w = render(&format!(
        "{PAGE}#image(bytes({gif}), width: 20pt, alt: \"A dot\")\n"
    ));
    let gifs = w.media(".gif");
    assert_eq!(gifs.len(), 1);
    assert!(gifs[0].starts_with(b"GIF89a"));
    assert!(
        w.xml("[Content_Types].xml")
            .contains(r#"Extension="gif" ContentType="image/gif""#)
    );
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
    assert_eq!(descrs(&w), [Some("A dot".into())]);

    let svg = r#"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 10'><rect width='20' height='10' fill='teal'/></svg>"#;
    let w = render(&format!(
        "{PAGE}#image(bytes(\"{svg}\"), width: 40pt, alt: \"Sales by quarter\")\n"
    ));
    assert!(w.has("docx::rasterized"), "{:?}", w.codes);
    assert_eq!(descrs(&w), [Some("Sales by quarter".into())]);
}

#[test]
fn a_sticky_block_stays_whole_and_with_what_follows() {
    let w = render(&format!(
        "{PAGE}#block(sticky: true)[First of two.\n\nSecond of two.]\nAfter.\n"
    ));
    let xml = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&xml).expect("well-formed");
    let has = |text: &str, tag: &str| {
        par(&document, text)
            .descendants()
            .any(|d| d.has_tag_name(tag))
    };
    for text in ["First of two.", "Second of two."] {
        assert!(
            has(text, "keepLines") && has(text, "keepNext"),
            "{text}: {xml}"
        );
    }
    assert!(!has("After.", "keepLines") && !has("After.", "keepNext"));
}

#[test]
fn a_rule_or_repeat_set_in_a_line_keeps_its_width_and_a_closing_leader_is_a_tab() {
    let w = render(&format!(
        "{PAGE}State of #box(width: 3cm, repeat[\\_]) \\\n\
         County of #box(width: 3cm, line(length: 100%)) and #box(width: 1cm, line(length: 100%)) \\\n\
         Dots #box(width: 1fr, repeat[.]) 12\n\n\
         1 #h(2em) #text(fill: rgb(\"#333333\"))[Introduction] \
         #box(width: 1fr, line(length: 100%, stroke: (paint: rgb(\"#aa0000\"), dash: \"dotted\"))) 4\n\n\
         A #box(width: 2cm, repeat[ab]) B\n"
    ));
    let doc = w.xml("word/document.xml");
    assert!(!doc.contains(r#"w:leader="underscore""#), "{doc}");
    assert_eq!(
        doc.matches(r#"<w:tab w:val="right" w:leader="dot""#)
            .count(),
        2,
        "{doc}"
    );
    assert_eq!(doc.matches("<w:u w:val=\"single\"/>").count(), 2, "{doc}");
    assert!(
        doc.contains(r#"<w:color w:val="AA0000"/>"#),
        "the leader takes the rule's ink: {doc}"
    );
    assert!(
        doc.contains(r#"<w:tab w:val="left" w:pos="#),
        "the gap before the title: {doc}"
    );
    assert!(
        w.body()
            .iter()
            .flat_map(|p| &p.drawings)
            .all(|d| !d.anchored),
        "{doc}"
    );
    let texts = w.texts();
    assert!(
        texts.iter().any(|t| t.contains("State of ____")),
        "{texts:?}"
    );
    assert!(texts.iter().all(|t| !t.contains("..")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("abab")), "{texts:?}");
}

#[test]
fn a_placed_grids_box_holds_what_the_grid_does() {
    for (place, top, left, last) in [
        (
            "dx: 350pt, block(width: 100pt,
               grid(columns: 1fr, [Date \\ October 2, 2026], [Last day \\ October 16]))",
            72.0,
            422.0,
            "October 16",
        ),
        (
            "dy: 100pt, block(width: 300pt)[
               #grid(columns: (1fr, 1fr), column-gutter: 20pt, row-gutter: 3pt,
                 block(height: 21pt, width: 100%, stroke: (bottom: 0.5pt)),
                 block(height: 21pt, width: 100%, stroke: (bottom: 0.5pt)), [Signed], [Date])
               Terms apply in full.]",
            172.0,
            72.0,
            "Terms apply in full.",
        ),
        (
            "dy: 200pt, block(width: 300pt,
               grid(columns: (1fr, 1fr), column-gutter: 20pt, rows: (40pt, auto), align: bottom,
                 [Name one], [Name two], [Title one], [Title two]))",
            272.0,
            72.0,
            "Title two",
        ),
    ] {
        let quill = word::plain(&format!(
            "#set page(width: 612pt, height: 792pt, margin: 72pt)\nBody.\n#place(top + left, {place})\n"
        ));
        let w = word::render_quill(&quill);
        assert!(w.codes.is_empty(), "{place}: {:?}", w.codes);
        let body = w.body();
        let held = body
            .iter()
            .flat_map(|p| &p.drawings)
            .find(|d| d.text.contains(last))
            .unwrap_or_else(|| panic!("{place}: no box holds {last:?}"));
        let pt = |emu: i64| emu as f64 / 12700.0;
        let (x, y) = (
            pt(held.x.as_ref().unwrap().1),
            pt(held.y.as_ref().unwrap().1),
        );
        assert!((x - left).abs() < 1.0, "{place}: the box starts at {x}");
        // The box opens above the grid by what Word's line is taller than Typst's.
        assert!(
            (top - 6.0..top + 1.0).contains(&y),
            "{place}: the box tops out at {y}"
        );
        let foot = word::typst_baseline(&quill, last);
        assert!(
            y + pt(held.height) > foot,
            "{place}: the box ends above {foot}"
        );
        let xml = w.xml("word/document.xml");
        assert!(!xml.contains("<w:tblInd w:w=\"-"), "{place}");
        let columns: f64 = xml
            .split("<w:gridCol w:w=\"")
            .skip(1)
            .map(|c| c.split('"').next().unwrap().parse::<f64>().unwrap() / 20.0)
            .sum();
        assert!(pt(held.width) + 0.1 >= columns, "{place}: {columns}");
    }
}
