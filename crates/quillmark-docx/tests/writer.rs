//! The writer's package: the parts Word requires, relationships that resolve,
//! children in schema order, and bytes that depend on the model alone.

use quillmark_docx::model::*;
use quillmark_docx::write_docx;
use zip::unzip;

mod zip;

fn run(text: &str) -> Run {
    Run {
        props: RunProps::default(),
        content: vec![RunContent::Text(text.into())],
    }
}

fn par(text: &str) -> Paragraph {
    Paragraph {
        props: ParProps::default(),
        content: vec![Inline::Run(run(text))],
    }
}

fn every_par_prop() -> ParProps {
    ParProps {
        style: Some("Body".into()),
        keep_next: Some(true),
        keep_lines: true,
        page_break_before: true,
        widow_control: Some(true),
        numbering: Some(NumRef { level: 1, num: 1 }),
        suppress_line_numbers: true,
        bottom_border: Some(Border {
            size: 4,
            color: "000000".into(),
        }),
        frame: Some(Frame {
            fill: Some("EEEEEE".into()),
            lines: Default::default(),
            top: 4,
            right: 8,
            bottom: 4,
            left: 8,
        }),
        tabs: vec![TabStop {
            kind: TabKind::Right,
            pos: 9360,
            leader: TabLeader::Dot,
        }],
        spacing: Some(Spacing {
            before: Some(240),
            after: Some(0),
            line: Some(Line::Exact(279)),
        }),
        indent: Some(Indent {
            left: Some(720),
            right: Some(0),
            first: Some(FirstLine::Hanging(360)),
        }),
        align: Some(Align::Both),
        outline_level: Some(0),
        mark: Some(RunProps {
            size: Some(24),
            ..RunProps::default()
        }),
        suppress_auto_hyphens: Some(false),
        bidi: true,
    }
}

fn every_run_prop() -> RunProps {
    RunProps {
        style: Some("Strong".into()),
        font: Some("Times New Roman".into()),
        bold: Some(true),
        italic: Some(false),
        small_caps: true,
        strike: true,
        no_proof: true,
        color: Some("FF0000".into()),
        spacing: Some(-8),
        scale: Some(96),
        kern: Some(1),
        position: Some(-3),
        size: Some(21),
        underline: Some(quillmark_docx::model::Underline::Single),
        border: Some(Border {
            size: 4,
            color: "00FF00".into(),
        }),
        shade: Some("0000FF".into()),
        vert: Some(VertAlign::Superscript),
        lang: Some("en-US".into()),
        rtl: true,
        joined: true,
    }
}

fn anchored(content: DrawingContent) -> Drawing {
    Drawing {
        placement: Placement::Anchor(Anchor {
            x: 914400,
            y: 457200,
            from: AnchorFrom::Page,
            behind_text: false,
            z: 3,
            wrap: Wrap::None,
        }),
        width: 1270000,
        height: 254000,
        content,
        descr: Some("seal".into()),
    }
}

