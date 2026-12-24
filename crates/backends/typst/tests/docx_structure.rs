//! The structure a DOCX render writes: paragraphs, styles, sections and
//! anchors, read back from the package.

mod common;
mod word;

use word::render;

const PAGE: &str = "#set page(width: 300pt, height: 300pt, margin: 30pt)\n";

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

/// Past `aa` the two letter counts part: Typst's next is `ab`, Word's `bb`.
#[test]
fn a_lettered_list_word_would_count_otherwise_is_printed() {
    let list = |items: usize| {
        let items = "+ item\n".repeat(items);
        render(&format!("{PAGE}#set enum(numbering: \"a)\")\n{items}"))
    };
    let counted = list(27);
    assert!(
        !counted.has("docx::list_marker_replaced"),
        "{:?}",
        counted.codes
    );
    let printed = list(28);
    assert!(
        printed.has("docx::list_marker_replaced"),
        "{:?}",
        printed.codes
    );
    let last = printed.texts().pop().expect("an item");
    assert!(last.starts_with("ab)"), "{last}");
}

/// What Word numbers a paragraph with: its `w:num`, level, the level's
/// definition and the num's start override.
#[derive(Debug)]
struct Numbered {
    num: String,
    level: String,
    format: String,
    text: String,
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
        text: val(lvl, "lvlText").expect("a text"),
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
fn a_full_marker_prints_its_enum_ancestors_numbers() {
    let w = render(&format!(
        "{PAGE}#set enum(full: true, numbering: \"1.a.i.\")\n+ one\n  + one a\n  + one b\n    + deep\n+ two\n  - bullet\n    + under\n"
    ));
    let n = |t: &str| numbered(&w, t).expect("numbered");
    assert!(n("deep").text.starts_with("1.b."), "{:?}", n("deep"));
    assert!(n("under").text.starts_with("2."), "{:?}", n("under"));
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
fn a_printed_label_with_no_body_keeps_a_paragraph_of_its_own() {
    let w = render(&format!(
        "{PAGE}#set enum(numbering: n => [Step #(n * n):])\n+ one\n+\n+ three\n"
    ));
    assert!(w.texts().iter().any(|t| t == "Step 4:"), "{:?}", w.texts());
    let document = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&document).expect("well-formed");
    let ind = par(&document, "Step 1:one")
        .descendants()
        .find(|d| d.has_tag_name("ind"))
        .expect("an indent");
    assert!(attr(ind, "hanging").is_some(), "{ind:?}");
    let numbering = w.xml("word/numbering.xml");
    let numbering = roxmltree::Document::parse(&numbering).expect("well-formed");
    assert!(
        numbering
            .descendants()
            .filter(|a| a.has_tag_name("abstractNum"))
            .all(|a| a.children().any(|l| l.has_tag_name("lvl"))),
        "a printed list leaves an empty abstract numbering"
    );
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
fn letter_spacing_is_carried_and_kerning_is_not_read_as_it() {
    let w = render(&format!(
        "{PAGE}#text(tracking: 3pt)[SPACED OUT] normal AVATAR WAVE.\n"
    ));
    let doc = w.xml("word/document.xml");
    let spacing = |text: &str| {
        let run = &doc[..doc.find(text).expect(text)];
        let run = &run[run.rfind("<w:r>").expect("a run")..];
        run.find(r#"<w:spacing w:val=""#)
            .map(|i| run[i + 18..].split('"').next().unwrap().to_string())
    };
    assert_eq!(spacing("SPACED OUT").as_deref(), Some("60"));
    assert_eq!(spacing("normal"), None);
}

#[test]
fn a_rule_in_the_flow_is_a_border_kept_with_its_heading_and_a_placed_one_is_a_shape() {
    let w = render(&format!(
        "{PAGE}#show heading: it => block(sticky: true)[#it.body #block(line(length: 100%))]\n\
         = Experience\nSome text.\n"
    ));
    let body = w.body();
    for p in &body {
        eprintln!("IND {:?} {:?} {}", p.ind_left, p.page, p.text);
    }
    eprintln!(
        "{}",
        w.xml("word/document.xml")
            .split("<w:sectPr")
            .last()
            .unwrap()
    );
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
fn a_table_keeps_with_what_its_block_or_figure_keeps_it_with() {
    let w = render(&format!(
        "{PAGE}#block(breakable: false)[AGREED:\n\
         #grid(columns: 2, [For A], [For B])\n\
         #grid(columns: 2, [Sign A], [Sign B])]\nAfter.\n"
    ));
    for text in ["AGREED:", "For A", "For B"] {
        assert!(w.par(text).keep_next, "{text}");
    }
    assert!(
        !w.par("Sign A").keep_next,
        "the block's last row is not kept with what follows the block"
    );

    let w = render(&format!(
        "{PAGE}#set figure.caption(position: bottom)\n\
         #figure(table(columns: 1, [Cell]), caption: [Cap])\n"
    ));
    assert!(
        w.par("Cell").keep_next,
        "a figure's table keeps with its caption"
    );
}

#[test]
fn a_centred_text_box_is_as_wide_as_its_wrapped_lines_and_centred_on_them() {
    let w = render(
        "#set page(width: 400pt, height: 300pt, margin: 20pt)\n\
         #place(top + left, dx: 50pt, dy: 20pt, block(width: 120pt, \
         align(center)[Several words that wrap over a few lines here]))\n\
         #place(top + left, dx: 200pt, dy: 120pt, block(width: 100pt, align(center)[Alone]))\n\
         Text.\n",
    );
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let span = |text: &str| -> (f64, f64) {
        let anchor = doc
            .descendants()
            .find(|n| {
                n.tag_name().name() == "anchor"
                    && n.descendants()
                        .any(|t| t.text().is_some_and(|t| t.contains(text)))
            })
            .expect("the text box");
        let child = |name: &str| {
            anchor
                .children()
                .find(|c| c.tag_name().name() == name)
                .expect("a child")
        };
        let x: f64 = child("positionH")
            .descendants()
            .find_map(|n| n.text())
            .expect("an offset")
            .parse()
            .unwrap();
        let cx: f64 = child("extent").attribute("cx").unwrap().parse().unwrap();
        (x / 12700.0, cx / 12700.0)
    };
    let (x, width) = span("Several");
    assert!(
        (100.0..=130.0).contains(&width),
        "wrapped lines set in 120 pt sit in a box {width} pt wide"
    );
    assert!(
        (x + width / 2.0 - 130.0).abs() < 8.0,
        "box centred at {}",
        x + width / 2.0
    );
    let (x, width) = span("Alone");
    assert!(
        (x + width / 2.0 - 270.0).abs() < 1.0,
        "one line's box is centred at {}",
        x + width / 2.0
    );
}

#[test]
fn a_one_line_text_box_is_as_tall_as_its_line() {
    let w = render(&format!(
        "{PAGE}#place(top + center, dy: 20pt, text(size: 48pt)[CUI])\nText.\n"
    ));
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let anchor = doc
        .descendants()
        .find(|n| {
            n.tag_name().name() == "anchor" && n.descendants().any(|t| t.text() == Some("CUI"))
        })
        .expect("the text box");
    let emu = |n: roxmltree::Node, a: &str| -> f64 { n.attribute(a).unwrap().parse().unwrap() };
    let extent = anchor
        .children()
        .find(|c| c.tag_name().name() == "extent")
        .expect("an extent");
    let line = anchor
        .descendants()
        .find(|n| n.tag_name().name() == "spacing" && n.attributes().any(|a| a.name() == "line"))
        .and_then(|n| n.attributes().find(|a| a.name() == "line"))
        .map(|a| a.value().parse::<f64>().unwrap())
        .expect("an exact line");
    assert!(
        emu(extent, "cy") / 12700.0 >= line / 20.0,
        "a box {} pt tall clips a {} pt line",
        emu(extent, "cy") / 12700.0,
        line / 20.0
    );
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
fn a_block_filling_exactly_its_grid_shades_the_grids_cells() {
    let w = render(&format!(
        "{PAGE}#block(fill: rgb(\"#15233b\"))[#grid(columns: (1fr, 1fr), inset: 9pt, \
         [Subtotal], [Total])]\n= After\nText.\n"
    ));
    let document = w.xml("word/document.xml");
    assert_eq!(
        document.matches("w:fill=\"15233B\"").count(),
        2,
        "{document}"
    );
    assert!(!document.contains("srgbClr val=\"15233B\""), "{document}");
}

#[test]
fn a_painted_block_in_a_box_keeps_its_text_in_the_line() {
    let w = render(&format!(
        "{PAGE}#box(rect(fill: gray, inset: (x: 5pt, top: 40pt, bottom: 5pt))[Logo]) Name\n\n\
         #box(block(fill: gray, inset: 2pt)[Tag]) after\n"
    ));
    let texts = w.texts();
    assert!(
        texts[0].contains("Logo") && texts[0].contains("Name"),
        "{texts:?}"
    );
    assert!(texts[1].contains("Tag"), "{texts:?}");
    let document = w.xml("word/document.xml");
    assert_eq!(document.matches("<wp:anchor").count(), 1, "{document}");
    assert!(document.contains("w:fill=\"AAAAAA\""), "{document}");
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
}

#[test]
fn a_block_around_its_grid_grows_the_grids_outer_cells_to_its_edges() {
    let w = render(&format!(
        "{PAGE}#block(fill: rgb(\"#e9edf2\"), stroke: (left: 3pt + rgb(\"#b8892b\")), \
         inset: 12pt, width: 100%)[#grid(columns: (1fr, auto), [Name], [Address])]\n= After\n"
    ));
    let document = w.xml("word/document.xml");
    assert_eq!(
        document.matches("w:fill=\"E9EDF2\"").count(),
        2,
        "{document}"
    );
    assert!(!document.contains("<wp:anchor"), "{document}");
    assert!(
        document
            .contains("<w:left w:val=\"single\" w:sz=\"24\" w:space=\"0\" w:color=\"B8892B\"/>"),
        "{document}"
    );
    assert!(
        document.contains("<w:left w:w=\"240\" w:type=\"dxa\"/>"),
        "{document}"
    );
}

#[test]
fn a_heading_its_show_rule_boxes_keeps_the_box_as_its_frame() {
    let w = render(&format!(
        "{PAGE}#show heading: it => rect(width: 100%, stroke: 0.7pt)[#h(1fr) #it.body #h(1fr)]\n\
         = Annexes\nText.\n"
    ));
    let document = w.xml("word/document.xml");
    let heading = &document[..document.find("Text.").expect("body")];
    assert_eq!(heading.matches("w:val=\"single\"").count(), 4, "{heading}");
    assert!(heading.contains("<w:jc w:val=\"center\"/>"), "{heading}");
}

#[test]
fn a_drawing_between_two_grids_is_anchored_in_the_spacer_between_them() {
    let w = render(&format!(
        "{PAGE}#grid(columns: 2, [A], [B])\n#v(6pt)\n\
         #block(width: 100%, height: 1.5pt, fill: navy)\n#v(6pt)\n\
         #grid(columns: 2, [C], [D])\n= After\nText.\n"
    ));
    let document = w.xml("word/document.xml");
    let anchor = document.find("<wp:anchor").expect("the rule");
    let heading = document.find(">After<").expect("the heading");
    let second = document.rfind("<w:tbl>").expect("the second grid");
    assert!(anchor < second && second < heading, "{document}");
}

#[test]
fn a_rounded_pill_is_a_rounded_rectangle_and_a_wrapped_rounded_card_a_frame() {
    let w = render(&format!(
        "{PAGE}Status #box(fill: rgb(\"#e6f4ea\"), inset: 4pt, radius: 8pt)[PAID]\n\n\
         #block(fill: rgb(\"#fef7e0\"), inset: 8pt, radius: 8pt)[{}]\n\n\
         #block(fill: rgb(\"#e8f0fe\"), stroke: 1pt + blue, inset: 6pt, radius: 6pt)[Urgent]\n",
        "A rounded card around a paragraph long enough to wrap onto more lines. ".repeat(3)
    ));
    let document = w.xml("word/document.xml");
    assert_eq!(
        document.matches("prst=\"roundRect\"").count(),
        2,
        "{document}"
    );
    assert!(!document.contains("w:fill=\"E6F4EA\""), "{document}");
    let paid = &document[..document.find(">PAID<").expect("the pill text")];
    let paid = &paid[..paid.rfind("<w:r>").expect("the pill run")];
    let space = &paid[paid.rfind("<w:r>").expect("the space before it")..];
    assert!(space.contains("<w:spacing w:val=\"80\"/>"), "{space}");
    assert!(!document.contains("w:fill=\"E8F0FE\""), "{document}");
    assert!(document.contains("w:fill=\"FEF7E0\""), "{document}");
    let urgent = &document[document.rfind("roundRect").expect("the tag")..];
    assert!(urgent.contains("<a:ln w=\"12700\">"), "{urgent}");
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
}

#[test]
fn a_heading_its_show_rule_sets_in_a_full_width_box_is_framed_by_it() {
    let w = render(&format!(
        "{PAGE}#show heading: it => box(width: 100%, stroke: 0.7pt, inset: 6pt)[#h(1fr) #it.body #h(1fr)]\n\
         = Annexes\nText.\n"
    ));
    let document = w.xml("word/document.xml");
    let heading = &document[..document.find("Text.").expect("body")];
    assert_eq!(heading.matches("w:val=\"single\"").count(), 4, "{heading}");
    assert!(!heading.contains("<w:bdr"), "{heading}");
    assert!(heading.contains("<w:jc w:val=\"center\"/>"), "{heading}");
}

#[test]
fn a_page_fill_is_a_full_page_shape_behind_each_page_it_tints() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, fill: rgb(\"#f4ecd8\"))\nTinted.\n\
         #pagebreak()\n#set page(fill: none)\nWhite.\n",
    );
    let section = &w.sections()[0];
    let part = |kind: &str| {
        let name = &section
            .headers
            .iter()
            .find(|(t, _)| t == kind)
            .expect(kind)
            .1;
        w.xml(name)
    };
    let (first, rest) = (part("first"), part("default"));
    assert!(
        first.contains("F4ECD8") && first.contains("behindDoc=\"1\""),
        "{first}"
    );
    assert!(first.contains("cx=\"3810000\" cy=\"3810000\""), "{first}");
    assert!(!rest.contains("F4ECD8"), "{rest}");
}

#[test]
fn a_dotted_or_dashed_underline_is_a_dotted_or_dashed_word_underline() {
    let w = render(&format!(
        "{PAGE}#underline(stroke: (dash: \"dotted\"))[Dots] \
         #underline(stroke: (dash: \"dashed\"))[Dashes] #underline[Plain]\n"
    ));
    let document = w.xml("word/document.xml");
    for style in ["dotted", "dash", "single"] {
        assert!(
            document.contains(&format!("<w:u w:val=\"{style}\"/>")),
            "{style}: {document}"
        );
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
fn an_aligned_box_in_a_grid_cell_is_aligned_not_indented() {
    let w = render(&format!(
        "{PAGE}#grid(columns: (1fr, 2in), [Left], align(right, box[18 November 2026]))\n\
         #align(center)[Centred alone]\n"
    ));
    let date = w.par("18\u{a0}November\u{a0}2026");
    assert!(date.in_table);
    assert_eq!(date.jc.as_deref(), Some("right"));
    assert_eq!(date.ind_left, None);
    let centred = w.par("Centred alone");
    assert_eq!(centred.jc.as_deref(), Some("center"));
    assert_eq!(centred.ind_left, None);
}

#[test]
fn paragraphs_in_aligned_inline_boxes_keep_their_text_and_right_edge() {
    let w = render(&format!(
        r#"{PAGE}
#show heading.where(level: 2): it => it.body
#block[Meeting #box(width: 1fr)[#align(right)[#par[January]]]]
#block[#heading(level: 2, outlined: false)[Role]#box(width: 1fr)[#align(right)[#par[Harbor]]]]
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
    assert_eq!(val(par(&doc, "Harbor"), "jc").as_deref(), Some("right"));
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
fn a_raw_block_in_a_centred_figure_keeps_its_lines_aligned_to_its_start() {
    let w = render(&format!(
        "{PAGE}#figure(```\ndef f():\n    return 1\n```, caption: [Code])\n\
         #figure({{ set raw(align: center); ```\nshort\na longer line\n``` }}, caption: [Centred])\n"
    ));
    let def = w.par("def f():");
    let ret = w.par("    return 1");
    assert_eq!(def.jc, None);
    assert_eq!(ret.jc, None);
    assert!(def.ind_left.is_some_and(|l| l > 0), "{def:?}");
    assert_eq!(def.ind_left, ret.ind_left);
    assert_eq!(w.par("short").jc.as_deref(), Some("center"));
    assert_eq!(w.par("Listing\u{a0}1: Code").jc.as_deref(), Some("center"));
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
fn a_footer_of_two_lines_is_two_paragraphs() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 40pt, numbering: \"1\", \
         footer: [#align(center)[#context counter(page).display()] #align(center)[MARKING]])\n\
         Body text.\n",
    );
    let sections = w.sections();
    let (_, footer) = &sections[0].footers[0];
    let pars = w.part_paragraphs(footer);
    let boxes: Vec<Vec<String>> = pars
        .iter()
        .flat_map(|p| &p.drawings)
        .map(|d| d.lines.clone())
        .collect();
    assert_eq!(boxes, [["1", "MARKING"]]);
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
        [("Title across".into(), true), ("Body text.".into(), false)]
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
fn an_embedded_face_is_cut_to_the_characters_the_document_shows() {
    let shown = "Café über α";
    let w = render(&format!("{PAGE}{shown}\n"));
    let table = w.xml("word/fontTable.xml");
    let table = roxmltree::Document::parse(&table).expect("well-formed");
    let font = table
        .descendants()
        .find(|n| n.has_tag_name("font") && n.children().any(|c| c.has_tag_name("embedRegular")))
        .expect("an embedded face");
    let embed = font
        .children()
        .find(|c| c.has_tag_name("embedRegular"))
        .unwrap();
    let key: Vec<u8> = attr(embed, "fontKey")
        .unwrap()
        .chars()
        .filter_map(|c| c.to_digit(16))
        .collect::<Vec<_>>()
        .chunks(2)
        .map(|p| (p[0] << 4 | p[1]) as u8)
        .rev()
        .collect();
    let mut data = w
        .parts
        .iter()
        .find(|(name, _)| name == "word/fonts/font1.odttf")
        .expect("font part")
        .1
        .clone();
    for (i, b) in data.iter_mut().take(32).enumerate() {
        *b ^= key[i % 16];
    }

    let whole = include_bytes!("../src/fonts/Roboto.ttf");
    assert!(
        data.len() * 4 < whole.len(),
        "{} of {}",
        data.len(),
        whole.len()
    );
    let face = ttf_parser::Face::parse(&data, 0).expect("a face");
    for c in shown.chars().chain(['0', '9']) {
        assert!(face.glyph_index(c).is_some(), "{c:?} is unmapped");
    }
    let family = face
        .names()
        .into_iter()
        .filter(|n| n.name_id == ttf_parser::name_id::FAMILY)
        .find_map(|n| n.to_string());
    assert_eq!(family, attr(font, "name"));
    assert!(w.xml("word/settings.xml").contains("<w:saveSubsetFonts/>"));
}

#[test]
fn a_rule_under_a_heading_on_a_page_in_columns_spans_its_column() {
    let w = render(
        "#set page(width: 400pt, height: 300pt, margin: 30pt, columns: 2)\n\
         #show heading: it => stack(spacing: 3pt, it.body, line(length: 100%))\n\
         = Before starting\nText.\n",
    );
    let rule = w.body().into_iter().find(|p| p.rule).expect("a rule");
    assert!(rule.ind_right.unwrap_or(0).abs() < 20, "{rule:?}");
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
fn small_capitals_in_a_face_without_them_print_as_typst_prints_them() {
    let w = render(&format!(
        "{PAGE}#set text(font: \"Noto Sans Math\")\nPlain #smallcaps[Introduction] text.\n"
    ));
    assert!(!w.xml("word/document.xml").contains("w:smallCaps"));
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
fn small_capitals_around_a_heading_with_a_rule_below_stay_small_caps() {
    let w = render(&format!(
        "{PAGE}#show heading: it => block[#smallcaps(it.body) #v(-1em) #line(length: 100%)]\n\
         = Education\nBody.\n"
    ));
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let p = par(&doc, "Education");
    assert_eq!(val(p, "pStyle").as_deref(), Some("Heading1"));
    assert!(p.descendants().any(|d| d.has_tag_name("smallCaps")));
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
fn a_centred_numbered_heading_keeps_its_gap_as_a_space_not_a_tab() {
    let w = render(&format!(
        "{PAGE}#show heading: it => align(center, block[#counter(heading).display(\"I.\") \
         #h(7pt, weak: true)#it.body])\n#set heading(numbering: \"I.\")\n= Introduction\n"
    ));
    let document = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&document).expect("well-formed");
    let p = par(&document, "I. Introduction");
    assert!(!p.descendants().any(|d| d.has_tag_name("tab")));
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
fn an_appendix_number_is_its_letter_and_a_page_field() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, \
         numbering: (..n) => \"A-\" + str(n.pos().first()))\n\
         Appendix page.\n#pagebreak()\nAnother.\n",
    );
    assert_eq!(
        numbering(&w),
        [(
            Some("decimal".into()),
            None,
            strings(&["A-1"]),
            strings(&["PAGE"])
        )]
    );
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
fn a_page_number_in_a_footer_grid_cell_is_a_page_field() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, footer: context grid(\
         columns: (1fr, 1fr), align: (left, right), [Report], \
         counter(page).display(\"1 / 1\", both: true)))\n\
         One.\n#pagebreak()\nTwo.\n#pagebreak()\nThree.\n",
    );
    let sections = numbering(&w);
    assert_eq!(sections.len(), 1, "{sections:?}");
    assert_eq!(sections[0].3, strings(&["PAGE", "NUMPAGES"]));
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_header_grid_of_cells_on_one_line_is_a_text_box_a_line_tall() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, header: grid(\
         columns: (1fr, 1fr), align: (left, right), [Report], [Annex]))\n\
         One.\n",
    );
    let boxes: Vec<word::Drawing> = header_drawings(&w, "default").concat();
    let [text_box] = &boxes[..] else {
        panic!("{boxes:?}")
    };
    assert!(text_box.height >= 11 * 12700, "{text_box:?}");
}

#[test]
fn a_count_of_the_body_alone_is_its_section_pages() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, numbering: \"i\")\n\
         Front.\n\
         #set page(numbering: \"1\", footer: context [Page #counter(page).display() of \
         #counter(page).final().first()])\n#counter(page).update(1)\n\
         One.\n#pagebreak()\nTwo.\n",
    );
    let sections = numbering(&w);
    assert_eq!(sections.len(), 2, "{sections:?}");
    assert_eq!(sections[1].2, strings(&["Page 1 of 2"]));
    assert_eq!(sections[1].3, strings(&["PAGE", "SECTIONPAGES"]));
}

#[test]
fn a_lone_page_whose_footer_prints_the_page_counter_has_a_page_field() {
    let w = render(&format!(
        "{SHORT}Page #counter(page).display() · 1 Jul 2026])\nOne.\n"
    ));
    let sections = numbering(&w);
    assert_eq!(sections[0].2, strings(&["Page 1 · 1 Jul 2026"]));
    assert_eq!(sections[0].3, strings(&["PAGE"]), "{sections:?}");
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_page_number_read_through_a_name_or_a_location_is_a_page_field() {
    for (lets, shown) in [
        ("#let pg() = counter(page).display()\n", "pg()"),
        ("#let pages = counter(page)\n", "pages.get().first()"),
        ("", "here().page()"),
        ("", "here().position().page"),
        ("", "numbering(\"1\", ..counter(page).get())"),
    ] {
        let w = render(&format!("{lets}{SHORT}Page #{shown}])\nOne.\n"));
        let sections = numbering(&w);
        assert_eq!(sections[0].3, strings(&["PAGE"]), "{shown}: {sections:?}");
    }
}

#[test]
fn a_lone_page_whose_counter_displays_both_numbers_has_a_page_and_a_count_field() {
    let w = render(&format!(
        "{SHORT}Page #counter(page).display(\"1 of 1\", both: true)])\nOne.\n"
    ));
    assert_eq!(numbering(&w)[0].3, strings(&["PAGE", "NUMPAGES"]));
}

#[test]
fn a_page_number_in_a_format_of_its_own_is_a_field_with_that_format() {
    let pages = "One.\n#pagebreak()\nTwo.\n#pagebreak()\nThree.\n";
    for (shown, fields) in [
        ("#counter(page).display(\"i\")", vec!["PAGE \\* roman"]),
        (
            "#counter(page).display(\"I of I\", both: true)",
            vec!["PAGE \\* ROMAN", "NUMPAGES \\* ROMAN"],
        ),
        (
            "#pdf.artifact(kind: \"page-number\", counter(page).display(\"a\"))",
            vec!["PAGE \\* alphabetic"],
        ),
        (
            "#counter(page).display(\"A\") of #counter(page).final().first()",
            vec!["PAGE \\* ALPHABETIC", "NUMPAGES"],
        ),
    ] {
        let w = render(&format!("{SHORT}Page {shown}])\n{pages}"));
        let sections = numbering(&w);
        assert_eq!(sections.len(), 1, "{shown}: {sections:?}");
        assert_eq!(sections[0].3, strings(&fields), "{shown}: {sections:?}");
        assert!(!w.has("docx::page_number_frozen"), "{shown}: {:?}", w.codes);
    }
    let w = render(&format!(
        "{SHORT}Part i, page #counter(page).display()])\n{pages}"
    ));
    assert_eq!(
        numbering(&w)[0].3,
        strings(&["PAGE"]),
        "text beside the number is no number"
    );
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
fn a_page_field_of_a_dictionary_is_not_a_page_number() {
    let w = render(&format!(
        "#let issue = (page: 1)\n{SHORT}Issue #issue.page])\nOne.\n"
    ));
    assert!(numbering(&w)[0].3.is_empty());
}

#[test]
fn a_lone_page_whose_footer_tags_its_number_has_a_page_field() {
    let w = render(&format!(
        "{SHORT}Page #pdf.artifact(kind: \"page-number\", counter(page).display())])\nOne.\n"
    ));
    let sections = numbering(&w);
    assert_eq!(sections[0].3, strings(&["PAGE"]), "{sections:?}");
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_lone_page_whose_footer_tags_a_number_word_cannot_count_is_reported() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, numbering: \"α\", \
         footer: context [Page #pdf.artifact(kind: \"page-number\", counter(page).display())])\n\
         One.\n",
    );
    assert!(w.has("docx::page_number_frozen"), "{:?}", w.codes);
}

#[test]
fn a_date_holding_a_lone_pages_number_is_not_reported() {
    for place in ["header", "background"] {
        let w = render(&format!(
            "#set page(width: 300pt, height: 200pt, margin: 40pt, \
             {place}: [1 Jul 2026 - 30 Sep 2026])\nOne.\n"
        ));
        assert!(!w.has("docx::page_number_frozen"), "{place}: {:?}", w.codes);
    }
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 40pt, \
         header: context if here().page() == 1 [1 Jul 2026 - 30 Sep 2026])\n\
         One.\n#pagebreak()\nTwo.\n#pagebreak()\nThree.\n",
    );
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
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

#[test]
fn a_contents_entry_set_in_a_grid_keeps_its_text() {
    let w = render(
        "#set page(width: 400pt, height: 300pt, margin: 30pt)\n\
         #set heading(numbering: \"1.\")\n\
         #show outline.entry: it => link(it.element.location(), grid(columns: (40pt, 1fr), \
         it.prefix(), [#it.body()#box(width: 1fr, repeat[.])#it.page()]))\n\
         #outline()\n= Alpha\nText.\n== Beta\nText.\n",
    );
    let texts = w.texts();
    assert_eq!(
        texts.iter().filter(|t| t.contains("Alpha")).count(),
        2,
        "{texts:?}"
    );
    assert_eq!(
        texts.iter().filter(|t| t.contains("Beta")).count(),
        2,
        "{texts:?}"
    );
}

#[test]
fn a_table_of_contents_with_letter_page_numbers_stays_live() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, numbering: \"a\")\n\
         #outline()\n= Intro\nText.\n#pagebreak()\n= Second\n",
    );
    assert!(!w.has("docx::toc_frozen"), "{:?}", w.codes);
}

#[test]
fn a_number_beside_a_page_field_is_not_reported() {
    let w = render(&format!(
        "{SHORT}Form 2 #h(1fr) Page #counter(page).display()])\n\
         One.\n#pagebreak()\nTwo.\n"
    ));
    let sections = numbering(&w);
    assert_eq!(sections.len(), 1, "{sections:?}");
    assert_eq!(sections[0].3, strings(&["PAGE"]));
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
    let w = render(&format!("{SHORT}Revision 1])\nOne.\n#pagebreak()\nTwo.\n"));
    assert!(!w.has("docx::page_number_frozen"), "{:?}", w.codes);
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
fn a_fixed_page_alone_is_one_anchor_paragraph_in_paint_order() {
    let w = render(&format!(
        "{PAGE}#place(top + left, dx: 20pt, dy: 30pt)[Cover title]\n\
         #place(top + left, dx: 25pt, dy: 32pt)[Over it]\n"
    ));
    assert_eq!(anchors(&w), [anchored("", 0, &["Cover title", "Over it"])]);
    let par = &w.body()[0];
    assert_eq!(par.line, Some(20));
    let z: Vec<i64> = par.drawings.iter().map(|d| d.z.expect("z")).collect();
    assert!(z[0] < z[1], "{z:?}");
    for d in &par.drawings {
        assert!(d.anchored);
        assert_eq!(d.y.as_ref().map(|y| y.0.as_str()), Some("page"));
    }
}

#[test]
fn two_fixed_pages_in_a_row_each_keep_their_objects() {
    let w = render(&format!(
        "{PAGE}#place(top + left, dx: 20pt, dy: 30pt)[First page]\n\
         #pagebreak()\n\
         #place(top + left, dx: 20pt, dy: 30pt)[Second page]\n"
    ));
    assert_eq!(
        anchors(&w),
        [
            anchored("", 0, &["First page"]),
            anchored("", 1, &["Second page"]),
        ]
    );
    assert!(w.body()[1].page_break_before);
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
fn a_fixed_cover_ends_its_own_section_before_new_margins() {
    let w = render(&format!(
        "{PAGE}#place(top + left, dx: 20pt, dy: 30pt)[Cover]\n\
         #set page(margin: 60pt)\nBody.\n"
    ));
    assert_eq!(
        anchors(&w),
        [anchored("", 0, &["Cover"]), anchored("Body.", 1, &[])]
    );
    assert!(w.body()[0].ends_section);
    let margins: Vec<i64> = w.sections().iter().map(|s| s.margin_top).collect();
    assert_eq!(margins, [600, 1200]);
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
    let notes = w.part_paragraphs("word/footnotes.xml");
    let texts: Vec<&str> = notes
        .iter()
        .map(|p| p.text.trim())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(texts, ["A note.", "Another note."]);
    assert!(!w.has("docx::shape_dropped"), "{:?}", w.codes);
}

#[test]
fn an_artifact_drawn_on_a_page_with_a_footnote_is_kept() {
    let w = render(&format!(
        "{PAGE}Body text.#footnote[A note.]\n\
         #pdf.artifact(line(length: 100%, stroke: 2pt + red))\n\
         #pdf.artifact(rect(width: 50pt, height: 20pt, fill: blue))\n\
         More text.\n"
    ));
    assert_eq!(w.body_drawings().len(), 2);
}

#[test]
fn a_footnote_number_set_left_of_its_text_hangs() {
    let w = render(&format!(
        "{PAGE}#set footnote.entry(indent: -1.5em)\nText.#footnote[The note.]\n"
    ));
    let notes = w.xml("word/footnotes.xml");
    let ind = &notes[notes.find("<w:ind ").expect("an indent")..];
    let ind = &ind[..ind.find("/>").expect("closed")];
    assert!(ind.contains("w:hanging=\""), "{ind}");
    assert!(!ind.contains("w:firstLine="), "{ind}");
}

#[test]
fn a_negative_side_margin_is_written_as_none() {
    let w = render("#set page(width: 300pt, height: 300pt, margin: (x: -10pt, y: 30pt))\nText.\n");
    assert_eq!(w.sections()[0].margin_left, 0);
    let doc = w.xml("word/document.xml");
    let mar = &doc[doc.find("<w:pgMar ").expect("margins")..];
    assert!(
        mar[..mar.find("/>").unwrap()].contains(r#"w:right="0""#),
        "{mar}"
    );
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
    let notes = word::texts(&w.part_paragraphs("word/footnotes.xml"));
    assert!(
        notes.iter().any(|t| t.trim() == "2 Body note."),
        "{notes:?}"
    );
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
    let notes = word::texts(&mixed.part_paragraphs("word/footnotes.xml"));
    let notes: Vec<&str> = notes
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(notes, ["* Fund.", "One.", "Two."]);
}

/// The lines of the header each page of a two-page render shows.
fn two_page_headers(w: &word::Word) -> [Vec<String>; 2] {
    let sections = w.sections();
    let shown = |s: &word::Section, first: bool| {
        let kind = if first && s.title_page {
            "first"
        } else {
            "default"
        };
        let part = &s.headers.iter().find(|h| h.0 == kind).expect("a header").1;
        printed(&w.part_paragraphs(part))
    };
    match &sections[..] {
        [one] => [shown(one, true), shown(one, false)],
        [a, b] => [shown(a, true), shown(b, true)],
        other => panic!("{} sections", other.len()),
    }
}

#[test]
fn a_header_footnote_prints_each_pages_own_number() {
    let w = render(&format!(
        "{PAGE}#set page(header: [Head#footnote[Header note.]])\nFirst.\n\
         #place(top + right, box(width: 4cm)[Boxed#footnote[Boxed note.]])\n\
         #pagebreak()\nSecond.\n"
    ));
    assert_eq!(two_page_headers(&w), [["Head1"], ["Head3"]]);
}

#[test]
fn a_footnote_marked_in_a_footnote_keeps_its_number_and_follows_the_note() {
    let w = render(&format!("{PAGE}Body#footnote[Outer#footnote[Inner.]].\n"));
    assert_eq!(stray_references(&w), 0);
    assert!(w.has("docx::footnote_frozen"), "{:?}", w.codes);
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<w:footnoteReference").count(), 1);
    let notes = word::texts(&w.part_paragraphs("word/footnotes.xml"));
    let notes: Vec<&str> = notes
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();
    assert_eq!(notes, ["Outer2", "2 Inner."]);
}

#[test]
fn a_footnote_of_more_than_one_paragraph_prints_its_number_once() {
    for (note, texts) in [
        ("First.\n\nSecond.", vec!["First.", "Second."]),
        ("First.\n\n- Item", vec!["First.", "Item"]),
        ("- Item\n\nLast.", vec!["Item", "Last."]),
        ("First.\n\n#table[Cell]", vec!["First.", "Cell"]),
    ] {
        let w = render(&format!("{PAGE}Body#footnote[{note}].\n"));
        assert!(!w.has("docx::ink_dropped"), "{note}: {:?}", w.codes);
        let xml = w.xml("word/footnotes.xml");
        assert_eq!(xml.matches("<w:footnoteRef/>").count(), 1, "{note}: {xml}");
        let found = word::texts(&w.part_paragraphs("word/footnotes.xml"));
        let found: Vec<&str> = found.iter().map(|t| t.trim()).collect();
        let found: Vec<&str> = found.into_iter().filter(|t| !t.is_empty()).collect();
        assert_eq!(found, texts, "{note}");
    }
}

#[test]
fn a_cell_aligned_by_its_content_keeps_the_documents_structure() {
    let w = render(
        "#set page(width: 400pt, height: 300pt, margin: 20pt, columns: 2)\n\
         = Heading\n#align(center)[Centred.]\n\
         #table(columns: 2, [#align(horizon)[Label]], [Line one \\ line two])\n",
    );
    assert_eq!(w.codes, [""; 0]);
    let page = &w.sections()[0];
    assert_eq!((page.margin_left, page.columns), (400, Some(2)));
    assert_eq!(w.par("Centred.").jc.as_deref(), Some("center"));
}

/// The `w:gridCol` widths of the document's first table, in twips.
fn grid_columns(w: &word::Word) -> Vec<i64> {
    let xml = w.xml("word/document.xml");
    let grid = xml
        .split("<w:tblGrid>")
        .nth(1)
        .and_then(|g| g.split("</w:tblGrid>").next())
        .expect("a table grid");
    grid.split("w:w=\"")
        .skip(1)
        .filter_map(|v| v.split('"').next()?.parse().ok())
        .collect()
}

#[test]
fn an_em_column_with_no_block_around_it_resolves_at_the_text_size() {
    let w = render(&format!(
        "{PAGE}#set text(size: 10pt)\n\
         #table(columns: (1fr, 1em + 90pt), [a], [b])\n"
    ));
    let columns = grid_columns(&w);
    assert_eq!(columns.last(), Some(&2000), "{columns:?}");
}

#[test]
fn a_failed_update_leaves_the_word_export_of_the_served_document() {
    use quillmark_core::types::{OutputFormat, RenderOptions};
    let quill = common::quill_with_plate(
        &common::yaml(
            "schema:\n  main:\n    fields:\n      title: { type: enum, values: [ok, boom] }\n",
        ),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #set page(width: 300pt, height: 300pt, margin: 30pt)\n\
         #if qm.data.title == \"boom\" { panic(\"boom\") }\n\
         #block[Title #qm.data.title]\n#block[Second block.]\n",
    );
    let mut session = quillmark_core::session::LiveSession::open_data(
        &quillmark_typst::TypstBackend::default(),
        &quill,
        &serde_json::json!({ "title": "ok" }),
        common::test_date(),
        quillmark_core::attachment::Attachments::new(),
    )
    .expect("open");
    let docx = RenderOptions::default().with_output_format(OutputFormat::DOCX);
    let before = session.render(&docx).expect("render");
    assert!(
        session
            .update_data(&serde_json::json!({ "title": "boom" }))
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

#[test]
fn a_picture_of_ink_past_the_page_is_clipped_to_the_page() {
    let w = render(&format!(
        "{PAGE}Text.\n#rotate(5deg, reflow: false, rect(width: 30in, height: 30in))\n"
    ));
    let pngs: Vec<(u32, u32)> = w
        .parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/media/") && name.ends_with(".png"))
        .map(|(_, b)| {
            let be = |at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
            (be(16), be(20))
        })
        .collect();
    assert_eq!(pngs.len(), 1);
    let (width, height) = pngs[0];
    assert!(width <= 1250 && height <= 1250, "{width} x {height} px");
    let drawings = w.body_drawings();
    let picture = drawings
        .iter()
        .find(|(_, d)| d.picture)
        .expect("a picture")
        .1
        .clone();
    assert!(picture.width <= 300 * 12700 && picture.height <= 300 * 12700);
    assert!(w.has("docx::rasterized"));
    assert!(!w.has("docx::picture_failed"), "{:?}", w.codes);
}

#[test]
fn the_space_above_a_table_sets_its_first_line_on_typsts_baseline() {
    let plate = format!("{PAGE}Above.\n#table(columns: 1, inset: 8pt, [Cell])\n");
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(&w, &quill, &[("Above.", "Cell")]);
}

#[test]
fn mirrored_content_is_a_picture() {
    let w = render(&format!(
        "{PAGE}Normal line.\n\n#scale(x: -100%)[Mirrored words here]\n\n\
         #scale(y: -100%)[Upside down words]\n"
    ));
    assert_eq!(
        w.texts()
            .iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>(),
        ["Normal line."]
    );
    let pictures = w
        .body_drawings()
        .into_iter()
        .filter(|(_, d)| d.picture)
        .count();
    assert_eq!(pictures, 2);
    assert!(w.has("docx::rasterized"));
}

#[test]
fn a_notice_raised_twice_alike_is_reported_once() {
    let w = render(&format!(
        "{PAGE}#set list(marker: box(width: 4pt, height: 4pt, fill: black))\n\
         - one\n- two\n\nBetween.\n\n- three\n"
    ));
    let replaced = w
        .codes
        .iter()
        .filter(|c| *c == "docx::list_marker_replaced")
        .count();
    assert_eq!(replaced, 1, "{:?}", w.codes);
}

const BIB: &str = "@book{knuth, author={Donald Knuth}, title={Literate Programming}, publisher={CSLI}, year={1992}}\n@book{lamport, author={Leslie Lamport}, title={LaTeX}, publisher={Addison-Wesley}, year={1986}}\n";

fn bibliography(style: &str) -> String {
    format!("#bibliography(bytes({:?}), style: {style:?})\n", BIB)
}

#[test]
fn a_numbered_bibliography_entry_opens_with_its_label() {
    let w = render(&format!(
        "{PAGE}See @knuth and @lamport.\n{}",
        bibliography("ieee")
    ));
    let texts = w.texts();
    assert!(
        texts.iter().any(|t| t.starts_with("[1]\tD. Knuth")),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.starts_with("[2]\tL. Lamport")),
        "{texts:?}"
    );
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
fn a_paragraph_in_a_pages_second_column_is_indented_from_that_column() {
    let pars: String = (1..=8)
        .map(|i| format!("Paragraph {i} runs long enough to wrap in a narrow column.\n\n"))
        .collect();
    let w = render(&format!(
        "#set page(width: 300pt, height: 200pt, margin: 30pt, columns: 2)\n{pars}- An item\n"
    ));
    let body = w.body();
    for p in &body {
        assert!(p.ind_left.unwrap_or(0) < 600, "{:?} {}", p.ind_left, p.text);
    }
}

#[test]
fn a_boxs_paragraphs_are_lines_of_the_paragraph_around_it() {
    for plate in [
        "#stack(spacing: 4pt, box[Title\n\nSubtitle], [Author])\n",
        "Before #box[Title\n\nSubtitle] after.\n",
    ] {
        let w = render(&format!("{PAGE}{plate}"));
        assert!(!w.has("docx::ink_dropped"), "{plate}: {:?}", w.codes);
        let text = w.texts().concat();
        assert!(
            text.contains("Title") && text.contains("Subtitle"),
            "{plate}: {text}"
        );
    }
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
fn a_link_that_runs_script_keeps_its_text_and_is_reported() {
    let w = render(&format!(
        "{PAGE}Press #link(\" JavaScript:alert(1)\")[here] or #link(\"https://example.com\")[there].\n"
    ));
    assert!(w.has("docx::link_script"), "{:?}", w.codes);
    assert_eq!(w.texts(), ["Press here or there."]);
    let body = w.xml("word/document.xml");
    assert_eq!(body.matches("<w:hyperlink").count(), 1, "{body}");
    let rels = w.xml("word/_rels/document.xml.rels");
    assert!(!rels.to_ascii_lowercase().contains("javascript"), "{rels}");
}

#[test]
fn a_link_to_a_local_or_inline_target_keeps_its_text_and_is_reported() {
    let w = render(&format!(
        "{PAGE}See #link(\"FILE:///etc/passwd\")[one], #link(\"\\tvbscript:msgbox\")[two], \
         #link(\"data:text/html,x\")[three] and #link(\"https://example.com/file:x\")[four].\n"
    ));
    assert!(w.has("docx::link_script"), "{:?}", w.codes);
    assert_eq!(w.texts(), ["See one, two, three and four."]);
    let body = w.xml("word/document.xml");
    assert_eq!(body.matches("<w:hyperlink").count(), 1, "{body}");
    let rels = w.xml("word/_rels/document.xml.rels").to_ascii_lowercase();
    for scheme in ["file:", "vbscript:", "data:"] {
        assert!(!rels.contains(&format!("\"{scheme}")), "{rels}");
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
fn a_raw_block_is_a_paragraph_per_line_with_proofing_off() {
    let w = render(&format!(
        "{PAGE}Before.\n\n```\nfirst line\nsecond line\n```\n"
    ));
    for text in ["first line", "second line"] {
        let p = w.par(text);
        assert!(p.runs.iter().all(|r| r.no_proof), "{:?}", p.runs);
    }
    assert!(w.par("Before.").runs.iter().all(|r| !r.no_proof));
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
    assert_eq!(code.len(), 2);
    for p in code {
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
fn a_highlighted_code_line_keeps_every_space_between_its_tokens() {
    let w = word::render_hosted(&format!(
        "{PAGE}#show raw: set text(font: \"Liberation Mono\")\n\
         ```rust\nfn main() {{}}\nlet x = 1;\n```\n\n\
         ```python\ndef f(a, b):\n    return a + b\n```\n\n\
         Set #raw(lang: \"rust\", \"let z = a + b;\") inline.\n"
    ));
    let body = w.body();
    assert_eq!(
        word::texts(&body),
        [
            "fn main() {}",
            "let x = 1;",
            "def f(a, b):",
            "    return a + b",
            "Set let z = a + b; inline.",
        ]
    );
    for p in &body[..4] {
        assert!(p.runs.iter().any(|r| r.color.is_some()), "{:?}", p.runs);
    }
}

#[test]
fn inline_raw_text_stays_in_its_paragraph() {
    let w = render(&format!("{PAGE}Run `code` inline.\n"));
    assert_eq!(w.texts(), ["Run code inline."]);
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
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(&w, &quill, &[("One", "Two"), ("Two", "After.")]);
}

#[test]
fn the_memo_heading_stack_keeps_each_blank_line() {
    let w = word::render_hosted(word::HEADING_STACK);
    let xml = w.xml("word/document.xml");
    assert!(!xml.contains("</w:tbl><w:tbl>"), "the tables touch");
    gaps(
        &w,
        &word::hosted(word::HEADING_STACK),
        &[
            ("Dated line", "MEMORANDUM FOR"),
            ("MEMORANDUM FOR", "123 OG/CC"),
            ("123 MXG/CC", "FROM:"),
            ("FROM:", "SUBJECT:"),
            ("SUBJECT:", "Body text."),
        ],
    );
}

#[test]
fn two_grids_in_a_block_keep_the_gap_above_the_block_and_between_them() {
    let w = word::render_hosted(word::INDORSEMENT);
    gaps(
        &w,
        &word::hosted(word::INDORSEMENT),
        &[
            ("Last line.", "1st Ind, 123 OG/CC"),
            ("1st Ind, 123 OG/CC", "MEMORANDUM FOR"),
            ("MEMORANDUM FOR", "Body text."),
        ],
    );
}

/// The `w:gridCol` widths of the table holding `text`, and its tab stops
/// and hanging indent when `text` is a tabbed paragraph instead.
fn grid_of(xml: &str, text: &str) -> Vec<i64> {
    let at = xml
        .find(&format!(">{text}<"))
        .unwrap_or_else(|| panic!("no {text:?}"));
    let table = xml[..at].rfind("<w:tblGrid>").expect("a table");
    xml[table..at]
        .split("<w:gridCol w:w=\"")
        .skip(1)
        .map(|g| g.split('"').next().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn a_content_sized_column_is_as_wide_as_its_unkerned_text() {
    let w = word::render_hosted(word::HEADING_STACK);
    let xml = w.xml("word/document.xml");
    // Times' own advances at 12 pt, each rounded up to a whole twip: "FROM:"
    // 750, "SUBJECT:" 1085. Typst kerns them to 36.80 and 52.93 pt.
    for (label, unkerned) in [("FROM:", 750), ("SUBJECT:", 1085)] {
        let grid = grid_of(&xml, label);
        assert!(grid[0] >= unkerned, "{label} column {grid:?}");
        assert_eq!(
            grid.iter().sum::<i64>(),
            9360,
            "{label} table width {grid:?}"
        );
    }
}

#[test]
fn a_content_sized_column_with_room_past_its_text_keeps_its_width() {
    let w = word::render_hosted(&format!(
        "{PAGE}#set text(font: \"TeX Gyre Termes\", size: 12pt)\n\
         #grid(columns: 2, column-gutter: 1fr, [123 OG/CC], [])\n"
    ));
    let grid = grid_of(&w.xml("word/document.xml"), "123 OG/CC");
    assert_eq!(
        grid[0], 4800,
        "the column and the gutter it holds: {grid:?}"
    );
}

#[test]
fn a_tabbed_label_has_room_for_its_unkerned_text() {
    let plate = "#set page(width: 612pt, height: 792pt, margin: 72pt)\n\
         #set text(font: \"TeX Gyre Termes\", size: 12pt)\n\
         #qm.hints.tabbed[#grid(columns: (auto, auto, 1fr), \
         [SUBJECT:], [], [Annual Review of Every Office of Record in the Wing, with a \
         subject long enough to wrap under itself])]\n";
    let w = word::render_hosted(plate);
    let xml = w.xml("word/document.xml");
    let stops: Vec<i64> = xml
        .split("<w:tab w:val=\"left\" w:pos=\"")
        .skip(1)
        .map(|g| g.split('"').next().unwrap().parse().unwrap())
        .collect();
    assert_eq!(stops.len(), 1, "the blank column takes no stop: {xml}");
    assert!(stops[0] >= 1085, "{stops:?}");
    assert_eq!(xml.matches("<w:tab/>").count(), 1, "one tab to the subject");
    let hanging = xml
        .split("w:hanging=\"")
        .nth(1)
        .and_then(|v| v.split('"').next())
        .and_then(|v| v.parse::<i64>().ok());
    assert_eq!(hanging, Some(stops[0]));
}

fn starting(w: &word::Word, prefix: &str) -> word::Par {
    let all = w.body();
    all.iter()
        .find(|p| p.text.starts_with(prefix))
        .cloned()
        .unwrap_or_else(|| panic!("no paragraph {prefix:?} in {:?}", word::texts(&all)))
}

#[test]
fn a_superscript_joins_its_line_and_is_set_at_the_lines_size() {
    let w = render(&format!(
        "{PAGE}The 1#super[st] Indorsement sits in a paragraph long enough to wrap onto a second line.\n\n\
         A plain paragraph that is also long enough to wrap onto a second line.\n"
    ));
    let raised = starting(&w, "The 1st Indorsement");
    let plain = starting(&w, "A plain paragraph");
    assert_eq!(raised.line, plain.line, "one pitch for both");
    let st = raised.runs.iter().find(|r| r.text == "st").expect("a run");
    assert_eq!(st.vert.as_deref(), Some("superscript"));
    assert_eq!(st.size, raised.runs[0].size, "Word shrinks it itself");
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
fn an_empty_script_or_text_in_math_writes_nothing() {
    let w = render(&format!(
        "{PAGE}Water is $attach(\"\" upright(H), tl: #[], bl: #[], t: #[], tr: #[], br: 2)$ here.\n"
    ));
    let [(text, kinds, _)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(text, "H2");
    let structures: Vec<_> = kinds
        .iter()
        .filter(|k| {
            !matches!(
                k.as_str(),
                "oMath" | "r" | "rPr" | "t" | "sty" | "nor" | "e"
            )
        })
        .collect();
    assert_eq!(structures, ["sSub", "sub"], "{kinds:?}");
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
}

#[test]
fn a_styled_letter_is_its_plain_letter_in_omml_style() {
    let w = render(&format!("{PAGE}Inline $cal(L) + bb(R) + bold(v)$ here.\n"));
    let [(text, _, _)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(text, "L+R+v");
    let xml = w.xml("word/document.xml");
    for scr in ["script", "double-struck"] {
        assert!(xml.contains(&format!("<m:scr m:val=\"{scr}\"/>")), "{scr}");
    }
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
fn an_equation_typst_sets_across_lines_is_one_office_math() {
    let w = render(&format!(
        "{PAGE}Before $a^2 + b^2 + c^2 + d^2 + e^2 + f^2 + g^2 + h^2 + i^2 + j^2 + k^2 + l^2$ after.\n\n\
         A line that breaks \\ $x^2 + y^2$ starts the next.\n\n\
         The next paragraph, long enough that it wraps onto a second line too.\n"
    ));
    assert!(!w.has("docx::equation_text"), "{:?}", w.codes);
    let texts: Vec<String> = office_math(&w).into_iter().map(|(t, ..)| t).collect();
    assert_eq!(texts, ["a2+b2+c2+d2+e2+f2+g2+h2+i2+j2+k2+l2", "x2+y2"]);
    assert_eq!(
        starting(&w, "Before").text,
        "Before  after.",
        "one paragraph"
    );
    assert_eq!(
        starting(&w, "A line").text,
        "A line that breaks\n starts the next."
    );
    let (line, next) = (
        starting(&w, "Before").line.unwrap(),
        starting(&w, "The next paragraph").line.unwrap(),
    );
    assert!((line - next).abs() <= 2, "{line} against {next}");
}

#[test]
fn a_display_equation_that_ends_a_page_is_office_math_a_reference_links_to() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt, header: [Running head])\n\
         #set math.equation(numbering: \"(1)\")\n#v(198pt)\nText.\n\
         $ x^2 + y^2 = z^2 $ <eq>\nAfter, see @eq.\n",
    );
    assert!(!w.has("docx::equation_text"), "{:?}", w.codes);
    let [(text, _, jc)] = &office_math(&w)[..] else {
        panic!("{:?}", office_math(&w))
    };
    assert_eq!(
        (text.as_str(), jc.as_deref()),
        ("x2+y2=z2#(1)", Some("center"))
    );
    assert_eq!(
        cross_references(&w),
        [("Equation\u{a0}1".into(), "x2+y2=z2#(1)".into())]
    );
    let (_, part) = &w.sections()[0].headers[0];
    let header = w.xml(part);
    assert!(
        header.contains("Running head") && !header.contains("m:oMath"),
        "{header}"
    );
}

#[test]
fn a_one_line_paragraph_takes_the_indent_kind_of_its_wrapped_sibling() {
    let w = render(&format!(
        "{PAGE}#h(2em)One line gap.\n\n\
         #h(2em)A gap that opens a paragraph long enough to wrap onto a second line.\n\n\
         #pad(left: 2em)[One line padded.]\n\n\
         #pad(left: 2em)[A padded paragraph that is long enough to wrap onto a second line.]\n\n\
         #set par(first-line-indent: 1.5em)\nPlain first.\n\nIndented one line.\n\n\
         Indented and long enough that it wraps onto a second line as well.\n"
    ));
    let indents = |prefix: &str| {
        let p = starting(&w, prefix);
        (p.ind_left, p.ind_first)
    };
    assert_eq!(indents("One line gap"), (None, Some(440)));
    assert_eq!(indents("A gap that opens"), (None, Some(440)));
    assert_eq!(indents("One line padded"), (Some(440), None));
    assert_eq!(indents("A padded paragraph"), (Some(440), None));
    assert_eq!(indents("Indented one line"), (None, Some(330)));
    assert_eq!(indents("Indented and long"), (None, Some(330)));
}

#[test]
fn a_heading_shown_through_a_centred_block_is_centred_not_indented() {
    let w = render(&format!(
        "{PAGE}#show heading: it => {{\n  set align(center)\n  \
         block(width: 100%, text(weight: \"bold\", it.body))\n}}\n\
         = Summary\n\nA body paragraph.\n"
    ));
    let heading = w.par("Summary");
    assert_eq!(heading.style.as_deref(), Some("Heading1"));
    assert_eq!(heading.jc.as_deref(), Some("center"));
    assert_eq!(heading.ind_left, None);
    assert_eq!(w.par("A body paragraph.").jc, None);
}

/// The first of `texts` Typst sets on its second page.
fn first_on_second_page(quill: &quillmark_core::quill::Quill, texts: &[String]) -> String {
    texts
        .iter()
        .find(|t| word::typst_line(quill, t).0 == 1)
        .expect("a second page")
        .clone()
}

#[test]
fn a_numbered_paragraph_at_a_page_top_keeps_its_siblings_space_before() {
    let body: String = (1..=16)
        .map(|i| format!("#hints.label(1)[{i}.#h(4pt)]Paragraph {i}.\n\n#v(8pt)\n\n"))
        .collect();
    let quill = word::plain(&format!(
        "#let hints = qm.hints\n{PAGE}#set par(spacing: 6pt)\n\
         #hints.list(((format: \"decimal\", suffix: \". \"),))[\n{body}]\n"
    ));
    let texts: Vec<String> = (1..=16).map(|i| format!("Paragraph {i}.")).collect();
    let top = first_on_second_page(&quill, &texts);
    let w = word::render_quill(&quill);
    let mid = w.par("Paragraph 3.").space_before;
    assert!(mid.is_some_and(|b| b > 120), "{mid:?}");
    assert_eq!(w.par(&top).space_before, mid, "{top}");
}

#[test]
fn a_list_item_at_a_page_top_keeps_its_siblings_space_before() {
    let items: String = (1..=30).map(|i| format!("- Item {i}\n")).collect();
    let quill = word::plain(&format!("{PAGE}Before the list.\n\n{items}"));
    let texts: Vec<String> = (1..=30).map(|i| format!("Item {i}")).collect();
    let top = first_on_second_page(&quill, &texts);
    let w = word::render_quill(&quill);
    let mid = w.par("Item 3").space_before;
    assert_eq!(w.par(&top).space_before, mid, "{top}");
}

#[test]
fn widow_and_orphan_control_is_on_for_every_paragraph() {
    let w = render(&format!("{PAGE}A paragraph.\n"));
    let xml = w.xml("word/styles.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let control = doc
        .descendants()
        .find(|n| n.tag_name().name() == "pPrDefault")
        .and_then(|d| {
            d.descendants()
                .find(|n| n.tag_name().name() == "widowControl")
        })
        .expect("a default widowControl");
    let main = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    assert!(
        control
            .attribute((main, "val"))
            .is_none_or(|v| v != "0" && v != "false"),
        "{xml}"
    );
    assert!(!w.xml("word/document.xml").contains("w:widowControl"));
}

#[test]
fn a_place_after_a_table_that_fills_its_page_adds_no_page_break() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 36pt)\n\
         #table(columns: 1fr, rows: 110pt, [A tall cell.])\n\
         #place(top + right)[Placed.]\n\
         Next paragraph after the place, long enough to need a few lines so that it cannot \
         fit at the foot of the first page.\n\nSecond paragraph.\n",
    );
    assert!(
        w.body_drawings()
            .iter()
            .any(|(_, d)| d.anchored && d.text == "Placed.")
    );
    let next = starting(&w, "Next paragraph after the place");
    assert!(!next.page_break_before);
    assert!(w.body().iter().all(|p| !p.page_break_before));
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

#[test]
fn a_place_set_where_the_flow_reaches_it_moves_with_its_paragraph() {
    let w = render(&format!(
        "{PAGE}#set heading(numbering: \"1.1\")\n\
         #show heading: it => block(place(dx: -24pt, counter(heading).display()) + it.body)\n\
         = Alpha\n#lorem(30)\n== Beta\nAfter.\n\
         #place(top + right)[Corner]\n"
    ));
    let number = |title: &str| {
        let p = w.par(title);
        p.drawings
            .iter()
            .find(|d| d.text == "1.1" || d.text == "1")
            .cloned()
            .unwrap_or_else(|| panic!("no number beside {title}: {:?}", p.drawings))
    };
    for title in ["Alpha", "Beta"] {
        let y = number(title).y.expect("an offset");
        assert_eq!(y.0, "paragraph", "{title}: {y:?}");
    }
    let corner = w
        .body_drawings()
        .into_iter()
        .find(|(_, d)| d.text == "Corner")
        .expect("the corner");
    assert_eq!(corner.1.y.expect("an offset").0, "page");
}

#[test]
fn a_page_typst_fills_to_its_bottom_margin_fits_word_s_last_line_on_it() {
    let w = render(&format!("{PAGE}Top.\n#align(bottom)[Last.]\n"));
    let last = w.word_baseline("Last.");
    let pitch = w.par("Last.").line.expect("an exact line") as f64 / 20.0;
    let body = 300.0 - 2.0 * 30.0;
    assert!(
        last + 0.2 * pitch <= body,
        "Word's line box ends at {} past a body {body} pt tall",
        last + 0.2 * pitch
    );
}

#[test]
fn a_break_with_nothing_after_it_keeps_the_page_typst_prints() {
    let w = render(&format!("{PAGE}One.\n#pagebreak()\n"));
    let body = w.body();
    let last = body.last().expect("a paragraph");
    assert_eq!(last.text, "");
    assert!(last.page_break_before);
}

/// The paragraph before the first one whose text is `text`.
fn before(w: &word::Word, text: &str) -> word::Par {
    let body = w.body();
    for p in &body {
        eprintln!("IND {:?} {:?} {}", p.ind_left, p.page, p.text);
    }
    eprintln!(
        "{}",
        w.xml("word/document.xml")
            .split("<w:sectPr")
            .last()
            .unwrap()
    );
    let at = body
        .iter()
        .position(|p| p.text == text)
        .unwrap_or_else(|| panic!("{text:?} in {:?}", w.texts()));
    body[at.checked_sub(1).expect("a paragraph before it")].clone()
}

#[test]
fn a_keep_or_a_tables_gap_in_a_list_or_contents_goes_to_the_block_right_before_it() {
    let w = render(&format!(
        "{PAGE}Before.\n\n- one\n- two#qm.hints.keep()\n- three\n\n  \
         #table(columns: 1, [T1])\n  #table(columns: 1, [T2])\n- four\n"
    ));
    assert!(w.par("two").keep_next);
    assert!(!w.par("Before.").keep_next);
    assert_eq!(w.par("Before.").space_after, None);
    assert!(w.par("three").space_after.is_some(), "the gap above T1");
    let spacer = before(&w, "T2");
    assert!(spacer.text.is_empty() && !spacer.in_table, "{spacer:?}");
    assert!(!w.xml("word/document.xml").contains("</w:tbl><w:tbl>"));

    let w = render(&format!(
        "{PAGE}#show outline: it => {{ it; table(columns: 1, [T]) }}\n\
         Before.\n#outline()\n= A\n"
    ));
    assert_eq!(w.par("Before.").space_after, None);
    let spacer = before(&w, "T");
    assert!(
        spacer.text.is_empty() && spacer.line.is_some(),
        "{spacer:?}"
    );
}

#[test]
fn a_keep_opening_a_footnote_cell_or_text_box_keeps_nothing_outside_it() {
    let keep = "#qm.hints.keep()";
    let w = render(&format!(
        "{PAGE}First.\n\nSecond.#footnote[{keep}The note.]\n\n\
         #table(columns: 1, [A], [{keep}Cell text.])\n\n\
         Third #place(top + right)[{keep}P]\n\nNext.\n"
    ));
    let kept: Vec<String> = w
        .body()
        .into_iter()
        .filter(|p| p.keep_next)
        .map(|p| p.text)
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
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
        .filter(|n| {
            n.has_tag_name("tab")
                && n.attribute((
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                    "val",
                )) == Some(kind)
        })
        .filter_map(|n| n.attributes().find(|a| a.name() == "pos"))
        .map(|a| a.value().parse().expect("twips"))
        .collect()
}

#[test]
fn spacing_typst_sets_between_runs_is_a_space_or_a_tab_to_where_the_next_run_starts() {
    let w = render(&format!(
        "{PAGE}Left #h(1fr) Right\n\n\
         Signed#h(2in)Dated\n\n\
         #stack(dir: ltr, spacing: 1fr, [JOHN DOE], [12 Nov 2026])\n\n\
         Name: #h(1in) Value\n\n\
         Thin#h(0.1em)space and a#h(0.3em)gap\n"
    ));
    assert_eq!(
        w.texts(),
        [
            "Left\tRight",
            "Signed\tDated",
            "JOHN DOE\t12 Nov 2026",
            "Name: \tValue",
            "Thinspace and a gap",
        ]
    );
    let quill = word::plain(&format!("{PAGE}Signed#h(2in)Dated\n"));
    let doc = quillmark_typst::testing::layout(&quill, &serde_json::json!({}), common::test_date())
        .expect("layout");
    let dated = doc
        .pages
        .iter()
        .flat_map(|p| &p.items)
        .find_map(|i| match &i.kind {
            quillmark_docx::layout::ItemKind::Text(t) if t.text == "Dated" => Some(t.origin[0]),
            _ => None,
        })
        .expect("Dated");
    assert_eq!(
        stops(&w, "Dated", "left"),
        [((dated - 30.0) * 20.0).round() as i64]
    );
    assert_eq!(stops(&w, "Value", "left").len(), 1);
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

#[test]
fn a_stacks_lines_break_where_a_wrap_could_not_and_wraps_still_join() {
    let w = render(&format!(
        "{PAGE}#stack(spacing: 1em, [Alpha], [Beta], [Gamma])\n\n\
         Body. #v(3em) #align(right)[#stack(spacing: 0.65em, [JANE Q. DOE, Colonel, USAF], [Commander])]\n"
    ));
    assert_eq!(
        w.texts(),
        [
            "Alpha\nBeta\nGamma",
            "Body.",
            "JANE Q. DOE, Colonel, USAF\nCommander"
        ]
    );
    assert_eq!(
        w.par("JANE Q. DOE, Colonel, USAF\nCommander").jc.as_deref(),
        Some("right")
    );

    let words = "plain *bold* _italic_ ".repeat(6);
    let w = render(&format!(
        "#set page(width: 200pt, height: 400pt, margin: 20pt)\n\
         #set text(font: \"Roboto\")\n\
         {words}\n\n\
         #set text(lang: \"en\", hyphenate: true)\n\
         Extraordinarily incomprehensibilities characterization.\n\n\
         A well-known, state-of-the-art, run-of-the-mill self-contained thing.\n\n\
         #par(justify: true)[{words}]\n"
    ));
    let words = words.replace(['*', '_'], "");
    assert_eq!(
        w.texts(),
        [
            words.trim_end(),
            "Extraordinarily incomprehensibilities characterization.",
            "A well-known, state-of-the-art, run-of-the-mill self-contained thing.",
            words.trim_end(),
        ]
    );
}

#[test]
fn a_table_row_is_as_tall_as_typst_sets_it_and_an_empty_cell_adds_no_height() {
    let plate = format!(
        "{PAGE}Before.\n#table(columns: 2, rows: (40pt, 26pt), inset: 6pt, [Tall], [], [Short], [Other])\nAfter.\n"
    );
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(
        &w,
        &quill,
        &[("Before.", "Tall"), ("Tall", "Short"), ("Short", "After.")],
    );
    let empty = w
        .body()
        .into_iter()
        .find(|p| p.in_table && p.text.is_empty())
        .expect("the empty cell");
    assert_eq!(empty.line, Some(20));
}

#[test]
fn a_row_whose_cell_ends_in_a_table_ends_where_that_table_does() {
    let plate = format!(
        "{PAGE}Before.\n#table(columns: 2, inset: 4pt, [Outer], \
         table(rows: (20pt, 60pt), stroke: none, inset: (bottom: 30pt), [Inner], [Deep]))\nAfter.\n"
    );
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(&w, &quill, &[("Before.", "Outer"), ("Outer", "After.")]);
}

#[test]
fn a_rows_cell_margins_and_top_border_are_inside_its_height() {
    let plate = format!(
        "{PAGE}Before.\n#table(columns: 3, [Name], [Value], [Unit], [Speed], [299], [m/s], \
         [Mass], [9.1], [kg])\n\n\
         #table(columns: 2, stroke: (top: 2pt, rest: none), inset: (y: 8pt), [Ruled], [rows], \
         [twice], [over])\nAfter.\n"
    );
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(
        &w,
        &quill,
        &[
            ("Before.", "Name"),
            ("Name", "Speed"),
            ("Speed", "Mass"),
            ("Mass", "Ruled"),
            ("Ruled", "twice"),
            ("twice", "After."),
        ],
    );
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
fn a_stroke_of_no_width_draws_no_border() {
    let w = render(&format!(
        "{PAGE}#table(columns: 2, stroke: 0pt, [a], [b])\n\n\
         #grid(columns: 2, stroke: (top: none, bottom: 0pt, left: 0pt, right: none), [c], [d])\n\n\
         #table(columns: 2, stroke: (bottom: 0.5pt, rest: 0pt), [e], [f])\n"
    ));
    let xml = w.xml("word/document.xml");
    for text in ["a", "b", "c", "d"] {
        assert_eq!(cell_lines(&xml, text), Vec::<String>::new(), "{text}");
    }
    assert_eq!(cell_lines(&xml, "e"), ["bottom"]);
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
fn a_row_starts_at_its_highest_line_box_not_its_highest_baseline() {
    let plate = format!(
        "{PAGE}Before.\n#table(columns: (auto, 3cm), stroke: none, [*1.*], \
         [#set par(leading: 1.2em)\nA description that wraps])\nAfter.\n"
    );
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(&w, &quill, &[("Before.", "1.")]);
    let word = w.word_baseline("A description that wraps") - w.word_baseline("1.");
    let typst = word::typst_baseline(&quill, "A description") - word::typst_baseline(&quill, "1.");
    assert!(
        (word - typst).abs() < 0.25,
        "Word {word:.2} pt, Typst {typst:.2} pt"
    );
}

#[test]
fn an_image_inside_a_box_in_a_line_of_text_is_placed() {
    let w = render(&format!(
        "{PAGE}#let dot = image(bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130)), width: 20pt)\n\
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
fn a_clipped_justified_paragraph_stays_text_between_its_edges() {
    let w = render(&format!(
        "{PAGE}#pad(x: 40pt, block(height: 120pt, clip: true, {{\n\
         set par(justify: true)\n\
         [One two three four five six, seven eight nine ten eleven twelve. Thirteen fourteen \
         fifteen sixteen seventeen eighteen nineteen twenty and then some more words to wrap again \
         and again until four lines are full of them.]\n}}))\n"
    ));
    let par = w
        .body()
        .into_iter()
        .find(|p| p.text.starts_with("One two"))
        .expect("the paragraph");
    assert!(par.drawings.is_empty(), "{:?}", par.drawings);
    assert_eq!(par.jc.as_deref(), Some("both"));
    assert_eq!(par.ind_left, Some(800));
    let xml = w.xml("word/document.xml");
    let right: i64 = xml
        .split("w:right=\"")
        .nth(1)
        .and_then(|v| v.split('"').next())
        .and_then(|v| v.parse().ok())
        .expect("a right indent");
    assert!((right - 800).abs() <= 1, "{right}");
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
    for p in &body {
        eprintln!("IND {:?} {:?} {}", p.ind_left, p.page, p.text);
    }
    eprintln!(
        "{}",
        w.xml("word/document.xml")
            .split("<w:sectPr")
            .last()
            .unwrap()
    );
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
fn a_see_through_block_fill_is_shaded_as_the_colour_over_the_page() {
    let w = render(&format!(
        "{PAGE}#block(fill: blue.transparentize(50%), inset: 8pt)[Note]\n"
    ));
    assert_eq!(fills(&w, "Note", "pPr"), ["80BAEC"]);
    assert!(w.body().iter().all(|p| p.drawings.is_empty()));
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
        for p in &body {
            eprintln!("IND {:?} {:?} {}", p.ind_left, p.page, p.text);
        }
        eprintln!(
            "{}",
            w.xml("word/document.xml")
                .split("<w:sectPr")
                .last()
                .unwrap()
        );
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

/// The colour of each side of the paragraph border of the paragraph whose
/// text is `text`, in Word's order, top, left, bottom, right.
fn border_colours(w: &word::Word, text: &str) -> Vec<Option<String>> {
    let document = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&document).expect("well-formed");
    let p = par(&document, text);
    let side = |name: &str| {
        p.descendants()
            .filter(|n| n.has_tag_name("pBdr"))
            .flat_map(|b| b.children())
            .find(|c| c.has_tag_name(name))
            .and_then(|c| attr(c, "color"))
    };
    ["top", "left", "bottom", "right"].map(side).to_vec()
}

#[test]
fn a_rounded_rect_or_block_stroked_on_some_sides_borders_its_text_on_those_sides() {
    let w = render(&format!(
        "{PAGE}#rect(fill: luma(240), stroke: (left: 2pt + blue), inset: 10pt, radius: 3pt)[Card]\n\
         #block(stroke: (left: 3pt + red), inset: (left: 8pt))[Quote]\n\
         #block(stroke: (top: 1pt, bottom: 1pt), inset: 6pt)[Ruled]\n"
    ));
    assert!(
        w.body().iter().all(|p| p.drawings.is_empty()),
        "{:#?}",
        w.body()
    );
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
    let fill = Some("F0F0F0".to_string());
    let line = |c: &str| Some(c.to_string());
    assert_eq!(fills(&w, "Card", "pPr"), ["F0F0F0"]);
    assert_eq!(
        border_colours(&w, "Card"),
        [fill.clone(), line("0074D9"), fill.clone(), fill]
    );
    assert!(fills(&w, "Quote", "pPr").is_empty());
    assert_eq!(
        border_colours(&w, "Quote"),
        [None, line("FF4136"), None, None]
    );
    assert_eq!(
        border_colours(&w, "Ruled"),
        [line("000000"), None, line("000000"), None]
    );
}

#[test]
fn a_painted_block_that_holds_more_than_text_keeps_its_shape() {
    let w = render(&format!(
        "{PAGE}#block(fill: luma(230), inset: 8pt)[Text\n\n#table(columns: 2, [a], [b])]\n"
    ));
    assert!(fills(&w, "Text", "pPr").is_empty());
    assert_eq!(w.body().iter().flat_map(|p| &p.drawings).count(), 1);
}

#[test]
fn an_equation_a_show_rule_prints_differently_is_a_picture_of_what_it_prints() {
    let w = render(&format!(
        "{PAGE}#set math.equation(numbering: \"(1)\")\n\
         #show math.equation.where(block: true): it => [shown (1a)]\n\
         $ x = y $\n"
    ));
    assert!(office_math(&w).is_empty(), "{:?}", office_math(&w));
    assert!(w.has("docx::rasterized"), "{:?}", w.codes);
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
fn a_placed_picture_painted_under_later_text_lies_behind_it() {
    let w = render(&format!(
        "{PAGE}#place(polygon(fill: red, (0pt, 0pt), (240pt, 0pt), (120pt, 200pt)))\n\
         #place(right + bottom, polygon(fill: blue, (0pt, 0pt), (20pt, 0pt), (10pt, 20pt)))\n\
         Over the triangle.\n"
    ));
    let behind: Vec<bool> = w
        .body_drawings()
        .into_iter()
        .filter(|(_, d)| d.anchored)
        .map(|(_, d)| d.behind)
        .collect();
    assert_eq!(behind, [true, false], "{:?}", w.body_drawings());
    assert!(w.texts().iter().any(|t| t == "Over the triangle."));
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
fn a_heading_whose_body_two_paragraphs_print_styles_neither() {
    let w = render(&format!(
        "{PAGE}#show heading: it => block[#it.body #parbreak() #it.body]\n= Twice\n"
    ));
    assert!(w.body().iter().all(|p| p.style.is_none()), "{:?}", w.body());
}

#[test]
fn a_see_through_shape_keeps_its_opacity() {
    let w = render(&format!(
        "{PAGE}#place(rect(width: 100%, height: 100pt, fill: black.transparentize(25%), \
         stroke: red.transparentize(50%)))\n\
         #place(dy: 120pt, rect(width: 40pt, height: 40pt, fill: black))\n\
         Over the overlay.\n"
    ));
    let xml = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&xml).unwrap();
    let alphas: Vec<Vec<String>> = document
        .descendants()
        .filter(|n| n.tag_name().name() == "spPr")
        .map(|sp| {
            sp.descendants()
                .filter(|n| n.tag_name().name() == "alpha")
                .filter_map(|n| n.attribute("val").map(str::to_string))
                .collect()
        })
        .collect();
    assert_eq!(alphas, [vec!["75000", "50000"], vec![]], "{xml}");
}

#[test]
fn a_paragraph_that_breaks_into_the_next_column_keeps_its_own_indent() {
    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 20pt, columns: 2)\n\
         #set par(first-line-indent: (amount: 10pt, all: true))\n\
         #lorem(30)\n\n#lorem(40)\n",
    );
    for p in w.body() {
        assert!(
            p.ind_left.unwrap_or(0) >= 0,
            "{:?}: {:?}",
            p.text,
            p.ind_left
        );
    }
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
fn a_picture_wider_than_its_table_cell_is_anchored_where_it_sits() {
    let w = render(&format!(
        "{PAGE}#grid(columns: (1fr, 20pt), [Main.],\n\
         move(dx: 10pt, rotate(90deg, origin: top + left, box(width: 80pt, text(16pt)[Caption]))))\n"
    ));
    let held: Vec<(word::Par, word::Drawing)> = w
        .body()
        .into_iter()
        .flat_map(|p| p.drawings.clone().into_iter().map(move |d| (p.clone(), d)))
        .collect();
    assert_eq!(held.len(), 1, "{held:?}");
    let (p, d) = &held[0];
    assert!(p.in_table && d.picture, "{held:?}");
    let (from, x) = d.x.clone().expect("anchored");
    assert_eq!(from, "column");
    assert!(x < 0, "{x}");
}

#[test]
fn a_wrapped_heading_with_drawn_underlines_stays_one_heading() {
    let w = render(&format!(
        "{PAGE}#show heading: underline.with(stroke: 2pt, offset: 4pt)\n\
         #grid(columns: (1fr, 120pt), column-gutter: 10pt, [Main.],\n\
         [= Guest lecture from Dr. Elizabeth Lee on Tuesday\nIts text.])\n"
    ));
    let heading = w.par("Guest lecture from Dr. Elizabeth Lee on Tuesday");
    assert_eq!(heading.style.as_deref(), Some("Heading1"), "{heading:?}");
    assert!(heading.drawings.len() >= 2, "{heading:?}");
    assert!(w.par("Its text.").drawings.is_empty());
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
fn a_shape_in_a_table_inside_a_text_box_stays_out_of_the_box() {
    let w = render(&format!(
        "{PAGE}Body.\n#place(top + right, grid(columns: 2, [Boxed], rect(width: 20pt, height: 10pt)))\n"
    ));
    let doc = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&doc).expect("well-formed");
    let nested = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "txbxContent")
        .flat_map(|t| t.descendants())
        .filter(|n| n.tag_name().name() == "anchor")
        .count();
    assert_eq!(nested, 0);
    let drawings = w.body_drawings();
    assert_eq!(drawings.len(), 2, "{drawings:?}");
    assert!(
        drawings
            .iter()
            .all(|(_, d)| d.x.as_ref().is_some_and(|x| x.0 == "page"))
    );
}

#[test]
fn a_paragraph_in_a_table_cell_keeps_with_the_next_only_in_a_header_row() {
    let w = render(&format!(
        "{PAGE}= Top\nUnder it.\n\
         #table(columns: 2, table.header[Name][Value], [= Celled\nIts text.], [Other])\n"
    ));
    let top = w.par("Top");
    assert!(!top.keep_next && !top.keep_next_off, "{top:?}");
    let celled = w.par("Celled");
    assert!(celled.keep_next_off, "{celled:?}");
    assert!(w.par("Name").keep_next);
}

#[test]
fn a_shape_in_a_table_cell_is_not_anchored_past_a_table_after_it() {
    let w = render(&format!(
        "{PAGE}#grid(columns: (1fr, 80pt), [Main.],\n\
         [Score\n\n#rect(width: 40pt, height: 2pt, fill: red)\n\
         #table(columns: 2, [12], [4])\n\nAfter the score.])\n"
    ));
    let held: Vec<String> = w
        .body()
        .into_iter()
        .filter(|p| !p.drawings.is_empty())
        .map(|p| p.text)
        .collect();
    assert_eq!(held, ["Score"]);
}

/// The `w:line` of the paragraph reading `text` and the `w:position` of its
/// first run, in twips and half-points.
fn line_and_position(w: &word::Word, text: &str) -> (Option<i64>, Option<i64>) {
    let xml = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&xml).expect("well-formed");
    let p = par(&document, text);
    let line = p
        .descendants()
        .find(|d| d.has_tag_name("spacing"))
        .and_then(|s| attr(s, "line"))
        .and_then(|v| v.parse().ok());
    let position = val(p, "position").and_then(|v| v.parse().ok());
    (line, position)
}

#[test]
fn a_glyph_taller_than_its_fixed_row_keeps_the_row_and_its_baseline() {
    let grid = "#grid(columns: (1em, auto), rows: (1em, auto), row-gutter: 8pt, inset: (top: 6pt), \
                text(5em)[Q], none, none, par[Quoted words.], none, par[Someone])";
    let plate = format!("{PAGE}Before.\n\n{grid}\n\nAfter.\n");
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    gaps(
        &w,
        &quill,
        &[("Before.", "Quoted words."), ("Quoted words.", "Someone")],
    );
    let (line, position) = line_and_position(&w, "Q");
    let xml = w.xml("word/document.xml");
    let height: i64 = xml
        .split("<w:trHeight w:val=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|v| v.parse().ok())
        .expect("a row height");
    assert!(line.is_some_and(|l| l <= height), "{line:?} in {height}");
    assert!(position.is_some_and(|p| p < 0), "{position:?}");

    let auto = format!("{PAGE}#grid(columns: (1em, auto), text(5em)[Q], [Quoted words.])\n");
    let (line, position) = line_and_position(&render(&auto), "Q");
    assert!(line.is_some_and(|l| l > 900), "{line:?}");
    assert_eq!(position, None);
}

#[test]
fn a_glyph_taller_than_its_fixed_height_block_keeps_what_follows_in_place() {
    let plate = format!("{PAGE}Before.\n\n#block(height: 20pt, text(60pt)[Q])\n\nAfter.\n");
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    let (line, position) = line_and_position(&w, "Q");
    assert!(line.is_some_and(|l| l <= 400), "{line:?}");
    assert!(position.is_some_and(|p| p < 0), "{position:?}");
    let word = w.word_baseline("After.");
    let typst = word::typst_baseline(&quill, "After.") - word::top_margin(&w);
    assert!(
        (word - typst).abs() < 1.0,
        "Word {word:.2} pt, Typst {typst:.2} pt below the margin"
    );
}

#[test]
fn a_glyph_overflowing_a_tables_last_fixed_row_leaves_the_row_its_height() {
    let grid = "#grid(columns: (1em, auto), rows: (auto, 1em), row-gutter: 8pt, inset: (top: 6pt), \
                none, par[Top words.], text(5em)[Q], par[Quoted words.])";
    let plate = format!("{PAGE}Before.\n\n{grid}\n\nAfter.\n");
    let w = render(&plate);
    let quill = common::quill_with_plate(
        &common::yaml(""),
        &format!("#import \"@local/quillmark-helper:0.2.0\" as qm\n{plate}"),
    );
    let xml = w.xml("word/document.xml");
    let row = xml.rsplit("<w:tr>").next().expect("a row");
    let twips = |after: &str| -> i64 {
        row.split(after)
            .nth(1)
            .and_then(|s| s.split('"').next())
            .and_then(|v| v.parse().ok())
            .expect(after)
    };
    let last = twips("<w:trHeight w:val=\"") + twips("<w:top w:w=\"") + twips("<w:bottom w:w=\"");
    assert!(
        (last - 220).abs() <= 1,
        "the row's 1em, not the glyph's ink: {last}"
    );
    let (_, position) = line_and_position(&w, "Q");
    assert!(position.is_some_and(|p| p < 0), "{position:?}");
    let word = w.word_baseline("After.");
    let typst = word::typst_baseline(&quill, "After.") - word::top_margin(&w);
    assert!(
        (word - typst).abs() < 1.0,
        "Word {word:.2} pt, Typst {typst:.2} pt below the margin"
    );
}

#[test]
fn a_table_typst_pulls_above_the_first_pages_text_area_floats_where_typst_sets_it() {
    let float = |plate: &str| {
        let xml = render(&format!("{PAGE}{plate}Body.\n")).xml("word/document.xml");
        let doc = roxmltree::Document::parse(&xml).expect("xml");
        doc.descendants()
            .find(|n| n.has_tag_name("tblpPr"))
            .map(|n| {
                (
                    attr(n, "vertAnchor"),
                    attr(n, "tblpY").and_then(|y| y.parse::<i64>().ok()),
                )
            })
    };
    assert_eq!(
        float("#pad(top: -30pt, table(columns: 1, [Head]))\n"),
        Some((Some("margin".into()), Some(-600)))
    );
    assert_eq!(float("#table(columns: 1, [Head])\n"), None);
}

#[test]
fn a_scaled_picture_keeps_the_line_typst_lays_it_out_in_and_is_drawn_where_typst_draws_it() {
    let picture = |reflow: bool| {
        let w = render(&format!(
            "{PAGE}#let dot = image(bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130)), width: 10pt)\n\
             Above.\n\n#scale(origin: top + left, 400%, reflow: {reflow}, dot)\n\nBelow.\n"
        ));
        w.body()
            .into_iter()
            .find_map(|p| {
                let d = p.drawings.into_iter().find(|d| d.picture)?;
                Some((p.line, d.anchored, d.height))
            })
            .expect("the picture")
    };
    assert_eq!(picture(false), (Some(200), true, 40 * 12700));
    let (_, anchored, height) = picture(true);
    assert_eq!((anchored, height), (false, 40 * 12700));
}

#[test]
fn a_block_or_pad_wider_than_the_text_keeps_its_overhang() {
    let w = render(&format!(
        "{PAGE}#block(width: 100% + 2in)[#set align(center)\nA centred title.]\n\
         #pad(left: -30pt, right: -30pt, table(columns: (1fr,), [Wide cell.]))\n"
    ));
    let title = w.par("A centred title.");
    assert_eq!(title.jc.as_deref(), Some("center"));
    assert_eq!((title.ind_left, title.ind_right), (None, Some(-2880)));
    let xml = w.xml("word/document.xml");
    assert!(xml.contains("<w:tblW w:w=\"6000\""), "the page's width");
    assert!(
        xml.contains("<w:tblInd w:w=\"-600\""),
        "from the page's edge"
    );
}

#[test]
fn a_blocks_right_inset_ends_its_lines_short_of_the_edge() {
    let w = render(&format!(
        "{PAGE}#block(inset: (right: 40pt))[#align(right)[Right text.]]\n"
    ));
    assert_eq!(w.par("Right text.").ind_right, Some(800));
}

#[test]
fn a_cell_set_in_small_caps_by_a_show_rule_takes_its_inset_once() {
    let w = render(&format!(
        "{PAGE}#set table(inset: 7pt)\n#show table.cell.where(y: 0): smallcaps\n\
         #table(columns: 2, table.header[Quantity][Unit], [length], [m])\n"
    ));
    let head = w.par("Quantity");
    assert_eq!((head.ind_left, head.ind_right), (None, None));
    let xml = w.xml("word/document.xml");
    assert_eq!(xml.matches("<w:smallCaps/>").count(), 2, "{xml}");
}

#[test]
fn a_pad_in_a_box_keeps_its_text_in_the_line() {
    let w = render(&format!(
        "{PAGE}Before #box(pad(left: 10pt, bottom: 10pt, [Padded])) after.\n"
    ));
    let texts = w.texts();
    assert!(
        texts.iter().any(|t| t.contains("Padded after.")),
        "{texts:?}"
    );
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
}

#[test]
fn a_list_whose_marker_is_empty_prints_none() {
    let w = render(&format!("{PAGE}#set list(marker: \"\")\n- one\n- two\n"));
    assert_eq!(numbered(&w, "one").expect("numbered").text, "");
    assert!(!w.has("docx::list_marker_replaced"), "{:?}", w.codes);
}

#[test]
fn a_cell_keeps_where_typst_sets_its_content_in_the_row() {
    let w = render(&format!(
        "{PAGE}#table(columns: 3, align: horizon, [A], table.cell(align: bottom)[B], [C \\ D])\n"
    ));
    let xml = w.xml("word/document.xml");
    let valigns: Vec<&str> = xml
        .split("<w:vAlign w:val=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .collect();
    assert_eq!(valigns, ["center", "bottom", "center"]);
}

#[test]
fn a_placed_paragraph_typst_wraps_wraps_at_its_box() {
    let w = render(&format!(
        "{PAGE}Body.\n#place(top + left, dy: 120pt, box(width: 100pt)[Words enough that \
         Typst wraps them onto more than one line.])\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(xml.contains("wrap=\"square\""), "{xml}");
}

#[test]
fn a_table_that_runs_on_into_the_next_column_is_measured_in_each_column() {
    let rows: String = (1..=24).map(|i| format!("[Row {i}.], ")).collect();
    let w = render(&format!("{PAGE}#columns(2)[#table(columns: 1, {rows})]\n"));
    let cells: Vec<_> = w.body().into_iter().filter(|p| p.in_table).collect();
    assert!(cells.iter().any(|p| p.text == "Row 24."));
    for p in &cells {
        assert!(
            p.ind_left.is_none_or(|l| l.abs() < 100),
            "{}: {:?}",
            p.text,
            p.ind_left
        );
    }
    let xml = w.xml("word/document.xml");
    let bottoms = xml
        .split("<w:bottom w:w=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next()?.parse::<i64>().ok());
    for b in bottoms {
        assert!(b < 200, "a cell's bottom margin is its inset: {b}");
    }
}

#[test]
fn a_pictures_height_moves_no_gap_around_it() {
    let spacing = |height: u32| {
        let w = render(&format!(
            "{PAGE}#let dot = image(bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130)), width: 80pt, height: {height}pt)\n\
             Above.\n\n#figure(dot, caption: [Cap.])\n\nAfter.\n\nMore.\n"
        ));
        w.body()
            .iter()
            .map(|p| (p.text.clone(), p.space_before))
            .collect::<Vec<_>>()
    };
    let (short, tall) = (spacing(30), spacing(150));
    assert_eq!(short, tall);
    assert!(
        short.iter().skip(1).all(|(_, b)| b.is_some_and(|b| b > 0)),
        "{short:?}"
    );
}

#[test]
fn a_negative_spacing_at_a_pages_top_moves_nothing_in_word() {
    let stack = "#align(center, text(16pt)[Title])\n#v(4pt)\nAuthors\n\nBody one.\n\nBody two.\n";
    let spacing = |plate: String| {
        render(&plate)
            .body()
            .iter()
            .map(|p| (p.text.clone(), p.space_before, p.line))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        spacing(format!("{PAGE}#v(-20pt)\n{stack}")),
        spacing(format!("{PAGE}{stack}"))
    );
}

#[test]
fn a_rule_closing_a_heading_line_is_a_leader_as_thick_as_the_rule_and_on_its_height() {
    let leader = |stroke: &str| {
        let w = render(&format!(
            "{PAGE}#text(16pt, weight: \"bold\")[Experience] \
             #box(width: 1fr, line(length: 100%, stroke: {stroke}))\n"
        ));
        let doc = w.xml("word/document.xml");
        let tab = doc.find("<w:tab/>").expect("the leader's tab");
        let run = doc[..tab].rfind("<w:r>").expect("its run");
        doc[run..tab].to_string()
    };
    let (thin, thick) = (leader("0.9pt"), leader("3pt"));
    let size = |run: &str| -> u32 {
        let at = run.find("<w:sz w:val=\"").expect("a size") + 13;
        run[at..at + run[at..].find('"').unwrap()].parse().unwrap()
    };
    assert!(
        size(&thin) < 32 && size(&thick) > 2 * size(&thin),
        "{thin}\n{thick}"
    );
    assert!(
        !thin.contains("<w:b/>") && thin.contains("<w:position"),
        "{thin}"
    );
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
fn an_empty_box_stroked_below_alone_is_a_blank_as_wide_as_the_box() {
    let w = render(&format!(
        "{PAGE}State of #box(width: 4cm, stroke: (bottom: 0.5pt), outset: (bottom: 2pt))[] \\\n\
         County of #box(width: 4cm, stroke: (bottom: 0.5pt))[]\n"
    ));
    let doc = w.xml("word/document.xml");
    assert_eq!(doc.matches("<w:u w:val=\"single\"/>").count(), 2, "{doc}");
    assert!(w.body().iter().all(|p| p.drawings.is_empty()), "{doc}");
    assert_eq!(
        doc.matches("<w:tab/>").count(),
        1,
        "the first blank's stop lies inside the second"
    );
    assert_eq!(doc.matches("<w:tab ").count(), 1, "{doc}");
    assert!(doc.contains("\u{a0}\u{a0}\u{a0}"), "{doc}");
}

#[test]
fn a_column_pushed_off_the_page_by_a_negative_inset_ends_at_the_pages_edge() {
    let w = render(&format!(
        "{PAGE}#block(inset: (left: -100000pt - 10pt), grid(columns: (100000pt, 1fr), \
         align(right)[10:15 #h(10pt)], [Opening of the meeting]))\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(!xml.contains("w:w=\"2000000\""), "{xml}");
    assert!(xml.contains("<w:tblInd w:w=\"-600\""), "{xml}");
    assert!(
        w.par("10:15")
            .ind_right
            .is_some_and(|r| (150..=200).contains(&r))
    );
    assert!(
        w.texts()
            .iter()
            .any(|t| t.contains("Opening of the meeting"))
    );
}

#[test]
fn a_left_aligned_numbered_equation_keeps_its_place_and_an_aligned_one_aligns_in_word() {
    let w = render(&format!(
        "{PAGE}#set math.equation(numbering: \"(1)\")\n\
         #[#show math.equation: set align(left)\n$ a + b = c $]\n\n\
         $ f(x) &= x^2 \\ &= y $\n"
    ));
    let math = office_math(&w);
    let [(left, _, jc), (aligned, kinds, _)] = &math[..] else {
        panic!("{math:?}")
    };
    assert_eq!((left.as_str(), jc.as_deref()), ("a+b=c", None));
    assert!(w.par("\t(1)").drawings.is_empty());
    assert!(
        w.xml("word/document.xml")
            .contains("<w:tab w:val=\"right\"")
    );
    assert_eq!(aligned, "fx&=x2&=y#(2)");
    assert!(!kinds.contains(&"m".into()), "{kinds:?}");
}

#[test]
fn a_shape_in_the_flow_is_anchored_down_from_its_paragraph_and_a_placed_one_to_the_page() {
    let w = render(&format!(
        "{PAGE}First.\n\n#rect(width: 40pt, height: 10pt, fill: blue)\nAfter the rect.\n\n\
         #place(top + right, dy: 150pt, rect(width: 20pt, height: 20pt, fill: red))\n"
    ));
    let doc = w.xml("word/document.xml");
    let drawings: Vec<word::Drawing> = w
        .body()
        .into_iter()
        .flat_map(|p| p.drawings)
        .filter(|d| d.anchored)
        .collect();
    let flow = drawings
        .iter()
        .find(|d| d.width == 40 * 12700)
        .expect("the rect in the flow");
    let (from, y) = flow.y.clone().expect("a vertical offset");
    assert_eq!(from, "paragraph", "{doc}");
    assert!((0..=10 * 12700).contains(&y), "{doc}");
    assert_eq!(flow.x.as_ref().map(|x| x.0.as_str()), Some("page"));
    let placed = drawings
        .iter()
        .find(|d| d.width != 40 * 12700)
        .expect("the placed rect");
    assert_eq!(
        placed.y.as_ref().map(|y| y.0.as_str()),
        Some("page"),
        "{doc}"
    );
}

#[test]
fn a_row_with_a_framed_card_keeps_one_top_margin_and_the_plain_cell_makes_up_the_rest() {
    let w = render(&format!(
        "{PAGE}Above.\n\n#grid(columns: (1fr, 1fr), gutter: 12pt,\n\
         block(fill: luma(235), inset: 10pt, width: 100%)[Card text.],\n\
         block(inset: 10pt)[Plain text.])\n"
    ));
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let tops: Vec<&str> = doc
        .descendants()
        .filter(|n| n.has_tag_name((W, "tcMar")))
        .filter_map(|m| m.children().find(|c| c.has_tag_name((W, "top"))))
        .filter_map(|t| t.attribute((W, "w")))
        .collect();
    assert!(tops.windows(2).all(|p| p[0] == p[1]), "{tops:?}");
    let card = w.par("Card text.").space_before.unwrap_or(0);
    let plain = w.par("Plain text.").space_before.unwrap_or(0);
    assert!(plain > card, "{plain} against {card}");
}

#[test]
fn a_right_aligned_cell_whose_ink_stops_short_of_the_edge_takes_no_right_indent() {
    let w = render(&format!(
        "{PAGE}#table(columns: (1fr, auto), stroke: none, inset: 0pt, column-gutter: 6pt,\n\
         [*Data Scientist*], align(right, emph[Aurora, WA]),\n\
         [Company], align(right)[2019 - Present])\n"
    ));
    assert_eq!(w.par("Aurora, WA").ind_right, None);
    assert_eq!(w.par("2019 - Present").ind_right, None);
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
    let part = |ext: &str| -> Vec<String> {
        w.parts
            .iter()
            .filter(|(name, _)| name.starts_with("word/media/") && name.ends_with(ext))
            .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
            .collect()
    };
    let (pngs, svgs) = (part(".png"), part(".svg"));
    assert_eq!((pngs.len(), svgs.len()), (4, 3));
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
fn a_vector_logo_cropped_to_cover_its_box_carries_an_svg_copy_of_the_shown_part() {
    let svg = r#"<svg xmlns='http://www.w3.org/2000/svg' width='200' height='100' viewBox='0 0 200 100'><circle cx='100' cy='50' r='40' fill='red'/></svg>"#;
    let w = render(&format!(
        "{PAGE}#image(bytes(\"{svg}\"), width: 100pt, height: 25pt, fit: \"cover\")\n"
    ));
    let svg = w
        .parts
        .iter()
        .find(|(name, _)| name.ends_with(".svg"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .expect("an SVG copy");
    assert!(
        svg.starts_with("<svg viewBox=\"0 25 200 50\"") && svg.contains("height=\"50\""),
        "{svg}"
    );
}

#[test]
fn a_shape_a_background_draws_on_one_page_alone_is_in_the_body_and_starts_no_section() {
    let w = render(
        "#set page(width: 300pt, height: 300pt, margin: 30pt,\n\
         header: [Memo #h(1fr) #context counter(page).display()],\n\
         background: context if here().page() == 2 {\n\
           place(dx: 40pt, dy: 120pt, polygon(fill: rgb(101, 89, 76, 36), (0pt, 0pt), (200pt, 2pt), (199pt, 60pt), (1pt, 58pt)))\n\
         })\n\
         #for i in range(10) [#lorem(30)\n\n]\n",
    );
    let body = w.xml("word/document.xml");
    assert_eq!(body.matches("<w:sectPr").count(), 1);
    assert!(body.contains("<a:custGeom>") && body.contains("behindDoc=\"1\""));
}

#[test]
fn an_auto_column_of_text_word_rounds_up_to_a_half_point_is_wide_enough_for_it() {
    let column = |size: &str| -> f64 {
        let w = render(&format!(
            "{PAGE}#grid(columns: (1fr, auto), [Name], align(right, text({size})[maya\\@northwind.example]))\n"
        ));
        w.xml("word/document.xml")
            .split("<w:gridCol w:w=\"")
            .nth(2)
            .and_then(|s| s.split('"').next()?.parse().ok())
            .expect("a second column")
    };
    let (rounded, whole) = (column("6.75pt"), column("7pt"));
    assert!(rounded >= whole - 10.0, "{rounded} against {whole}");
}

#[test]
fn a_float_on_the_next_page_waits_for_a_paragraph_that_starts_there() {
    let w = render(
        "#set page(width: 400pt, height: 400pt, margin: 40pt)\n\
         #lorem(120)\n\n\
         #figure(placement: auto, table(columns: 3, ..range(24).map(i => [#i])), caption: [A table])\n\n\
         Spanning #lorem(80)\n\n\
         Following #lorem(60)\n",
    );
    let xml = w.xml("word/document.xml");
    let anchor = xml.find("<w:txbxContent>").expect("a floated table");
    let start = xml[..anchor].rfind("<w:p>").expect("its paragraph");
    let end = anchor + xml[anchor..].find("</w:txbxContent>").expect("its end");
    let rest = &xml[end..];
    let held = &rest[..rest.find("</w:p>").expect("the paragraph's end")];
    assert!(!xml[start..anchor].contains("Spanning") && !held.contains("Spanning"));
    assert!(held.contains("Following"), "{held}");
}

#[test]
fn the_gap_below_a_framed_box_with_no_ink_of_its_own_runs_from_the_line_above_it() {
    let w = render(&format!(
        "{PAGE}One.\n\n#box(stroke: 0.5pt, inset: 6pt, rect(width: 200pt, height: 100pt, stroke: none))\n\nTwo.\n"
    ));
    let before = w.par("Two.").space_before.expect("space before");
    assert!((2300..2700).contains(&before), "{before}");
}

#[test]
fn a_line_raised_by_a_picture_starts_where_the_picture_does() {
    let w = render(&format!(
        "{PAGE}One.\n\n#box(width: 3cm, height: 1.5cm, clip: true, circle(radius: 0.75cm, fill: teal))\n\nTwo.\n"
    ));
    let pictured = w
        .body()
        .into_iter()
        .find(|p| !p.drawings.is_empty())
        .expect("a picture");
    let before = pictured.space_before.expect("space before");
    assert!(before < 300, "{before}");
}

#[test]
fn a_slightly_rounded_badge_is_a_box_behind_its_text_not_a_picture_beside_it() {
    let w = render(&format!(
        "{PAGE}#box(fill: luma(230), inset: 6pt, radius: 2pt)[*AT RISK*]\n\n\
         #box(width: 2cm, height: 1cm, clip: true, circle(radius: 0.5cm, fill: teal))\n"
    ));
    let pngs = w
        .parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/media/") && name.ends_with(".png"))
        .count();
    assert_eq!(pngs, 1);
    assert!(w.texts().iter().any(|t| t.contains("AT RISK")));
}

#[test]
fn a_shaded_box_in_running_text_keeps_its_inset_as_space_at_its_edges() {
    let spacings = |paint: &str| {
        let w = render(&format!(
            "{PAGE}Call #box({paint}, inset: (x: 4pt))[run] now.\n"
        ));
        let doc = w.xml("word/document.xml");
        doc.match_indices("<w:spacing w:val=\"")
            .map(|(i, m)| {
                let v = &doc[i + m.len()..];
                v[..v.find('"').unwrap()].parse::<i32>().unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(spacings("fill: luma(220)"), [80, 80]);
    assert_eq!(spacings("fill: luma(220), stroke: 1pt"), [60, 60]);
}

#[test]
fn a_blocks_outset_widens_its_shading_past_its_inset() {
    let pads = |outset: &str| {
        let w = render(&format!(
            "{PAGE}#block(fill: luma(220), inset: 6pt, outset: {outset})[Shaded.]\n"
        ));
        let doc = w.xml("word/document.xml");
        let at = doc.find("<w:left w:val=\"single\"").expect("a left border");
        let tail = &doc[at..];
        let space = tail.find("w:space=\"").unwrap() + 9;
        tail[space..space + tail[space..].find('"').unwrap()].to_string()
    };
    assert_eq!(pads("0pt"), "6");
    assert_eq!(pads("4pt"), "10");
}

#[test]
fn a_heading_shown_in_a_filled_block_pads_its_bar_from_its_line_not_its_inset() {
    let w = render(&format!(
        "{PAGE}#show heading: it => block(fill: navy, inset: 6pt, width: 100%, it.body)\n\
         = Bar\nText.\n"
    ));
    let doc = w.xml("word/document.xml");
    let bar = &doc[..doc.find(">Bar<").expect("the heading")];
    let top = bar.rfind("<w:top ").expect("a top border");
    assert!(
        !bar[top..].starts_with("<w:top w:val=\"single\" w:sz=\"2\" w:space=\"6\""),
        "{bar}"
    );
}

#[test]
fn a_placed_box_holding_a_centred_line_wraps_at_its_width() {
    let w = render(&format!(
        "{PAGE}#place(top + left, block(width: 120pt)[\
         #box(width: 40pt, height: 40pt, fill: olive, align(center + horizon)[A])\n\
         #v(8pt)\nLeft line])\nBody.\n"
    ));
    let doc = w.xml("word/document.xml");
    assert!(doc.contains("wrap=\"square\""), "{doc}");
}

#[test]
fn a_sized_box_rounded_slightly_keeps_its_corners() {
    let w = render(&format!(
        "{PAGE}#box(width: 40pt, height: 40pt, fill: olive, radius: 4pt, align(center + horizon)[A])\n"
    ));
    let document = w.xml("word/document.xml");
    assert!(
        document.contains("prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val 10000\"/>"),
        "{document}"
    );
}

#[test]
fn a_translucent_paint_in_an_svg_copy_is_a_colour_and_an_opacity() {
    let w = render(&format!(
        "{PAGE}#circle(radius: 20pt, fill: rgb(\"#f4a4a2cc\"), stroke: (dash: \"dashed\"))\n"
    ));
    let svg = w
        .parts
        .iter()
        .find(|(name, _)| name.ends_with(".svg"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .expect("an SVG copy");
    assert!(
        svg.contains("fill=\"#f4a4a2\" fill-opacity=\"0.800\""),
        "{svg}"
    );
}

#[test]
fn an_aligned_paragraph_boxed_beside_a_boxed_heading_stays_on_its_line() {
    let w = render(&format!(
        "{PAGE}#block[\n  #box[== Thread Pool]\n  #box(width: 1fr)[\n    #align(right)[May 2021 - Present]\n  ]\n]\n\nAfter.\n"
    ));
    let texts = w.texts();
    assert!(
        texts.iter().any(|t| t.contains("Thread\u{a0}Pool")),
        "{texts:?}"
    );
    let xml = w.xml("word/document.xml");
    assert!(!xml.contains("<wp:anchor"), "{xml}");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let row = par(
        &doc,
        "Thread\u{a0}Pool May\u{a0}2021\u{a0}\u{2011}\u{a0}Present",
    );
    assert!(
        row.descendants()
            .any(|n| n.has_tag_name("tab") && attr(n, "val").as_deref() == Some("right")),
        "a right tab holds the date at the edge"
    );
}

#[test]
fn a_row_number_set_out_into_the_margin_widens_its_column_to_hold_it() {
    let w = render(&format!(
        "{PAGE}#table(columns: (0pt, 1fr), stroke: none, inset: 4pt,\n  align(right)[10|], [Item one],\n  align(right)[20|], [Item two])\n"
    ));
    let xml = w.xml("word/document.xml");
    let first: i64 = xml
        .split("<w:gridCol w:w=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("a grid column");
    assert!(first >= 400, "{first}");
    assert!(w.texts().iter().any(|t| t == "10|"));
}

#[test]
fn a_closing_line_keeps_with_the_signature_picture_below_it() {
    let w = render(&format!(
        "{PAGE}#let dot = image(bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130)), width: 80pt, height: 40pt)\n\
         A first paragraph of the letter, long enough to wrap onto a second line of the page.\n\n\
         With kind regards\n\n#dot\n\nKerstin Humm\n"
    ));
    assert!(
        w.par("With kind regards").keep_next,
        "{:?}",
        w.par("With kind regards")
    );
    let first = w
        .body()
        .into_iter()
        .find(|p| p.text.starts_with("A first"))
        .expect("the body");
    assert!(!first.keep_next);
}

#[test]
fn a_row_holding_a_heading_kept_whole_with_its_rule_is_kept_whole() {
    let w = render(&format!(
        "{PAGE}#grid(columns: (40pt, 1fr), [14:44], block(breakable: false, grid(columns: (auto, 1fr), align: horizon, [== End], line(length: 100%))))\n\nlast-time: 1444\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(xml.matches("<w:cantSplit/>").count() >= 2, "{xml}");
}

#[test]
fn a_column_rule_takes_its_paint_from_the_cells_it_runs_between() {
    let w = render(&format!(
        "{PAGE}#table(columns: 2, stroke: (x, y) => if x == 0 {{ (right: 0.5pt + rgb(\"#aaaaaa\")) }},\n  table.vline(x: 1, stroke: 0.5pt),\n  [One], [Two])\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(xml.contains("w:color=\"AAAAAA\""), "{xml}");
    assert!(!xml.contains("w:color=\"000000\""), "{xml}");
}

#[test]
fn a_cells_own_stroke_wins_over_its_neighbours_table_stroke() {
    let w = render(&format!(
        "{PAGE}#table(columns: 2, stroke: 1pt,\n  table.cell(stroke: (right: 0.5pt + rgb(\"#aaaaaa\")))[One], [Two])\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(
        xml.contains("<w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"AAAAAA\"/>"),
        "{xml}"
    );
}

#[test]
fn a_side_that_sets_only_its_dash_takes_its_width_and_paint_from_its_neighbour() {
    let w = render(&format!(
        "{PAGE}#table(columns: 2, stroke: (x, y) => (left: (dash: \"solid\"), right: 0.4pt + rgb(\"#aaaaaa\")),\n  [One], [Two])\n"
    ));
    let xml = w.xml("word/document.xml");
    let second = xml.split("<w:tc>").nth(2).expect("a second cell");
    assert!(
        second.contains("<w:left w:val=\"single\" w:sz=\"3\" w:space=\"0\" w:color=\"AAAAAA\"/>"),
        "{second}"
    );
}

#[test]
fn an_equation_a_show_rule_sets_line_by_line_is_office_math_per_line_and_keeps_its_references() {
    let w = word::render(&format!(
        "{PAGE}#set math.equation(numbering: \"(1)\")\n\
         #show math.equation.where(block: true): it => {{\n\
           if it.has(\"label\") and it.label == <line> {{ return it }}\n\
           grid(columns: (1fr, auto), row-gutter: 0.6em,\n\
             [#math.equation(block: true, numbering: none, $x = 1$)<line>], [(1a)],\n\
             [#math.equation(block: true, numbering: none, $y = 2$)<line>], [(1b)])\n\
         }}\n\
         $ x = 1 \\ y = 2 $ <both>\n\
         See @both.\n"
    ));
    let math: Vec<String> = office_math(&w).into_iter().map(|m| m.0).collect();
    assert_eq!(math, ["x=1", "y=2"], "{:?}", w.codes);
    assert!(
        !w.has("docx::rasterized") && !w.has("docx::link_internal"),
        "{:?}",
        w.codes
    );
    assert!(
        w.xml("word/document.xml")
            .contains("<w:hyperlink w:anchor=\"_Ref")
    );
}

#[test]
fn a_page_background_filled_with_a_tiling_is_a_shape_repeating_one_cell() {
    let w = render(
        "#let grain = tiling(size: (20pt, 20pt), place(line(start: (2pt, 3pt), end: (5pt, 8pt))))\n\
         #set page(width: 300pt, height: 300pt, margin: 30pt, background: rect(width: 100%, height: 100%, fill: grain))\n\
         Text.\n",
    );
    let pngs: Vec<(u32, u32)> = w
        .parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/media/") && name.ends_with(".png"))
        .map(|(_, b)| {
            let be = |at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
            (be(16), be(20))
        })
        .collect();
    assert_eq!(pngs, [(83, 83)]);
    let header = w.xml("word/header1.xml");
    assert!(
        header.contains("<a:tile tx=\"0\" ty=\"0\" sx=\"32129\" sy=\"32129\""),
        "{header}"
    );
    assert!(!header.contains("<w:txbxContent>"), "{header}");
    assert!(!header.contains("<pic:pic>"), "{header}");
}

#[test]
fn a_rect_filled_with_a_linear_gradient_is_a_shape_with_a_gradient_fill() {
    let w = render(&format!(
        "{PAGE}Text.\n#rect(width: 100%, height: 40pt, fill: gradient.linear(red, blue, angle: 90deg))\n"
    ));
    let document = w.xml("word/document.xml");
    let fill = &document[document.find("<a:gradFill").expect("a gradient fill")..];
    assert!(
        fill.starts_with(
            "<a:gradFill rotWithShape=\"1\"><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF4136\"/>"
        ),
        "{fill}"
    );
    assert!(
        fill.contains("<a:lin ang=\"5400000\" scaled=\"1\"/>"),
        "{fill}"
    );
    assert!(!w.has("docx::rasterized"), "{:?}", w.codes);
}

#[test]
fn a_framed_block_keeps_its_right_border_on_its_side_and_its_slack_inside() {
    let w = render(&format!(
        "{PAGE}#block(stroke: 1pt, inset: 6pt, width: 100%)[A framed block]\n"
    ));
    let xml = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&xml).unwrap();
    let p = par(&document, "A framed block");
    let right = |n: roxmltree::Node| {
        n.descendants()
            .find(|d| d.has_tag_name("right") && d.parent().is_some_and(|p| p.has_tag_name("pBdr")))
            .and_then(|d| attr(d, "space"))
            .and_then(|s| s.parse::<f64>().ok())
            .expect("a right border")
    };
    let space = right(p);
    let indent = p
        .descendants()
        .find(|d| d.has_tag_name("ind"))
        .and_then(|d| attr(d, "right"))
        .and_then(|s| s.parse::<f64>().ok())
        .expect("a right indent")
        / 20.0;
    assert!(space < 5.0, "the slack comes out of the space: {space}");
    assert!((0.0..=1.5).contains(&(indent - space)), "{indent} {space}");
}

#[test]
fn an_equation_its_show_rule_sets_in_a_grid_is_one_picture_with_no_empty_cells_after_it() {
    let w = word::render(&format!(
        "{PAGE}#set math.equation(numbering: \"(1)\")\n\
         #show math.equation.where(block: true): it => {{\n\
           if it.has(\"label\") and it.label == <line> {{ return it }}\n\
           grid(columns: (1fr, auto), row-gutter: 0.6em,\n\
             [#math.equation(block: true, numbering: none, $x = #box[a]$)<line>], [(1a)],\n\
             [#math.equation(block: true, numbering: none, $y = #box[b]$)<line>], [(1b)])\n\
         }}\n\
         Before.\n\n$ x = a \\ y = b $\n\nAfter.\n"
    ));
    assert!(!w.has("docx::ink_dropped"), "{:?}", w.codes);
    let body = w.body();
    assert_eq!(body.len(), 3, "{:?}", w.texts());
    assert_eq!(body[1].drawings.len(), 1, "{:?}", body[1]);
    let inset = body[1].ind_left.unwrap_or(0);
    assert!(
        inset > 20 * 60,
        "the picture starts where its ink does: {:?}",
        body[1]
    );
}

#[test]
fn a_letter_centred_in_a_filled_square_box_is_centred_in_the_square() {
    let w = render(&format!(
        "{PAGE}#box(width: 40pt, height: 40pt, fill: orange, radius: 3pt, align(center + horizon, text(20pt)[A]))\n"
    ));
    let xml = w.xml("word/document.xml");
    let document = roxmltree::Document::parse(&xml).unwrap();
    let p = par(&document, "A");
    let ind = p
        .descendants()
        .find(|d| d.has_tag_name("ind"))
        .expect("indents to the square's sides");
    let right = attr(ind, "right").and_then(|v| v.parse::<i32>().ok());
    assert_eq!(right, Some(20 * (240 - 40)), "{xml}");
    assert_eq!(val(p, "jc").as_deref(), Some("center"));
}

#[test]
fn a_row_number_pulled_into_the_margin_by_a_negative_inset_widens_its_column() {
    let w = render(&format!(
        "{PAGE}#table(columns: (auto, 1fr), stroke: none, inset: (x, y) => if x == 0 {{ (left: -25pt, right: 10pt, y: 4pt) }} else {{ 4pt }},\n  align(right)[*10* |], [Item ten],\n  align(right)[*11* |], [Item eleven])\n"
    ));
    let xml = w.xml("word/document.xml");
    let first: i64 = xml
        .split("<w:gridCol w:w=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("a grid column");
    assert!(first >= 400, "{first}");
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
fn a_thick_line_runs_along_its_middle() {
    let w = render(&format!(
        "{PAGE}Text.\n#place(top + left, dx: 20pt, dy: 40pt, line(length: 100pt, stroke: 2pt + white))\n"
    ));
    let xml = w.xml("word/document.xml");
    let line = xml.split("prst=\"line\"").next().expect("a drawing");
    let ext = line.rsplit("<a:ext ").next().expect("an extent");
    let cy: i64 = ext
        .split("cy=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("a height");
    assert!(xml.contains("prst=\"line\""), "{xml}");
    assert_eq!(cy, 0, "a line is level, not drawn corner to corner");
}

#[test]
fn a_picture_beside_a_short_cell_sets_its_rows_foot() {
    let w = render(&format!(
        "{PAGE}#let dot = image(bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130)), width: 80pt, height: 120pt)\n\
         #grid(columns: (1fr, 40pt), dot, [A])\n\nAfter.\n"
    ));
    let xml = w.xml("word/document.xml");
    let picture = xml.split("<wp:inline").next().expect("a picture");
    let bottom: i64 = picture
        .rsplit("<w:bottom w:w=\"")
        .next()
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("the picture cell's bottom margin");
    assert!(bottom < 100, "the picture fills its row: {bottom}");
}

#[test]
fn a_table_pulled_into_its_cells_inset_takes_the_inset_off_the_cell() {
    let w = render(&format!(
        "{PAGE}#table(columns: (30pt, 140pt), inset: 10pt,\n  [*3* |],\n  pad(left: -10pt, table(columns: (123pt,), inset: (left: 0pt, right: 4pt), stroke: none, [*Woodstock's whereabouts*], [time: 5 mins])))\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(!xml.contains("<w:tblInd w:w=\"-"), "{xml}");
    let nested = xml.split("<w:tbl>").nth(2).expect("a nested table");
    let outer_cell = xml.split("<w:tbl>").nth(1).expect("the outer table");
    let last_tc = outer_cell
        .rsplit("<w:tcMar>")
        .next()
        .expect("a cell margin");
    assert!(last_tc.contains("<w:left w:w=\"0\""), "{outer_cell}");
    assert!(nested.contains("<w:tblInd w:w=\"0\""), "{nested}");
}

#[test]
fn letter_spaced_text_is_not_spaced_after_its_last_letter() {
    let w = render(&format!(
        "{PAGE}#text(tracking: 1.2pt, weight: \"bold\")[TERMS]\n"
    ));
    let xml = w.xml("word/document.xml");
    let (tracked, rest) = xml
        .split_once("<w:t>TERM</w:t>")
        .expect("the tracked letters");
    assert!(
        tracked
            .rsplit("<w:r>")
            .next()
            .unwrap()
            .contains("<w:spacing w:val=\"24\"/>"),
        "{xml}"
    );
    let last = rest.split("<w:t>S</w:t>").next().expect("the last letter");
    assert!(!last.contains("<w:spacing"), "{xml}");
}

#[test]
fn a_table_that_opens_the_body_keeps_the_space_above_it() {
    let w = render(&format!(
        "{PAGE}#v(20pt)\n#grid(columns: (1fr, 1fr), [University], [Institute])\n"
    ));
    let doc = w.xml("word/document.xml");
    let table = doc.find("<w:tbl>").expect("a table");
    let above = &doc[doc.find("<w:body>").unwrap()..table];
    let line = above
        .split("w:line=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse::<i64>().ok());
    assert!(line.is_some_and(|l| (280..=420).contains(&l)), "{above}");
}

const DOT: &str = "bytes((137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130))";

#[test]
fn a_dashed_shape_and_a_dotted_rule_keep_their_dashes() {
    let w = render(&format!(
        "{PAGE}Text.\n#square(size: 30pt, stroke: (thickness: 1pt, dash: \"dash-dotted\"))\n#line(length: 50%, stroke: (thickness: 1pt, dash: \"dotted\"))\n"
    ));
    let xml = w.xml("word/document.xml");
    assert!(
        xml.contains("<a:custDash><a:ds d=\"300000\" sp=\"200000\"/><a:ds d=\"100000\" sp=\"200000\"/></a:custDash>"),
        "{xml}"
    );
    assert!(xml.contains("<w:bottom w:val=\"dotted\""), "{xml}");
}

#[test]
fn a_figure_floated_to_the_bottom_starts_its_box_at_its_picture() {
    let w = render(&format!(
        "{PAGE}Text.\n#pagebreak()\nMore.\n#figure(placement: bottom, image({DOT}, width: 80pt, height: 60pt), caption: [Placed])\n"
    ));
    let xml = w.xml("word/document.xml");
    let anchor = xml.split("txBox=\"1\"").next().expect("a text box");
    let cy: i64 = anchor
        .rsplit("<wp:extent cx=\"")
        .next()
        .and_then(|s| s.split("cy=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("the box's height");
    assert!(
        cy > 60 * 12700,
        "the box holds the picture and its caption: {cy}"
    );
}

#[test]
fn a_picture_alone_in_a_table_cell_keeps_the_cells_top_inset() {
    let w = render(&format!(
        "{PAGE}#table(columns: 2, inset: 5pt, [Pic], image({DOT}, width: 60pt, height: 40pt))\n"
    ));
    let xml = w.xml("word/document.xml");
    let picture = xml.split("<w:drawing>").next().expect("a picture");
    let para = picture.rsplit("<w:p>").next().expect("its paragraph");
    let before: i64 = para
        .split("w:before=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert!(
        before >= 60,
        "the picture sits the inset below the row's top: {para}"
    );
}

#[test]
fn a_floated_figure_of_drawn_shapes_keeps_its_caption_at_the_caption() {
    let w = render(&format!(
        "{PAGE}Text.\n#pagebreak()\nMore.\n#figure(placement: bottom, rect(width: 80pt, height: 60pt), caption: [Placed])\n"
    ));
    let xml = w.xml("word/document.xml");
    let anchor = xml.split("txBox=\"1\"").next().expect("a text box");
    let cy: i64 = anchor
        .rsplit("<wp:extent cx=\"")
        .next()
        .and_then(|s| s.split("cy=\"").nth(1))
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("the box's height");
    assert!(
        cy < 40 * 12700,
        "the rectangle is drawn apart, so the box holds the caption alone: {cy}"
    );
}

#[test]
fn a_blank_on_a_line_word_may_wrap_is_underlined_spaces_with_no_spacing() {
    let w = render(&format!(
        "{PAGE}#lorem(12) #box(width: 2cm, stroke: (bottom: 0.5pt))[] #lorem(30)\n"
    ));
    let doc = w.xml("word/document.xml");
    let blank = doc
        .split("<w:r>")
        .find(|r| r.contains("<w:u w:val=\"single\"/>"))
        .expect("an underlined run");
    assert!(blank.contains("\u{a0}\u{a0}\u{a0}"), "{blank}");
    assert!(!blank.contains("<w:spacing"), "{blank}");
}

#[test]
fn a_nested_marker_typst_draws_no_glyph_for_hangs_no_further_than_the_outer_one() {
    let w = render(&format!(
        "{PAGE}#set list(marker: ([•], [\u{E000}]))\n- outer\n  - inner\n"
    ));
    let numbering = w.xml("word/numbering.xml");
    let levels: Vec<(i32, i32)> = numbering
        .split("<w:ind ")
        .skip(1)
        .map(|s| {
            let num = |k: &str| -> i32 {
                s.split(&format!("{k}=\""))
                    .nth(1)
                    .map_or(0, |v| v.split('"').next().unwrap().parse().unwrap())
            };
            (num("w:left"), num("w:hanging"))
        })
        .collect();
    assert!(levels.len() >= 2, "{numbering}");
    let (left, hanging) = levels[levels.len() - 1];
    assert!(
        hanging <= left,
        "the marker stays inside the margin: {numbering}"
    );
    assert_eq!(hanging, levels[levels.len() - 2].1, "{numbering}");
}

#[test]
fn a_footnote_number_and_its_gap_take_the_notes_text_size() {
    let w = render(&format!(
        "{PAGE}#show footnote.entry: set text(size: 7pt)\nText.#footnote[The note.]\n"
    ));
    let notes = w.xml("word/footnotes.xml");
    let note = &notes[notes
        .find("<w:footnoteRef/>")
        .expect("a note")
        .saturating_sub(300)..];
    let mark = &note[..note.find("<w:footnoteRef/>").unwrap()];
    let mark = &mark[mark.rfind("<w:r>").expect("the mark's run")..];
    assert!(mark.contains("<w:sz w:val=\"14\"/>"), "{notes}");
}

#[test]
fn a_content_sized_cell_whose_text_wraps_may_wrap_in_word() {
    let w = render(&format!(
        "{PAGE}#grid(columns: (auto, auto), [Name], [#lorem(40)])\n"
    ));
    let doc = w.xml("word/document.xml");
    assert_eq!(doc.matches("<w:noWrap/>").count(), 1, "{doc}");
}

#[test]
fn a_box_typst_wraps_keeps_its_spaces_breakable() {
    let w = render(&format!(
        "{PAGE}#box(width: 100%)[#lorem(40)]\n\nKeep #box[New York] whole.\n"
    ));
    let doc = w.xml("word/document.xml");
    assert!(doc.contains("Lorem ipsum dolor"), "{doc}");
    assert!(doc.contains("New\u{a0}York"), "{doc}");
}

#[test]
fn a_content_sized_column_takes_its_room_from_its_cells_margins_and_keeps_typsts_width() {
    let w = render(&format!(
        "{PAGE}#table(columns: 4, inset: 5pt, [x], [y], [z], [w], [10], [11], [12], [13])\n"
    ));
    let xml = w.xml("word/document.xml");
    let side = |tag: &str| -> Vec<i32> {
        xml.split("<w:tcMar>")
            .skip(1)
            .filter_map(|s| s.split(&format!("<w:{tag} w:w=\"")).nth(1))
            .map(|s| s.split('"').next().unwrap().parse().unwrap())
            .collect()
    };
    let rights = side("right");
    assert!(side("left").iter().all(|&l| l == 100), "{xml}");
    assert!(rights.iter().all(|&r| r < 100), "{rights:?}");
}

#[test]
fn a_placed_padded_box_keeps_its_inset_and_starts_where_its_fill_does() {
    let doc = |body: &str| {
        render(&format!(
            "#set page(width: 400pt, height: 400pt, margin: 30pt)\n\
             #place(top + left, dx: 20pt, dy: 40pt, {body})\n"
        ))
        .xml("word/document.xml")
    };
    let inset = doc("box(width: 80pt, fill: yellow, inset: 6pt)[Plain line]");
    let left = &inset[inset
        .find("<w:left w:val=\"single\"")
        .expect("a left border")..];
    assert!(
        left.starts_with("<w:left w:val=\"single\" w:sz=\"2\" w:space=\"6\""),
        "{left}"
    );
    let tall = doc(
        "box(width: 60pt, height: 60pt, fill: aqua, align(center + horizon, text(size: 30pt)[A]))",
    );
    let at = tall
        .find("<wp:positionV relativeFrom=\"page\"><wp:posOffset>")
        .unwrap()
        + 48;
    let y: f64 = tall[at..at + tall[at..].find('<').unwrap()]
        .parse()
        .unwrap();
    assert!((y / 12700.0 - 70.0).abs() < 1.0, "{}", y / 12700.0);
}

#[test]
fn a_centred_badge_leaves_its_line_room_to_stay_whole() {
    let w = render(&format!(
        "{PAGE}#align(center, block(fill: navy, inset: 8pt, radius: 6pt, text(white)[Centred badge]))\n"
    ));
    let doc = w.xml("word/document.xml");
    let at = doc.find("<w:ind w:left=\"").expect("an indent") + 15;
    let left: f64 = doc[at..at + doc[at..].find('"').unwrap()].parse().unwrap();
    let ink = 240.0 - 2.0 * left / 20.0;
    assert!(ink > 74.0, "{ink}");
}

#[test]
fn a_picture_clipped_to_rounded_corners_keeps_them() {
    let w = render(&format!(
        "{PAGE}#box(clip: true, radius: 10pt, image({DOT}, width: 80pt, height: 40pt))\n#image({DOT}, width: 80pt, height: 40pt)\n"
    ));
    let xml = w.xml("word/document.xml");
    let pictures: Vec<&str> = xml.split("<pic:spPr>").skip(1).collect();
    assert_eq!(pictures.len(), 2, "{xml}");
    assert!(
        pictures[0].contains("prst=\"roundRect\"") && pictures[0].contains("fmla=\"val 25000\""),
        "a 10 pt radius on a 40 pt side: {}",
        pictures[0]
    );
    assert!(pictures[1].contains("prst=\"rect\""), "{}", pictures[1]);
}

#[test]
fn dashed_table_strokes_and_a_dotted_block_edge_keep_their_dashes() {
    let w = render(&format!(
        "{PAGE}#table(columns: 2, stroke: (thickness: 1pt, dash: \"dashed\"), [A], [B])\n#block(stroke: (top: (dash: \"dotted\", thickness: 1pt)), inset: 6pt)[Dotted top.]\n"
    ));
    let xml = w.xml("word/document.xml");
    let cells = xml.split("<w:tcBorders>").nth(1).expect("cell borders");
    assert!(cells.contains("<w:top w:val=\"dashed\""), "{cells}");
    let block = xml.split("Dotted top.").next().expect("the block");
    let block = &block[block.rfind("<w:p>").expect("its paragraph")..];
    assert!(block.contains("<w:top w:val=\"dotted\""), "{block}");
    assert!(
        !block.contains("<w:drawing>"),
        "the edge is a border, not a picture: {block}"
    );
}

#[test]
fn a_placed_centred_box_keeps_its_left_edge() {
    let w = render(&format!(
        "{PAGE}Text.\n#place(bottom + center, rect(width: 80pt, height: 20pt, fill: aqua)[Note])\n"
    ));
    let xml = w.xml("word/document.xml");
    let note = xml.split(">Note<").next().expect("the note");
    let para = &note[note.rfind("<w:p>").expect("its paragraph")..];
    let left: i64 = para
        .split("<w:ind w:left=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .and_then(|s| s.parse().ok())
        .expect("a left indent");
    assert!(
        (1650..=1750).contains(&left),
        "the box's left side sits 80 pt in, its text 5 pt further: {para}"
    );
}

#[test]
fn a_fill_in_line_after_a_line_break_stays_on_the_line_after_it() {
    let w = render(&format!("{PAGE}Signature:\\ #box(line(length: 5cm)) end"));
    let document = w.xml("word/document.xml");
    let br = document.find("<w:br/>").expect("the line break");
    let blank = document
        .find(r#"<w:u w:val="single"/></w:rPr><w:tab/>"#)
        .expect("the blank");
    assert!(br < blank, "{document}");
}

#[test]
fn a_heading_that_prints_only_math_keeps_its_style() {
    let w = render(&format!("{PAGE}= $E = m c^2$\nBody."));
    let styles: Vec<_> = w.body().into_iter().map(|p| p.style).collect();
    assert_eq!(styles[0].as_deref(), Some("Heading1"), "{styles:?}");
}

#[test]
fn a_list_item_split_at_a_tall_line_keeps_one_number() {
    let w = render(&format!(
        "{PAGE}+ First \\ #box(rect(width: 10pt, height: 60pt)) more\n+ Second\n"
    ));
    let document = w.xml("word/document.xml");
    assert_eq!(document.matches("<w:numPr>").count(), 2, "{document}");
}

#[test]
fn a_paragraph_after_a_table_that_fills_its_column_takes_no_column_break() {
    let w = render(&format!(
        "{PAGE}#columns(2)[A short one.\n\n#table(columns: 1, ..range(12).map(i => [r#i]))\n\nB in the second.]"
    ));
    let document = w.xml("word/document.xml");
    assert!(!document.contains(r#"w:type="column""#), "{document}");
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
    let gifs: Vec<&Vec<u8>> = w
        .parts
        .iter()
        .filter(|(name, _)| name.starts_with("word/media/") && name.ends_with(".gif"))
        .map(|(_, b)| b)
        .collect();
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

const HINTED: &str =
    "#let hints = qm.hints\n#set page(width: 300pt, height: 300pt, margin: 30pt)\n";

#[test]
fn a_list_level_names_the_face_its_number_is_printed_in() {
    let w = render(&format!(
        "{HINTED}#set text(size: 9pt)\n\
         #hints.list(((format: \"decimal\", suffix: \" \", underline: true),))[\n\
         #hints.label(1)[#underline[1]#h(4pt)]Hinted.\n]\n\n+ Counted.\n"
    ));
    assert_eq!(w.texts(), ["Hinted.", "Counted."]);
    let numbering = w.xml("word/numbering.xml");
    let doc = roxmltree::Document::parse(&numbering).expect("well-formed");
    let levels: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("lvl"))
        .collect();
    assert!(levels.len() >= 2, "{numbering}");
    for l in &levels {
        let run = l.children().find(|c| c.has_tag_name("rPr"));
        assert_eq!(
            run.and_then(|r| val(r, "sz")).as_deref(),
            Some("18"),
            "{numbering}"
        );
        assert!(run.is_some_and(|r| r.children().any(|c| c.has_tag_name("rFonts"))));
    }
    assert!(
        numbering.contains("<w:u w:val=\"words\"/>"),
        "the space a level's text ends with is not underlined: {numbering}"
    );
}

#[test]
fn a_label_a_twip_off_its_levels_indent_takes_its_own() {
    let w = render(&format!(
        "{HINTED}#hints.list(((format: \"decimal\", suffix: \". \"), \
         (format: \"lower-letter\", suffix: \". \")))[\n\
         #hints.label(1)[1.#h(4pt)]Top.\n\n\
         #h(20pt)#hints.label(2)[a.#h(4pt)]First.\n\n\
         #h(20.5pt)#hints.label(2)[b.#h(4pt)]Second.\n]\n"
    ));
    assert_eq!(w.texts(), ["Top.", "First.", "Second."]);
    assert_eq!(w.par("First.").ind_first, None);
    assert_eq!(w.par("Second.").ind_first, Some(410));
}

/// The `w:header` and `w:footer` distances of the first section, in twips.
fn chrome_distances(w: &word::Word) -> (i64, i64) {
    let xml = w.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("well-formed");
    let margins = doc
        .descendants()
        .find(|n| n.has_tag_name("pgMar"))
        .expect("page margins");
    let at = |name: &str| attr(margins, name).and_then(|v| v.parse().ok()).unwrap();
    (at("header"), at("footer"))
}

#[test]
fn header_and_footer_lines_are_paragraphs_where_typst_sets_them() {
    let page = |ascent: &str| {
        render(&format!(
            "#set page(width: 300pt, height: 200pt, margin: (x: 40pt, y: 60pt), \
             header-ascent: {ascent}, footer-descent: {ascent}, footer: align(center)[Foot], \
             header: context if counter(page).get().first() > 1 {{ \
             align(right, counter(page).display()) }})\nOne.\n#pagebreak()\nTwo.\n"
        ))
    };
    let w = page("4pt");
    let section = &w.sections()[0];
    assert!(section.title_page);
    let part = |refs: &[(String, String)], kind: &str| {
        let name = &refs.iter().find(|(k, _)| k == kind).expect("a part").1;
        w.part_paragraphs(name)
    };
    let header = part(&section.headers, "default");
    assert_eq!(header.len(), 1, "{header:?}");
    assert_eq!(header[0].fields, strings(&["PAGE"]));
    assert_eq!(header[0].jc.as_deref(), Some("right"));
    assert!(header[0].drawings.is_empty(), "{header:?}");
    let first = part(&section.headers, "first");
    assert!(
        first
            .iter()
            .all(|p| p.text.is_empty() && p.drawings.is_empty())
    );
    let footer = part(&section.footers, "default");
    assert_eq!(word::texts(&footer), ["Foot"]);
    assert!(footer[0].drawings.is_empty(), "{footer:?}");

    let (near, far) = (chrome_distances(&w), chrome_distances(&page("14pt")));
    assert_eq!(near.0 - far.0, 200, "the header's line is 10pt higher");
    assert_eq!(near.1 - far.1, 200, "the footer's line is 10pt lower");

    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 60pt, \
         header: [#place(top + left)[Left]#place(top + right, dy: 4pt)[Right]])\nOne.\n",
    );
    let header = w.part_paragraphs(&w.sections()[0].headers[0].1);
    let boxes: Vec<&str> = header
        .iter()
        .flat_map(|p| p.drawings.iter().map(|d| d.text.as_str()))
        .collect();
    assert_eq!(
        boxes,
        ["Left", "Right"],
        "lines that overlap stay text boxes"
    );

    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 60pt, \
         header: block(width: 50%, align(center)[Half]), \
         footer: pad(left: 20pt, block(width: 100pt)[A line that wraps in its block]))\nOne.\n",
    );
    let section = &w.sections()[0];
    let header = w.part_paragraphs(&section.headers[0].1);
    let half = header
        .iter()
        .find(|p| p.text == "Half")
        .expect("a paragraph");
    assert_eq!(half.jc.as_deref(), Some("center"));
    assert_eq!(half.ind_right, Some(1800), "centred in the block's half");
    let footer = w.part_paragraphs(&section.footers[0].1);
    let wrapped = footer
        .iter()
        .find(|p| !p.text.is_empty())
        .expect("a paragraph");
    assert_eq!(
        (wrapped.ind_left, wrapped.ind_right),
        (Some(400), Some(1200)),
        "it wraps where its block ends: {wrapped:?}"
    );

    let w = render(
        "#set page(width: 300pt, height: 200pt, margin: 60pt, \
         header: align(center)[Off#h(40pt)])\nOne.\n",
    );
    let header = w.part_paragraphs(&w.sections()[0].headers[0].1);
    assert!(
        header
            .iter()
            .any(|p| p.drawings.iter().any(|d| d.text == "Off")),
        "a line centred off the middle of its block stays a text box: {header:?}"
    );
}

#[test]
fn a_placed_box_that_starts_in_the_top_margin_is_anchored_to_the_page() {
    let w = render(&format!(
        "{PAGE}#place(dy: -20pt)[Letterhead]\n#place(dy: 20pt)[Aside]\nBody.\n"
    ));
    let from = |text: &str| {
        w.body_drawings()
            .into_iter()
            .find(|(_, d)| d.text == text)
            .and_then(|(_, d)| d.y)
            .unwrap_or_else(|| panic!("no drawing {text:?}"))
            .0
    };
    assert_eq!(from("Letterhead"), "page");
    assert_eq!(from("Aside"), "paragraph");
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
fn a_content_sized_column_takes_room_from_a_neighbour_set_to_its_far_side() {
    let columns = |right: &str| {
        grid_columns(&render(&format!(
            "{PAGE}#grid(columns: (auto, 1fr), [1st Ind, 123 OG], {right})\n"
        )))
    };
    let (start, end, full) = (
        columns("[21 Dec]"),
        columns("align(right)[21 Dec]"),
        columns("lorem(20)"),
    );
    assert_eq!(start, end);
    assert!(end[0] > full[0], "{end:?} {full:?}");
}
