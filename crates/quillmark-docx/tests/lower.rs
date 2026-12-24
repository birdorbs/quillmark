//! Lowering from layout values built here: what each node becomes in Word,
//! and what the export says it left out.

use std::collections::HashSet;

use quillmark_docx::layout::{
    BracketHint, Child, FontFace, HintLevel, Item, ItemKind, ItemRef, LayoutDoc, Line, LineEnd,
    Node, NodeKind, NumberFormat, Page, PageSetup, Rgb, Sides, TextRun,
};
use quillmark_docx::lower::lower;
use quillmark_docx::model::{Block, Inline, Line as WordLine, Paragraph, RunContent, Twips};
use quillmark_docx::notice::Notice;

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
            lines_restart: false,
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
        weights: vec![400],
        monospace: false,
        small_caps: false,
        data: None,
    });
    doc.pages.push(page());
    let par = push_node(&mut doc, 0, PAR);
    for (i, (text, end)) in lines.iter().enumerate() {
        push_line(&mut doc, par, text, 100.0 + 14.0 * i as f64, *end);
    }
    doc
}

const PAR: NodeKind = NodeKind::Par {
    justify: false,
    first_line: 0.0,
    hanging: 0.0,
    style: None,
    left: None,
};

fn push_node(doc: &mut LayoutDoc, parent: usize, kind: NodeKind) -> usize {
    doc.nodes.push(Node::new(Some(parent), kind));
    let id = doc.nodes.len() - 1;
    doc.nodes[parent].children.push(Child::Node(id));
    id
}

/// Draws `text` for `node` on the first page, 6pt to a character, with its
/// baseline at `baseline`.
fn push_text(doc: &mut LayoutDoc, node: usize, text: &str, baseline: f64) -> ItemRef {
    let r = ItemRef {
        page: 0,
        index: doc.pages[0].items.len() as u32,
    };
    let width = 6.0 * text.len() as f64;
    doc.pages[0].items.push(Item {
        node,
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
            counted: Default::default(),
        }),
    });
    doc.nodes[node].children.push(Child::Item(r));
    r
}

/// [`push_text`] as a line of the paragraph `par`.
fn push_line(doc: &mut LayoutDoc, par: usize, text: &str, baseline: f64, end: LineEnd) {
    let r = push_text(doc, par, text, baseline);
    doc.nodes[par].lines.push(Line {
        page: 0,
        baseline,
        x0: 72.0,
        x1: 72.0 + 6.0 * text.len() as f64,
        items: vec![r],
        end,
        rtl: false,
    });
}

/// A one-line paragraph of `text` under `parent`.
fn line_under(doc: &mut LayoutDoc, parent: usize, text: &str, baseline: f64) -> usize {
    let par = push_node(doc, parent, PAR);
    push_line(doc, par, text, baseline, LineEnd::Last);
    par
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

fn codes(notices: &[Notice]) -> Vec<&str> {
    notices.iter().map(|n| n.code.as_str()).collect()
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
        ["A wrapped hyphen\u{ad}ated line\nafter"]
    );
    assert_eq!(word.fonts.len(), 1);
    assert_eq!(word.fonts[0].name, "Times New Roman");
    assert!(notices.is_empty(), "{notices:?}");
    let spacing = body.last.props.spacing.expect("spacing");
    assert_eq!(
        spacing.line,
        Some(WordLine::Exact(280)),
        "the measured stride"
    );
}

#[test]
fn word_hyphenates_only_where_typst_does() {
    let ragged = paragraph(
        "TeX Gyre Termes",
        &[("A wrapped ", LineEnd::Soft), ("line", LineEnd::Last)],
    );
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
    for doc in [&ragged, &justified, &hyphenated] {
        let (word, _) = lower(doc);
        assert!(!word.settings.auto_hyphenation);
        assert_eq!(word.styles.default_par.suppress_auto_hyphens, None);
        assert_eq!(word.sections[0].body.last.props.suppress_auto_hyphens, None);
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
        ["Bold italic plainx\tDated"],
        "a gap past a widened space's reach on a line Word may wrap"
    );

    let mut runs = runs;
    runs[4].1 = 171.5 + 6.0 + 12.0;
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
    assert!(
        widened.is_some_and(|w| w > 20 * 6 && w <= 20 * 12),
        "{widened:?}"
    );
}

#[test]
fn a_face_without_a_word_clone_is_named_and_reported() {
    let (word, notices) = lower(&paragraph("Quill Sans", &[("text", LineEnd::Last)]));
    assert_eq!(word.fonts[0].name, "Quill Sans");
    assert_eq!(codes(&notices), ["docx::font_not_embedded"]);
}

#[test]
fn the_weights_word_shows_as_another_are_reported_once_per_family() {
    let mut doc = paragraph("TeX Gyre Termes", &[("text", LineEnd::Last)]);
    doc.fonts[0].weights = vec![400, 500, 300];
    let bold = FontFace {
        bold: true,
        weights: vec![600],
        ..doc.fonts[0].clone()
    };
    doc.fonts.push(bold);
    let mut run = doc.pages[0].items[0].clone();
    if let ItemKind::Text(t) = &mut run.kind {
        t.font = 1;
        t.origin[0] += 100.0;
    }
    doc.pages[0].items.push(run);
    let at = ItemRef { page: 0, index: 1 };
    doc.nodes[1].children.push(Child::Item(at));
    doc.nodes[1].lines[0].items.push(at);
    let (_, notices) = lower(&doc);
    assert_eq!(codes(&notices), ["docx::font_weight_flattened"]);
    let message = &notices[0].message;
    assert!(message.contains("light and medium"), "{message}");
}

#[test]
fn ink_no_node_places_is_counted_as_dropped_on_its_page() {
    let mut doc = paragraph("TeX Gyre Termes", &[("kept", LineEnd::Last)]);
    let stray = push_node(&mut doc, 0, NodeKind::Strong);
    push_text(&mut doc, stray, "lost", 300.0);
    let (_, notices) = lower(&doc);
    assert_eq!(codes(&notices), ["docx::ink_dropped"]);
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
    assert_eq!(codes(&notices), ["docx::unstructured_text"]);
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