/// One of every construct the model holds, across two sections.
fn kitchen() -> Document {
    let mut body = vec![
        Block::Paragraph(Paragraph {
            props: every_par_prop(),
            content: vec![
                Inline::BookmarkStart {
                    name: "_top".into(),
                    id: 0,
                },
                Inline::Run(Run {
                    props: every_run_prop(),
                    content: vec![
                        RunContent::Text("  spaced  ".into()),
                        RunContent::Tab,
                        RunContent::Break(BreakKind::Line),
                        RunContent::FootnoteRef(0),
                    ],
                }),
                Inline::BookmarkEnd { id: 0 },
                Inline::Hyperlink(Hyperlink {
                    target: LinkTarget::Url("https://example.com/?a=1&b=<2>".into()),
                    runs: vec![run("out")],
                }),
                Inline::Hyperlink(Hyperlink {
                    target: LinkTarget::Bookmark("_top".into()),
                    runs: vec![run("in")],
                }),
                Inline::Control(Control {
                    tag: "main.date".into(),
                    title: "Date".into(),
                    kind: ControlKind::Date,
                    content: vec![Inline::Run(run("Date"))],
                    placeholder: true,
                }),
            ],
        }),
        Block::Table(Table {
            props: TableProps {
                style: None,
                width: Some(9360),
                indent: Some(0),
                borders: Some(Borders {
                    top: Some(Border {
                        size: 4,
                        color: "808080".into(),
                    }),
                    ..Borders::default()
                }),
                fixed: true,
                cell_margins: Some(CellMargins {
                    top: 0,
                    left: 108,
                    bottom: 0,
                    right: 108,
                }),
                float: None,
            },
            grid: vec![4680, 4680],
            rows: vec![Row {
                props: RowProps {
                    cant_split: true,
                    header: true,
                    min_height: Some(300),
                },
                cells: vec![
                    Cell {
                        props: CellProps {
                            width: Some(4680),
                            span: 1,
                            merge: Some(VMerge::Restart),
                            borders: Some(Borders::default()),
                            fill: Some("D9D9D9".into()),
                            no_wrap: true,
                            margins: Some(CellMargins::default()),
                            valign: Some(VAlign::Center),
                        },
                        body: Blocks::from_paragraphs(vec![par("a")]),
                    },
                    Cell {
                        props: CellProps {
                            span: 1,
                            ..CellProps::default()
                        },
                        body: Blocks::from_paragraphs(vec![]),
                    },
                ],
            }],
        }),
        Block::Toc(Toc {
            instruction: "TOC \\o \"1-3\" \\h".into(),
            locked: true,
            entries: vec![par("Intro\t1"), par("End\t2")],
        }),
    ];
    body.push(Block::Paragraph(Paragraph {
        props: ParProps::default(),
        content: vec![
            Inline::Run(Run {
                props: RunProps::default(),
                content: vec![
                    RunContent::Drawing(anchored(DrawingContent::Picture(0))),
                    RunContent::Drawing(anchored(DrawingContent::TextBox(TextBox {
                        body: Blocks::from_paragraphs(vec![par("CUI")]),
                        wrap: true,
                    }))),
                    RunContent::Drawing(Drawing {
                        placement: Placement::Inline,
                        ..anchored(DrawingContent::Shape(Shape {
                            geometry: ShapeGeometry::Line { rising: true },
                            fill: None,
                            fill_alpha: None,
                            texture: None,
                            gradient: None,
                            stroke: Some(Stroke {
                                width: 6350,
                                color: "000000".into(),
                                alpha: None,
                            }),
                        }))
                    }),
                ],
            }),
            Inline::Field(Field {
                instruction: "PAGE".into(),
                props: RunProps::default(),
                result: vec![run("1")],
                locked: false,
            }),
        ],
    }));
    let first = Section {
        body: Blocks::from_blocks(body),
        props: SectionProps {
            header: HeaderRefs {
                default: Some(0),
                first: Some(1),
                even: None,
            },
            footer: HeaderRefs {
                default: Some(0),
                first: None,
                even: None,
            },
            title_page: true,
            line_numbers: Some(LineNumbers {
                distance: 360,
                restart: true,
                count_by: 5,
            }),
            page_numbers: Some(PageNumbers {
                format: NumFormat::LowerRoman,
                start: Some(1),
            }),
            ..SectionProps::default()
        },
    };
    let second = Section {
        body: Blocks::from_paragraphs(vec![par("landscape")]),
        props: SectionProps {
            start: SectionStart::OddPage,
            landscape: true,
            page_width: 15840,
            page_height: 12240,
            columns: Some(Columns {
                count: 2,
                space: 360,
            }),
            ..SectionProps::default()
        },
    };
    let header_with_picture = Blocks::from_paragraphs(vec![Paragraph {
        props: ParProps::default(),
        content: vec![Inline::Run(Run {
            props: RunProps::default(),
            content: vec![RunContent::Drawing(anchored(DrawingContent::Picture(0)))],
        })],
    }]);
    Document {
        sections: vec![first, second],
        headers: vec![Blocks::from_paragraphs(vec![par("h")]), header_with_picture],
        footers: vec![Blocks::from_paragraphs(vec![par("f")])],
        footnotes: vec![Footnote {
            body: Blocks::from_paragraphs(vec![Paragraph {
                props: ParProps::default(),
                content: vec![Inline::Run(Run {
                    props: RunProps::default(),
                    content: vec![RunContent::FootnoteMark, RunContent::Text("note".into())],
                })],
            }]),
        }],
        styles: Styles {
            default_run: RunProps {
                size: Some(24),
                ..RunProps::default()
            },
            default_par: ParProps {
                widow_control: Some(true),
                ..ParProps::default()
            },
            styles: vec![
                Style::paragraph("Normal", "Normal", true),
                Style {
                    based_on: Some("Normal".into()),
                    next: Some("Normal".into()),
                    quick: true,
                    par: every_par_prop(),
                    run: every_run_prop(),
                    ..Style::paragraph("Body", "Memo Body", false)
                },
            ],
        },
        numbering: Numbering {
            abstracts: vec![AbstractNum {
                id: 0,
                nsid: "0A1B2C3D".into(),
                levels: vec![Level {
                    start: 1,
                    format: NumFormat::Decimal,
                    style: Some("Body".into()),
                    suffix: LevelSuffix::Nothing,
                    text: "%1.  ".into(),
                    align: Align::Start,
                    indent: Indent {
                        left: Some(0),
                        right: None,
                        first: Some(FirstLine::Indent(0)),
                    },
                    tabs: vec![],
                    run: RunProps::default(),
                }],
            }],
            nums: vec![Num {
                id: 1,
                abstract_id: 0,
                starts: vec![(0, 1)],
            }],
        },
        fonts: vec![FontDecl {
            name: "Times New Roman".into(),
            alt_name: None,
            family: FontFamily::Roman,
            pitch_fixed: false,
            embedded: Default::default(),
        }],
        media: vec![Media {
            kind: MediaKind::Png,
            bytes: vec![0x89, b'P', b'N', b'G'],
            svg: None,
        }],
        settings: Settings::default(),
        info: Info {
            title: Some("Kitchen & sink".into()),
            language: Some("en-US".into()),
        },
    }
}

