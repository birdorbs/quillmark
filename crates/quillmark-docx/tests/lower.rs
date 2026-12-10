//! Lowering from layout values built here: what each node becomes in Word,
//! and what the export says it left out.

use std::collections::HashSet;

use quillmark_docx::layout::{
    BracketHint, Child, FontFace, HintLevel, Item, ItemKind, ItemRef, LayoutDoc, Line, LineEnd,
    Node, NodeKind, NumberFormat, Page, PageSetup, ParStyle, Rect, Rgb, Sides, TextRun, VAlign,
};
use quillmark_docx::lower::{Options, StyledFaces, lower, lower_with};
use quillmark_docx::model::{Block, Inline, Line as WordLine, Paragraph, RunContent, Twips};

fn page() -> Page {
    Page {
        size: [612.0, 792.0],
        setup: PageSetup {
            margins: Sides {
                top: 72.0,
                right: 72.0,
                bottom: 72.0,
                left: 72.0,
            },
            columns: 1,
            gutter: 0.0,
            flipped: false,
            header_ascent: 21.6,
            footer_descent: 21.6,
        },
        number: 1,
        number_text: Some("1".into()),
        fill: Rgb(255, 255, 255),
        items: Vec::new(),
    }
}

/// A document of one paragraph whose lines hold `lines`, in `family`.
fn paragraph(family: &str, lines: &[(&str, LineEnd)]) -> LayoutDoc {
    let mut doc = LayoutDoc::default();
    doc.fonts.push(FontFace {
        family: family.into(),
        bold: false,
        italic: false,
        monospace: false,
        small_caps: false,
        data: None,
    });
    doc.pages.push(page());
    let par = 1;
    doc.nodes.push(Node::new(
        Some(0),
        NodeKind::Par {
            justify: false,
            first_line: 0.0,
            hanging: 0.0,
            style: None,
            left: None,
        },
    ));
    doc.nodes[0].children.push(Child::Node(par));
    for (i, (text, end)) in lines.iter().enumerate() {
        let baseline = 100.0 + 14.0 * i as f64;
        let r = ItemRef {
            page: 0,
            index: i as u32,
        };
        doc.pages[0].items.push(Item {
            node: par,
            kind: ItemKind::Text(TextRun {
                origin: [72.0, baseline],
                text: text.to_string(),
                font: 0,
                size: 12.0,
                fill: Rgb(0, 0, 0),
                width: 6.0 * text.len() as f64,
                natural: 6.0 * text.len() as f64,
                tracking: None,
                justified: false,
                lang: None,
                rtl: false,
                ink_top: None,
            }),
        });
        doc.nodes[par].children.push(Child::Item(r));
        doc.nodes[par].lines.push(Line {
            page: 0,
            baseline,
            x0: 72.0,
            x1: 72.0 + 6.0 * text.len() as f64,
            items: vec![r],
            end: *end,
            rtl: false,
        });
    }
    doc
}