struct Package(Vec<(String, Vec<u8>)>);

impl Package {
    fn of(doc: &Document) -> Self {
        Package(unzip(&write_docx(doc)).expect("the writer's zip reads back"))
    }

    fn names(&self) -> Vec<&str> {
        self.0.iter().map(|(n, _)| n.as_str()).collect()
    }

    fn xml(&self, name: &str) -> String {
        let (_, bytes) = self
            .0
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("{name}"));
        String::from_utf8(bytes.clone()).expect("utf-8")
    }
}

fn local<'a>(n: roxmltree::Node<'a, 'a>) -> &'a str {
    n.tag_name().name()
}

/// `parent`'s element children, by local name, appear in `order`'s order.
fn in_order(parent: roxmltree::Node, order: &[&str]) {
    let names: Vec<&str> = parent
        .children()
        .filter(|c| c.is_element())
        .map(local)
        .collect();
    let ranks: Vec<usize> = names
        .iter()
        .map(|n| {
            order
                .iter()
                .position(|o| o == n)
                .unwrap_or_else(|| panic!("<{n}> is not a child of <{}>", local(parent)))
        })
        .collect();
    assert!(
        ranks.is_sorted(),
        "<{}> children out of schema order: {names:?}",
        local(parent)
    );
}

const PPR: &[&str] = &[
    "pStyle",
    "keepNext",
    "keepLines",
    "pageBreakBefore",
    "widowControl",
    "numPr",
    "suppressLineNumbers",
    "pBdr",
    "shd",
    "tabs",
    "suppressAutoHyphens",
    "bidi",
    "spacing",
    "ind",
    "jc",
    "outlineLvl",
    "rPr",
    "sectPr",
];
const RPR: &[&str] = &[
    "rStyle",
    "rFonts",
    "b",
    "bCs",
    "i",
    "iCs",
    "smallCaps",
    "strike",
    "noProof",
    "vanish",
    "color",
    "spacing",
    "w",
    "kern",
    "position",
    "sz",
    "szCs",
    "u",
    "bdr",
    "shd",
    "vertAlign",
    "rtl",
    "lang",
    "specVanish",
];
const SECTPR: &[&str] = &[
    "headerReference",
    "footerReference",
    "type",
    "pgSz",
    "pgMar",
    "lnNumType",
    "pgNumType",
    "cols",
    "titlePg",
];
const TBLPR: &[&str] = &[
    "tblStyle",
    "tblW",
    "tblInd",
    "tblBorders",
    "tblLayout",
    "tblCellMar",
];
const TCPR: &[&str] = &[
    "tcW",
    "gridSpan",
    "vMerge",
    "tcBorders",
    "shd",
    "noWrap",
    "tcMar",
    "vAlign",
];
const BORDERS: &[&str] = &["top", "left", "bottom", "right", "insideH", "insideV"];
const LVL: &[&str] = &[
    "start", "numFmt", "pStyle", "suff", "lvlText", "lvlJc", "pPr", "rPr",
];
const STYLE: &[&str] = &[
    "name",
    "basedOn",
    "next",
    "uiPriority",
    "semiHidden",
    "qFormat",
    "pPr",
    "rPr",
];
const ANCHOR: &[&str] = &[
    "simplePos",
    "positionH",
    "positionV",
    "extent",
    "effectExtent",
    "wrapNone",
    "wrapTopAndBottom",
    "wrapSquare",
    "docPr",
    "cNvGraphicFramePr",
    "graphic",
];
const SDTPR: &[&str] = &["alias", "tag", "id", "showingPlcHdr", "richText", "date"];