fn texts(blocks: &[Block], last: &Paragraph) -> Vec<String> {
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .chain(std::iter::once(last))
        .map(|p| {
            p.content
                .iter()
                .flat_map(|i| match i {
                    Inline::Run(r) => r.content.clone(),
                    _ => Vec::new(),
                })
                .map(|c| match c {
                    RunContent::Text(t) => t,
                    RunContent::Break(_) => "\n".into(),
                    RunContent::Tab => "\t".into(),
                    _ => String::new(),
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_paragraphs_lines_join_into_one_run_and_only_a_forced_end_breaks() {
    let doc = paragraph(
        "TeX Gyre Termes",
        &[
            ("A wrapped ", LineEnd::Soft),
            ("hyphen\u{ad}", LineEnd::Hyphenated),
            ("ated line", LineEnd::Forced),
            ("after", LineEnd::Last),
        ],
    );
    let (word, notices) = lower(&doc);
    let body = &word.sections[0].body;
    assert_eq!(
        texts(&body.blocks, &body.last),
        ["A wrapped hyphenated line\nafter"]
    );
    assert_eq!(word.fonts.len(), 1);
    assert_eq!(word.fonts[0].name, "Times New Roman");
    assert!(notices.is_empty(), "{notices:?}");
    let spacing = body.last.props.spacing.expect("spacing");
    assert_eq!(
        spacing.line,
        Some(quillmark_docx::model::Line::Exact(280)),
        "the measured stride"
    );
}

#[test]
fn a_size_between_half_points_is_made_up_by_the_character_scale() {
    let mut doc = paragraph("Quill Sans", &[("text", LineEnd::Last)]);
    let run = |doc: &LayoutDoc| {
        let (word, _) = lower(doc);
        match &word.sections[0].body.last.content[0] {
            Inline::Run(r) => (r.props.size, r.props.scale),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(run(&doc), (Some(24), None));
    if let ItemKind::Text(t) = &mut doc.pages[0].items[0].kind {
        t.size = 7.875;
    }
    assert_eq!(run(&doc), (Some(16), Some(98)));
    let options = Options {
        size_scale: false,
        ..Options::DEFAULT
    };
    let (word, _) = lower_with(&doc, options);
    match &word.sections[0].body.last.content[0] {
        Inline::Run(r) => assert_eq!((r.props.size, r.props.scale), (Some(16), None)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn word_hyphenates_only_the_paragraphs_typst_does() {
    let ragged = paragraph(
        "TeX Gyre Termes",
        &[("A wrapped ", LineEnd::Soft), ("line", LineEnd::Last)],
    );
    let (word, _) = lower(&ragged);
    assert!(!word.settings.auto_hyphenation);
    assert_eq!(word.sections[0].body.last.props.suppress_auto_hyphens, None);

    let mut justified = ragged.clone();
    if let NodeKind::Par { justify, .. } = &mut justified.nodes[1].kind {
        *justify = true;
    }
    let hyphenated = paragraph(
        "TeX Gyre Termes",
        &[
            ("hyphen\u{ad}", LineEnd::Hyphenated),
            ("ated", LineEnd::Last),
        ],
    );
    for doc in [&justified, &hyphenated] {
        let (word, _) = lower(doc);
        assert!(word.settings.auto_hyphenation);
        assert_eq!(word.styles.default_par.suppress_auto_hyphens, Some(true));
        assert_eq!(
            word.sections[0].body.last.props.suppress_auto_hyphens,
            Some(false)
        );
    }
}

/// `paragraph` with its lines set as one line: each run starts at its x,
/// 6pt to a character at 12pt.
fn one_line(runs: &[(&str, f64)]) -> LayoutDoc {
    let ends: Vec<(&str, LineEnd)> = runs.iter().map(|(t, _)| (*t, LineEnd::Last)).collect();
    let mut doc = paragraph("TeX Gyre Termes", &ends);
    for (i, (_, x)) in runs.iter().enumerate() {
        if let ItemKind::Text(t) = &mut doc.pages[0].items[i].kind {
            t.origin = [*x, 100.0];
        }
    }
    let line = Line {
        baseline: 100.0,
        x0: runs[0].1,
        items: doc.nodes[1]
            .lines
            .iter()
            .flat_map(|l| l.items.clone())
            .collect(),
        ..doc.nodes[1].lines.last().expect("a line").clone()
    };
    doc.nodes[1].lines = vec![line];
    doc
}

#[test]
fn a_gap_no_glyph_sets_is_a_space_when_word_sized_and_a_tab_to_the_next_run_when_wider() {
    let runs = [
        ("Bold", 72.0),
        ("italic", 96.0 + 3.0),
        (" plain", 135.0),
        ("x", 171.0 + 0.5),
        ("Dated", 250.0),
    ];
    let (word, _) = lower(&one_line(&runs));
    let last = &word.sections[0].body.last;
    assert_eq!(texts(&[], last), ["Bold italic plainx\tDated"]);
    let stops: Vec<Twips> = last.props.tabs.iter().map(|t| t.pos).collect();
    assert_eq!(stops, [(250.0 - 72.0) as Twips * 20], "from the margin");

    let mut doc = one_line(&runs);
    doc.nodes[1].lines[0].end = LineEnd::Soft;
    let (word, _) = lower(&doc);
    let last = &word.sections[0].body.last;
    assert_eq!(
        texts(&[], last),
        ["Bold italic plainx Dated"],
        "a line Word may wrap"
    );
    assert!(last.props.tabs.is_empty());
    let widened = last.content.iter().find_map(|c| match c {
        Inline::Run(r) if r.content == [RunContent::Text(" ".into())] => r.props.spacing,
        _ => None,
    });
    assert!(widened.is_some_and(|w| w > 20 * 40), "{widened:?}");
}

#[test]
fn lines_closer_than_half_their_size_give_no_pitch() {
    let mut doc = paragraph(
        "TeX Gyre Termes",
        &[("one line ", LineEnd::Soft), ("read as two", LineEnd::Last)],
    );
    doc.nodes[1].lines[1].baseline = 96.0;
    let (word, _) = lower(&doc);
    let spacing = word.sections[0].body.last.props.spacing.expect("spacing");
    assert_eq!(
        spacing.line,
        Some(quillmark_docx::model::Line::Exact(288)),
        "1.2 of the size, not the stride"
    );
}

#[test]
fn a_face_without_a_word_clone_is_named_and_reported() {
    let (word, notices) = lower(&paragraph("Quill Sans", &[("text", LineEnd::Last)]));
    assert_eq!(word.fonts[0].name, "Quill Sans");
    let codes: Vec<&str> = notices.iter().map(|n| n.code.as_str()).collect();
    assert_eq!(codes, ["docx::font_not_embedded"]);
}

/// A paragraph whose four lines are set in the regular, bold, italic and
/// bold italic faces of an embeddable typeface.
fn four_faces() -> LayoutDoc {
    let mut doc = paragraph(
        "Quill Sans",
        &[
            ("plain ", LineEnd::Soft),
            ("bold ", LineEnd::Soft),
            ("italic ", LineEnd::Soft),
            ("both", LineEnd::Last),
        ],
    );
    let data = include_bytes!("../../backends/typst/src/fonts/Roboto.ttf").to_vec();
    doc.fonts[0].data = Some(data);
    for (bold, italic) in [(true, false), (false, true), (true, true)] {
        let face = FontFace {
            bold,
            italic,
            ..doc.fonts[0].clone()
        };
        doc.fonts.push(face);
    }
    for (i, item) in doc.pages[0].items.iter_mut().enumerate() {
        if let ItemKind::Text(t) = &mut item.kind {
            t.font = i;
        }
    }
    doc
}

/// Each run's font and its bold and italic marks.
fn faces(word: &quillmark_docx::model::Document) -> Vec<(String, Option<bool>, Option<bool>)> {
    word.sections[0]
        .body
        .last
        .content
        .iter()
        .filter_map(|i| match i {
            Inline::Run(r) => Some((r.props.font.clone()?, r.props.bold, r.props.italic)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_embedded_styled_face_is_a_family_of_its_own_whose_runs_keep_their_marks() {
    let (word, _) = lower(&four_faces());
    let s = |n: &str| n.to_string();
    assert_eq!(
        faces(&word),
        [
            (s("Quill Sans"), None, None),
            (s("Quill Sans Bold"), Some(true), None),
            (s("Quill Sans Italic"), None, Some(true)),
            (s("Quill Sans Bold Italic"), Some(true), Some(true)),
        ]
    );
    for f in &word.fonts {
        let slots: Vec<bool> = f.embedded.iter().map(Option::is_some).collect();
        assert_eq!(slots, [true, false, false, false], "{}", f.name);
        assert_eq!(f.alt_name, None, "{}", f.name);
    }
}

#[test]
fn under_slots_the_styled_faces_share_their_typefaces_family() {
    let (word, _) = lower_with(
        &four_faces(),
        Options {
            styled_faces: StyledFaces::Slots,
            ..Options::DEFAULT
        },
    );
    assert!(faces(&word).iter().all(|(f, ..)| f == "Quill Sans"));
    assert_eq!(word.fonts.len(), 1);
    assert!(word.fonts[0].embedded.iter().all(Option::is_some));
}

#[test]
fn a_named_only_styled_face_keeps_its_typefaces_name() {
    let mut doc = four_faces();
    for f in &mut doc.fonts {
        f.data = None;
    }
    let (word, _) = lower(&doc);
    assert!(faces(&word).iter().all(|(f, ..)| f == "Quill Sans"));
}

#[test]
fn ink_no_node_places_is_counted_as_dropped_on_its_page() {
    let mut doc = paragraph("TeX Gyre Termes", &[("kept", LineEnd::Last)]);
    let stray = Node::new(Some(0), NodeKind::Strong);
    doc.nodes.push(stray);
    let id = doc.nodes.len() - 1;
    doc.nodes[0].children.push(Child::Node(id));
    doc.pages[0].items.push(Item {
        node: id,
        kind: ItemKind::Text(TextRun {
            origin: [72.0, 300.0],
            text: "lost".into(),
            font: 0,
            size: 12.0,
            fill: Rgb(0, 0, 0),
            width: 24.0,
            natural: 24.0,
            tracking: None,
            justified: false,
            lang: None,
            rtl: false,
            ink_top: None,
        }),
    });
    doc.nodes[id]
        .children
        .push(Child::Item(ItemRef { page: 0, index: 1 }));
    let (_, notices) = lower(&doc);
    let codes: Vec<&str> = notices.iter().map(|n| n.code.as_str()).collect();
    assert_eq!(codes, ["docx::ink_dropped"]);
    assert_eq!(
        (notices[0].count, notices[0].pages.as_slice()),
        (1, &[1][..])
    );
}

#[test]
fn text_no_element_tags_is_a_paragraph_per_line_and_reported() {
    let mut doc = paragraph(
        "TeX Gyre Termes",
        &[
            ("Two lines ", LineEnd::Soft),
            ("of loose text", LineEnd::Last),
        ],
    );
    doc.nodes[1].kind = NodeKind::Unstructured;
    let (word, notices) = lower(&doc);
    let body = &word.sections[0].body;
    assert_eq!(
        texts(&body.blocks, &body.last),
        ["Two lines ", "of loose text"]
    );
    let codes: Vec<&str> = notices.iter().map(|n| n.code.as_str()).collect();
    assert_eq!(codes, ["docx::unstructured_text"]);
}

/// A one-line paragraph of `text` under `parent`, on the first page with its
/// baseline at `baseline`.
fn line_under(doc: &mut LayoutDoc, parent: usize, text: &str, baseline: f64) -> usize {
    let par = push_node(
        doc,
        parent,
        NodeKind::Par {
            justify: false,
            first_line: 0.0,
            hanging: 0.0,
            style: None,
            left: None,
        },
    );
    let r = ItemRef {
        page: 0,
        index: doc.pages[0].items.len() as u32,
    };
    let width = 6.0 * text.len() as f64;
    doc.pages[0].items.push(Item {
        node: par,
        kind: ItemKind::Text(TextRun {
            origin: [72.0, baseline],
            text: text.into(),
            font: 0,
            size: 12.0,
            fill: Rgb(0, 0, 0),
            width,
            natural: width,
            tracking: None,
            justified: false,
            lang: None,
            rtl: false,
            ink_top: None,
        }),
    });
    doc.nodes[par].children.push(Child::Item(r));
    doc.nodes[par].lines.push(Line {
        page: 0,
        baseline,
        x0: 72.0,
        x1: 72.0 + width,
        items: vec![r],
        end: LineEnd::Last,
        rtl: false,
    });
    par
}

fn push_node(doc: &mut LayoutDoc, parent: usize, kind: NodeKind) -> usize {
    doc.nodes.push(Node::new(Some(parent), kind));
    let id = doc.nodes.len() - 1;
    doc.nodes[parent].children.push(Child::Node(id));
    id
}

#[test]
fn a_contents_entry_is_spaced_from_the_entry_before_it_past_what_sits_between() {
    let mut doc = paragraph("TeX Gyre Termes", &[("Before", LineEnd::Last)]);
    let toc = push_node(&mut doc, 0, NodeKind::Toc { depth: None });
    let a = push_node(&mut doc, toc, NodeKind::TocEntry { level: 1 });
    line_under(&mut doc, a, "Alpha", 130.0);
    line_under(&mut doc, toc, "Between", 150.0);
    let b = push_node(&mut doc, toc, NodeKind::TocEntry { level: 1 });
    line_under(&mut doc, b, "Beta", 170.0);
    let (word, _) = lower(&doc);
    let body = &word.sections[0].body;
    let Some(Block::Toc(contents)) = body.blocks.get(1) else {
        panic!("contents second: {:?}", body.blocks);
    };
    let entries: Vec<String> = contents
        .entries
        .iter()
        .map(|p| texts(&[], p).remove(0))
        .collect();
    assert_eq!(entries, ["Alpha", "Beta"]);
    let before = |p: &Paragraph| p.props.spacing.and_then(|s| s.before);
    assert_eq!(
        before(&contents.entries[1]),
        Some(((170.0 - 130.0 - 14.4) * 20.0f64).round() as Twips),
        "from Alpha, which Word sets it after"
    );
    assert_eq!(texts(&[], &body.last), ["Between"]);
    assert_eq!(
        before(&body.last),
        Some(0),
        "Word sets it after Beta, which is below it"
    );
}

#[test]
fn the_floats_at_the_top_and_the_space_below_them_span_the_columns() {
    let mut doc = paragraph("TeX Gyre Termes", &[]);
    doc.pages[0].setup.columns = 2;
    doc.pages[0].setup.gutter = 12.0;
    for (text, top, baseline) in [("Venue", 60.0, 70.0), ("Title", 72.0, 100.0)] {
        let float = push_node(
            &mut doc,
            0,
            NodeKind::Place {
                float: true,
                valign: Some(VAlign::Top),
                page_wide: true,
            },
        );
        doc.nodes[float].frames.push((
            0,
            Rect {
                x0: 72.0,
                y0: top,
                x1: 540.0,
                y1: baseline + 4.0,
            },
        ));
        line_under(&mut doc, float, text, baseline);
    }
    line_under(&mut doc, 0, "Left", 150.0);
    let (word, _) = lower(&doc);
    let [spanning, columns] = &word.sections[..] else {
        panic!("a section each side of the break: {:?}", word.sections);
    };
    assert!(spanning.props.columns.is_none() && columns.props.columns.is_some());
    let spacing = |p: &Paragraph| p.props.spacing.unwrap_or_default();
    let first = match columns.body.blocks.first() {
        Some(Block::Paragraph(p)) => p,
        _ => &columns.body.last,
    };
    assert_eq!(texts(&[], first), ["Left"]);
    assert_eq!(
        spacing(first).before,
        Some(0),
        "Word sets space before in the first column alone"
    );
    assert_eq!(
        texts(&spanning.body.blocks, &spanning.body.last),
        ["Venue", "Title"],
        "every float at the top spans the columns"
    );
    assert_eq!(
        spacing(&spanning.body.last).after,
        Some(((150.0 - 100.0 - 14.4) * 20.0f64).round() as Twips),
        "the paragraph that holds the break carries the gap above both columns"
    );
}

#[test]
fn an_empty_layout_lowers_without_panicking() {
    let (document, _) = lower(&LayoutDoc::default());
    assert!(document.sections.iter().all(|s| s.body.blocks.is_empty()));
    assert!(!quillmark_docx::write_docx(&document).is_empty());
}

#[test]
fn styles_take_distinct_ids_and_names_past_words_own_and_each_other() {
    let mut doc = paragraph("TeX Gyre Termes", &[("Body", LineEnd::Last)]);
    let heading = line_under(&mut doc, 0, "Heading", 120.0);
    doc.nodes[heading].kind = NodeKind::Heading {
        level: 1,
        outlined: true,
        numbered: false,
        title: "Heading".into(),
    };
    for (i, name) in ["Normal", "heading 1", "Абв", "Где", "Role"]
        .iter()
        .enumerate()
    {
        let role = push_node(
            &mut doc,
            0,
            NodeKind::Hint(BracketHint::Role {
                name: name.to_string(),
                next: None,
            }),
        );
        line_under(&mut doc, role, name, 140.0 + 20.0 * i as f64);
    }
    for (name, format) in [
        ("Letter Paragraph", NumberFormat::Decimal),
        ("Letter-Paragraph", NumberFormat::LowerLetter),
        ("Letter Paragraph 1", NumberFormat::Decimal),
    ] {
        push_node(
            &mut doc,
            0,
            NodeKind::Hint(BracketHint::List {
                name: name.into(),
                levels: vec![HintLevel {
                    format,
                    prefix: String::new(),
                    suffix: ".".into(),
                    underline: false,
                    visible: true,
                    indent: None,
                }],
            }),
        );
    }
    let (word, _) = lower(&doc);
    let styles = &word.styles.styles;
    let ids: HashSet<String> = styles.iter().map(|s| s.id.to_lowercase()).collect();
    let names: HashSet<String> = styles.iter().map(|s| s.name.to_lowercase()).collect();
    assert_eq!(ids.len(), styles.len(), "{styles:#?}");
    assert_eq!(names.len(), styles.len(), "{styles:#?}");
    let level_styles: HashSet<&str> = word
        .numbering
        .abstracts
        .iter()
        .map(|a| a.levels[0].style.as_deref().unwrap())
        .collect();
    assert_eq!(level_styles.len(), 3, "{level_styles:?}");
}

/// A grid of a fixed 12 pt row then an 8 pt gutter, the first holding a
/// 60 pt glyph whose line box is `pitch` tall and whose ink reaches `ink_top`
/// above its baseline, and the next row a 12 pt line.
fn tall_glyph(pitch: f64, ink_top: Option<f64>) -> (Vec<Paragraph>, f64) {
    let mut doc = paragraph("TeX Gyre Termes", &[("Before", LineEnd::Last)]);
    let table = push_node(
        &mut doc,
        0,
        NodeKind::Table {
            columns: vec![72.0, 300.0],
            content_sized: vec![false],
            rows: vec![(0, 90.0), (0, 110.0)],
            fixed_rows: vec![Some(12.0), None],
            header_rows: 0,
            grid: true,
        },
    );
    doc.nodes[table].frames.push((
        0,
        Rect {
            x0: 72.0,
            y0: 40.0,
            x1: 300.0,
            y1: 130.0,
        },
    ));
    let cell = |row| NodeKind::Cell {
        col: 0,
        row,
        colspan: 1,
        rowspan: 1,
        header: false,
        breakable: true,
        fill: None,
        inset: Sides::default(),
        borders: [None; 4],
        align: None,
        valign: None,
    };
    let baseline = 90.0 + 0.8 * pitch;
    let mark = push_node(&mut doc, table, cell(0));
    let par = line_under(&mut doc, mark, "\u{201c}", baseline);
    if let NodeKind::Par { style, .. } = &mut doc.nodes[par].kind {
        *style = Some(ParStyle {
            align: Default::default(),
            size: 12.0,
            leading: pitch / 2.0,
            spacing: 0.0,
            top_edge: pitch / 2.0,
            bottom_edge: 0.0,
            rtl: false,
        });
    }
    if let Some(ItemKind::Text(t)) = doc.pages[0].items.last_mut().map(|i| &mut i.kind) {
        t.size = 60.0;
        t.ink_top = ink_top;
    }
    let quote = push_node(&mut doc, table, cell(1));
    line_under(&mut doc, quote, "Quote", 125.0);
    let (word, _) = lower(&doc);
    let Some(Block::Table(t)) = word.sections[0].body.blocks.get(1) else {
        panic!("a table second: {:?}", word.sections[0].body.blocks);
    };
    let pars = t
        .rows
        .iter()
        .map(|r| r.cells[0].body.last.clone())
        .collect();
    (pars, baseline)
}

#[test]
fn a_glyph_taller_than_its_fixed_row_ends_its_line_at_the_row_and_drops_where_word_shows_it_whole()
{
    let line = |p: &Paragraph| p.props.spacing.and_then(|s| s.line);
    let position = |p: &Paragraph| match p.content.first() {
        Some(Inline::Run(r)) => r.props.position,
        other => panic!("a run: {other:?}"),
    };
    let half_points = |pt: f64| -(2.0 * pt).round() as i32;
    let start = 90.0;
    let room = 110.0 - start;
    let word_baseline = start + 0.8 * room;

    let (pars, baseline) = tall_glyph(72.0, None);
    assert_eq!(
        line(&pars[0]),
        Some(WordLine::Exact((room * 20.0) as Twips)),
        "the line ends where the next row starts"
    );
    assert_eq!(
        position(&pars[0]),
        Some(half_points(baseline - word_baseline)),
        "a glyph within its line box drops to Typst's baseline"
    );
    assert_eq!(line(&pars[1]), Some(WordLine::Exact(288)));
    assert_eq!(position(&pars[1]), None, "a line within its row");

    let (pars, _) = tall_glyph(40.0, Some(42.0));
    assert_eq!(
        position(&pars[0]),
        Some(half_points(start + 42.0 - word_baseline)),
        "a glyph taller than its line box drops until its ink clears the line's top"
    );
}