#[test]
fn every_property_struct_writes_its_children_in_schema_order() {
    let pkg = Package::of(&kitchen());
    for part in [
        "word/document.xml",
        "word/styles.xml",
        "word/numbering.xml",
        "word/header2.xml",
    ] {
        let text = pkg.xml(part);
        let doc = roxmltree::Document::parse(&text).expect(part);
        for node in doc.descendants().filter(|n| n.is_element()) {
            match local(node) {
                "pPr" => in_order(node, PPR),
                "rPr" => in_order(node, RPR),
                "sectPr" => in_order(node, SECTPR),
                "tblPr" => in_order(node, TBLPR),
                "tcPr" => in_order(node, TCPR),
                "tblBorders" | "tcBorders" => in_order(node, BORDERS),
                "lvl" => in_order(node, LVL),
                "style" => in_order(node, STYLE),
                "anchor" => in_order(node, ANCHOR),
                "sdtPr" => in_order(node, SDTPR),
                _ => {}
            }
        }
    }
}

#[test]
fn a_package_holds_every_part_its_relationships_and_content_types_name() {
    let pkg = Package::of(&kitchen());
    let names = pkg.names();
    assert_eq!(
        names[0], "[Content_Types].xml",
        "Word reads the content types first"
    );
    for required in [
        "_rels/.rels",
        "word/document.xml",
        "word/_rels/document.xml.rels",
        "word/styles.xml",
        "word/settings.xml",
        "word/fontTable.xml",
        "word/numbering.xml",
        "word/footnotes.xml",
        "docProps/core.xml",
    ] {
        assert!(names.contains(&required), "missing {required}");
    }

    let types = pkg.xml("[Content_Types].xml");
    let types = roxmltree::Document::parse(&types).unwrap();
    let overridden: Vec<&str> = types
        .descendants()
        .filter(|n| local(*n) == "Override")
        .map(|n| n.attribute("PartName").unwrap().trim_start_matches('/'))
        .collect();
    let defaults: Vec<&str> = types
        .descendants()
        .filter(|n| local(*n) == "Default")
        .map(|n| n.attribute("Extension").unwrap())
        .collect();
    for name in &names {
        let ext = name.rsplit('.').next().unwrap();
        assert!(
            overridden.contains(name) || defaults.contains(&ext),
            "{name} has no content type"
        );
    }
    for part in &overridden {
        assert!(names.contains(part), "content type for absent part {part}");
    }

    for (name, _) in &pkg.0 {
        let Some(rest) = name.strip_suffix(".rels") else {
            continue;
        };
        let source = rest.replace("_rels/", "");
        let base = source.rsplit_once('/').map_or("", |(d, _)| d);
        let rels = pkg.xml(name);
        let rels = roxmltree::Document::parse(&rels).unwrap();
        let mut ids = Vec::new();
        for r in rels.descendants().filter(|n| local(*n) == "Relationship") {
            ids.push(r.attribute("Id").unwrap().to_string());
            if r.attribute("TargetMode") == Some("External") {
                continue;
            }
            let target = r.attribute("Target").unwrap();
            let path = if base.is_empty() || name == "_rels/.rels" {
                target.to_string()
            } else {
                format!("{base}/{target}")
            };
            assert!(names.contains(&path.as_str()), "{name} names absent {path}");
        }
        let unique: std::collections::BTreeSet<_> = ids.iter().collect();
        assert_eq!(
            unique.len(),
            ids.len(),
            "duplicate relationship id in {name}"
        );

        let part = source;
        if let Some((_, body)) = pkg.0.iter().find(|(n, _)| *n == part) {
            let body = String::from_utf8(body.clone()).unwrap();
            let body = roxmltree::Document::parse(&body).unwrap();
            for n in body.descendants() {
                for a in n.attributes() {
                    if a.namespace()
                        == Some(
                            "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
                        )
                    {
                        assert!(
                            ids.iter().any(|i| i == a.value()),
                            "{part} names unknown {}",
                            a.value()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_section_break_rides_its_last_paragraph_and_the_last_section_closes_the_body() {
    let pkg = Package::of(&kitchen());
    let text = pkg.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&text).unwrap();
    let body = doc.descendants().find(|n| local(*n) == "body").unwrap();
    let children: Vec<_> = body.children().filter(|c| c.is_element()).collect();
    assert_eq!(local(*children.last().unwrap()), "sectPr");
    let in_par: Vec<_> = body
        .descendants()
        .filter(|n| local(*n) == "sectPr" && local(n.parent().unwrap()) == "pPr")
        .collect();
    assert_eq!(in_par.len(), 1);
    let carrier = in_par[0].parent().unwrap().parent().unwrap();
    let next = carrier
        .next_siblings()
        .skip(1)
        .find(|s| s.is_element())
        .unwrap();
    assert!(
        next.descendants().any(|n| n.text() == Some("landscape")),
        "the break closes the first section"
    );

    for tc in doc.descendants().filter(|n| local(*n) == "tc") {
        let last = tc.children().filter(|c| c.is_element()).last().unwrap();
        assert_eq!(local(last), "p", "a cell ends in a paragraph");
    }
    let ids: Vec<&str> = doc
        .descendants()
        .filter(|n| local(*n) == "docPr")
        .map(|n| n.attribute("id").unwrap())
        .collect();
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "drawing ids are unique");
}

#[test]
fn a_spanning_field_opens_in_its_first_entry_and_closes_in_its_last() {
    let pkg = Package::of(&kitchen());
    let text = pkg.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&text).unwrap();
    let chars: Vec<(String, &str)> = doc
        .descendants()
        .filter(|n| local(*n) == "fldChar")
        .map(|n| {
            let p = n.ancestors().find(|a| local(*a) == "p").unwrap();
            let text: String = p
                .descendants()
                .filter_map(|d| match local(d) {
                    "t" => d.text(),
                    "tab" if local(d.parent().unwrap()) == "r" => Some("\t"),
                    _ => None,
                })
                .collect();
            (
                text,
                n.attributes()
                    .find(|a| a.name() == "fldCharType")
                    .unwrap()
                    .value(),
            )
        })
        .collect();
    let toc: Vec<_> = chars
        .iter()
        .filter(|(t, _)| t.starts_with("Intro") || t.starts_with("End"))
        .collect();
    assert_eq!(
        toc.iter()
            .map(|(t, k)| (t.split('\t').next().unwrap(), *k))
            .collect::<Vec<_>>(),
        [("Intro", "begin"), ("Intro", "separate"), ("End", "end")]
    );
}

#[test]
fn equal_models_write_equal_bytes() {
    assert_eq!(write_docx(&kitchen()), write_docx(&kitchen()));
}

#[test]
fn an_empty_document_writes_one_paragraph_and_its_section() {
    let pkg = Package::of(&Document::default());
    let text = pkg.xml("word/document.xml");
    let doc = roxmltree::Document::parse(&text).unwrap();
    let body = doc.descendants().find(|n| local(*n) == "body").unwrap();
    let kids: Vec<&str> = body
        .children()
        .filter(|c| c.is_element())
        .map(local)
        .collect();
    assert_eq!(kids, ["p", "sectPr"]);
}

#[test]
fn a_bare_language_is_written_with_the_region_word_hyphenates_it_in() {
    let lang = |tag: &str| {
        let doc = Document {
            sections: vec![Section {
                body: Blocks::from_paragraphs(vec![Paragraph {
                    props: ParProps::default(),
                    content: vec![Inline::Run(Run {
                        props: RunProps {
                            lang: Some(tag.into()),
                            ..RunProps::default()
                        },
                        content: vec![RunContent::Text("x".into())],
                    })],
                }]),
                props: SectionProps::default(),
            }],
            ..Document::default()
        };
        let text = Package::of(&doc).xml("word/document.xml");
        let doc = roxmltree::Document::parse(&text).unwrap();
        doc.descendants()
            .find(|n| local(*n) == "lang")
            .and_then(|n| n.attributes().next())
            .map(|a| a.value().to_string())
            .unwrap()
    };
    assert_eq!(lang("en"), "en-US");
    assert_eq!(lang("de"), "de-DE");
    assert_eq!(lang("en-GB"), "en-GB");
    assert_eq!(lang("eu"), "eu");
}

#[test]
fn a_hyperlink_target_is_written_as_a_uri() {
    let link = Paragraph {
        props: ParProps::default(),
        content: vec![Inline::Hyperlink(Hyperlink {
            target: LinkTarget::Url("https://example.com/a b/\u{e9}?q=<x>&r=%zz%41#one#two".into()),
            runs: vec![run("out")],
        })],
    };
    let doc = Document {
        sections: vec![Section {
            body: Blocks::from_paragraphs(vec![link]),
            props: SectionProps::default(),
        }],
        ..Document::default()
    };
    let rels = Package::of(&doc).xml("word/_rels/document.xml.rels");
    let rels = roxmltree::Document::parse(&rels).unwrap();
    let targets: Vec<&str> = rels
        .descendants()
        .filter(|n| n.attribute("TargetMode") == Some("External"))
        .filter_map(|n| n.attribute("Target"))
        .collect();
    assert_eq!(
        targets,
        ["https://example.com/a%20b/%C3%A9?q=%3Cx%3E&r=%25zz%41#one%23two"]
    );
}

#[test]
fn a_tab_in_text_is_written_as_a_tab_and_no_text_holds_one() {
    let doc = Document {
        sections: vec![Section {
            body: Blocks::from_paragraphs(vec![par("a\tb \t\tc")]),
            props: SectionProps::default(),
        }],
        ..Document::default()
    };
    let text = Package::of(&doc).xml("word/document.xml");
    let xml = roxmltree::Document::parse(&text).unwrap();
    let r = xml.descendants().find(|n| local(*n) == "r").unwrap();
    let content: Vec<String> = r
        .children()
        .filter(|c| c.is_element())
        .map(|c| match c.text() {
            Some(t) => t.to_string(),
            None => local(c).to_string(),
        })
        .collect();
    assert_eq!(content, ["a", "tab", "b ", "tab", "tab", "c"]);
    let preserved = r.children().find(|c| c.text() == Some("b ")).unwrap();
    assert_eq!(
        preserved.attribute(("http://www.w3.org/XML/1998/namespace", "space")),
        Some("preserve")
    );
}

#[test]
fn validate_names_each_reference_a_document_misplaces() {
    use quillmark_docx::validate::Violation;

    let holding = |content: RunContent| Blocks {
        blocks: Vec::new(),
        last: Paragraph {
            props: ParProps::default(),
            content: vec![Inline::Run(Run {
                props: RunProps::default(),
                content: vec![content],
            })],
        },
    };
    let text_box = |body: Blocks| {
        RunContent::Drawing(anchored(DrawingContent::TextBox(TextBox {
            body,
            wrap: true,
        })))
    };
    let mut doc = kitchen();
    assert_eq!(doc.validate(), Ok(()));

    let pictures = doc.media.len();
    doc.headers.push(holding(RunContent::FootnoteRef(0)));
    doc.footers.push(holding(RunContent::Drawing(anchored(
        DrawingContent::Picture(pictures),
    ))));
    doc.footnotes.push(Footnote {
        body: holding(text_box(holding(text_box(holding(RunContent::Tab))))),
    });
    assert_eq!(
        doc.validate(),
        Err(vec![
            Violation::FootnoteRefOutsideBody,
            Violation::Dangling {
                what: "picture",
                index: pictures
            },
            Violation::TextBoxInTextBox,
        ])
    );
}

#[test]
fn the_default_font_is_named_on_the_root_paragraph_styles_and_not_in_the_document_defaults() {
    let doc = Document {
        styles: Styles {
            default_run: RunProps {
                font: Some("Face".into()),
                size: Some(22),
                ..RunProps::default()
            },
            styles: vec![
                Style::paragraph("Normal", "Normal", true),
                Style {
                    based_on: Some("Normal".into()),
                    ..Style::paragraph("Body", "Body", false)
                },
            ],
            ..Styles::default()
        },
        ..Document::default()
    };
    let styles = Package::of(&doc).xml("word/styles.xml");
    let defaults = &styles[..styles.find("</w:docDefaults>").unwrap()];
    assert!(!defaults.contains("w:rFonts"), "{styles}");
    assert!(defaults.contains("<w:sz w:val=\"22\"/>"), "{styles}");
    let normal = &styles[styles.find("w:styleId=\"Normal\"").unwrap()..];
    let normal = &normal[..normal.find("</w:style>").unwrap()];
    assert!(normal.contains("<w:rFonts w:ascii=\"Face\""), "{styles}");
    assert_eq!(styles.matches("w:rFonts").count(), 1, "{styles}");
}

#[test]
fn a_soft_hyphen_and_a_tab_in_text_are_their_own_elements() {
    let doc = Document {
        sections: vec![Section {
            body: Blocks::from_paragraphs(vec![par("hy\u{ad}phen\tafter\u{ad}")]),
            props: SectionProps::default(),
        }],
        ..Document::default()
    };
    let xml = Package::of(&doc).xml("word/document.xml");
    assert!(
        xml.contains(
            "<w:t>hy</w:t><w:softHyphen/><w:t>phen</w:t><w:tab/><w:t>after</w:t><w:softHyphen/></w:r>"
        ),
        "{xml}"
    );
}

#[test]
fn a_drawing_anchored_where_a_field_opens_is_written_before_the_field() {
    let mut first = par("Intro\t1");
    first.content.push(Inline::Run(Run {
        props: RunProps::default(),
        content: vec![RunContent::Drawing(anchored(DrawingContent::TextBox(
            TextBox {
                body: Blocks::from_paragraphs(vec![par("Contents")]),
                wrap: true,
            },
        )))],
    }));
    let doc = Document {
        sections: vec![Section {
            body: Blocks {
                blocks: vec![Block::Toc(Toc {
                    instruction: "TOC \\o \"1-3\" \\h".into(),
                    locked: false,
                    entries: vec![first, par("End\t2")],
                })],
                ..Blocks::default()
            },
            props: SectionProps::default(),
        }],
        ..Document::default()
    };
    let text = Package::of(&doc).xml("word/document.xml");
    let xml = roxmltree::Document::parse(&text).unwrap();
    let p = xml.descendants().find(|n| local(*n) == "p").unwrap();
    let runs: Vec<&str> = p
        .children()
        .filter(|r| local(*r) == "r")
        .map(|r| {
            r.descendants()
                .find(|d| matches!(local(*d), "drawing" | "fldChar" | "instrText" | "t"))
                .map_or("", |d| local(d))
        })
        .collect();
    assert_eq!(runs.first(), Some(&"drawing"));
    assert_eq!(runs[1], "fldChar");
}

#[test]
fn a_document_that_compresses_justified_lines_is_laid_out_as_word_2010_does() {
    let settings = |compress: bool| {
        let doc = Document {
            settings: Settings {
                compress_justified: compress,
                ..Settings::default()
            },
            ..Document::default()
        };
        Package::of(&doc).xml("word/settings.xml")
    };
    let on = settings(true);
    assert!(on.contains("<w:compat><w:wpJustification/>"), "{on}");
    assert!(on.contains("w:val=\"14\""), "{on}");
    let off = settings(false);
    assert!(!off.contains("wpJustification"), "{off}");
    assert!(off.contains("w:val=\"15\""), "{off}");
}
