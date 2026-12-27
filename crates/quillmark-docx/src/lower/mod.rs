//! Lowering: a [`LayoutDoc`] to a Word [`Document`].
//!
//! One walk of the tree in reading order. Each paragraph-forming node is one
//! Word paragraph whose lines are joined back into running text; its kind
//! decides its style, numbering and keeps, and measurement decides only the
//! numbers: indents, spacing, line pitch, widths. Chrome and placed content
//! become anchored text boxes. Every text and image item the walk does
//! not place is counted under `docx::ink_dropped`.
//!
//! The walk yields each scope (the body, a cell, a text box, a footnote) as a
//! flat list of entries in reading order, and one pass over that list decides
//! what depends on a neighbour: the space above a paragraph, the gap above a
//! table, keeps, page breaks, and the paragraph a drawing is anchored in.

mod drawings;
mod lists;
mod notices;
mod paragraph;
mod sections;
mod space;
mod styles;
mod tables;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::layout::{
    ArtifactKind, BracketHint, Child, HAlign, ItemKind, ItemRef, LayoutDoc, LineEnd, LineStyle,
    NodeId, NodeKind, Notice, PointHint, Rgb, VAlign,
};
use crate::model::{
    Align, Block, Blocks, Border, BorderStyle, Columns, Document, FirstLine, FontDecl, Footnote,
    FootnoteCount, Indent, Info, Inline, Line, LineNumbers, Media, NumFormat, NumRef, OfficeMath,
    PageMargins, PageNumbers, ParProps, Paragraph, Placement, Run, RunContent, RunProps, Section,
    SectionProps, SectionStart, Settings, Spacing, Style, TabKind, TabLeader, TabStop, Toc, Twips,
    VertAlign, Wrap,
};
use crate::notice::{Code, Tally};

use lists::Scheme;
use sections::{Pages, fill_inherited};
use space::{Entry, Hold, Placed, Prev, Strides, drop_opening_break};
use styles::StyleNames;
use tables::tabbed_hint;

/// The width of one of `page`'s columns.
fn column_width(page: &crate::layout::Page) -> f64 {
    let setup = page.setup;
    let count = setup.columns.max(1) as f64;
    let body = page.size[0] - setup.margins.left - setup.margins.right;
    (body - setup.gutter * (count - 1.0)) / count
}

/// The columns `page` sets its text in, none for one.
fn page_columns(page: &crate::layout::Page) -> Option<Columns> {
    let setup = page.setup;
    (setup.columns > 1).then_some(Columns {
        count: setup.columns,
        space: tw(setup.gutter),
    })
}

fn tw(pt: f64) -> Twips {
    (pt * 20.0).round() as Twips
}

/// An empty paragraph `height` twips tall, at least one.
fn spacer(height: Twips) -> Paragraph {
    Paragraph {
        props: ParProps {
            spacing: Some(Spacing {
                before: Some(0),
                after: Some(0),
                line: Some(Line::Exact(height.max(1))),
            }),
            ..ParProps::default()
        },
        content: Vec::new(),
    }
}

/// The language most of `doc`'s text is set in, by characters.
fn dominant_language(doc: &LayoutDoc) -> Option<String> {
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for item in doc.pages.iter().flat_map(|p| &p.items) {
        if let ItemKind::Text(t) = &item.kind
            && let Some(lang) = &t.lang
        {
            *by.entry(lang).or_default() += t.text.chars().count();
        }
    }
    by.into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(lang, _)| lang.to_string())
}

fn hex(c: Rgb) -> String {
    format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

/// The Word border a stroke of a width in points draws, none for a stroke of
/// no width, which Typst does not paint.
fn border(stroke: Option<(f64, Rgb)>) -> Option<Border> {
    let (w, c) = stroke?;
    Some(Border {
        size: border_size(w)?,
        style: BorderStyle::Single,
        color: hex(c),
    })
}

/// The Word border style for a stroke `w` points wide dashed by `dash`, in
/// points: dotted where its first dash is no longer than the width.
fn dash_style(dash: Option<&[f64]>, w: f64) -> BorderStyle {
    match dash {
        None => BorderStyle::Single,
        Some([on, ..]) if *on <= w * 1.01 => BorderStyle::Dotted,
        Some(_) => BorderStyle::Dashed,
    }
}

/// The Word border for a side's stroke.
fn edge(side: Option<(f64, Rgb, LineStyle)>) -> Option<Border> {
    let (w, c, style) = side?;
    Some(Border {
        style: match style {
            LineStyle::Single => BorderStyle::Single,
            LineStyle::Dotted => BorderStyle::Dotted,
            LineStyle::Dashed => BorderStyle::Dashed,
        },
        ..border(Some((w, c)))?
    })
}

/// How many points wide `border` draws.
fn width(border: &Option<Border>) -> f64 {
    border.as_ref().map_or(0.0, Border::width)
}

/// The eighths of a point a Word border for a stroke `w` points wide is.
fn border_size(w: f64) -> Option<u32> {
    (w > 0.0).then(|| ((w * 8.0).round() as u32).clamp(2, 96))
}

/// Word shading for a fill at `opacity` over `under`: the colour Typst prints.
fn shade(fill: Rgb, opacity: f64, under: Rgb) -> String {
    let a = opacity.clamp(0.0, 1.0);
    let ch = |f: u8, u: u8| ((f as f64) * a + (u as f64) * (1.0 - a)).round() as u8;
    hex(Rgb(
        ch(fill.0, under.0),
        ch(fill.1, under.1),
        ch(fill.2, under.2),
    ))
}

/// The Word document for `doc` and what the export carries less of.
pub fn lower(doc: &LayoutDoc) -> (Document, Vec<Notice>) {
    let pages = Pages::new(doc);
    let strides = Strides::new(doc);
    let mut l = Lower::new(doc, &pages, &strides);
    let document = l.document();
    let mut seen = HashSet::new();
    let notices = doc
        .notices
        .iter()
        .cloned()
        .chain(l.notices())
        .filter(|n| seen.insert((n.code.clone(), n.message.clone())))
        .collect();
    (document, notices)
}

impl<'a> Lower<'a> {
    fn new(doc: &'a LayoutDoc, pages: &'a Pages<'a>, strides: &'a Strides<'a>) -> Self {
        Lower {
            doc,
            pages,
            strides,
            consumed: HashSet::new(),
            fonts: BTreeMap::new(),
            numbering: Default::default(),
            footnotes: Vec::new(),
            notes: HashMap::new(),
            in_note: 0,
            stranded: Vec::new(),
            repeated: {
                let mut seen = HashSet::new();
                doc.pages
                    .iter()
                    .flat_map(|p| &p.items)
                    .filter_map(|i| match i.kind {
                        ItemKind::Mark(PointHint::FootnoteRef { note, .. }) => Some(note),
                        _ => None,
                    })
                    .filter(|&n| !seen.insert(n))
                    .collect()
            },
            note_marks: HashMap::new(),
            media: Vec::new(),
            media_of: HashMap::new(),
            z: 0,
            boxed: 0,
            lined: false,
            language: doc.info.language.clone().or_else(|| dominant_language(doc)),
            headings: BTreeSet::new(),
            unlisted: BTreeSet::new(),
            builtin: BTreeSet::new(),
            toc_levels: BTreeSet::new(),
            toc_depth: None,
            toc_prefixed: false,
            label_prefix: None,
            enum_path: Vec::new(),
            carry: None,
            opening: None,
            footer_floats: Vec::new(),
            skip: HashSet::new(),
            schemes: Vec::new(),
            counters: HashMap::new(),
            extra_styles: Vec::new(),
            roles: BTreeMap::new(),
            style_names: StyleNames::default(),
            numbered: numbered_nodes(doc),
            alt_names: doc
                .pages
                .iter()
                .flat_map(|p| &p.items)
                .filter_map(|i| match &i.kind {
                    ItemKind::Mark(PointHint::Font { family, alt }) => {
                        Some((family.to_lowercase(), alt.clone()))
                    }
                    _ => None,
                })
                .collect(),
            bookmarks: bookmarks(doc),
            marked: bookmarks(doc).into_values().flatten().collect(),
            bookmark_id: 0,
            tally: {
                let mut tally = Tally::default();
                tally.count(Code::PageNumberFrozen, "", pages.frozen);
                tally
            },
            flattened: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Default)]
struct Ctx {
    align: Option<HAlign>,
    /// The x of the container's left edge, which indents are measured from.
    left: f64,
    /// The container's width, for centred chrome.
    width: f64,
    /// The page whose number chrome text prints.
    page_number: Option<usize>,
    list: Option<(u32, u8)>,
    /// The `list` hint around: its scheme, its `w:num`, and whether it is
    /// the scheme's first instance.
    hint_list: Option<(usize, u32, bool)>,
    /// Inside a table of contents entry at this level.
    toc: Option<u8>,
    /// The columns a `columns` sets the content in: the first one's left
    /// edge, their width, the gap between them and how many there are.
    columns: Option<ColumnSet>,
}

#[derive(Clone, Copy)]
struct ColumnSet {
    left: f64,
    width: f64,
    gutter: f64,
    count: u32,
}

impl ColumnSet {
    /// The column whose span holds `x`.
    fn of(&self, x: f64) -> u32 {
        (0..self.count)
            .rev()
            .find(|&k| x >= self.edge(k) - 0.5)
            .unwrap_or(0)
    }

    /// The left edge of column `k`.
    fn edge(&self, k: u32) -> f64 {
        self.left + k as f64 * (self.width + self.gutter)
    }
}

struct Lower<'a> {
    doc: &'a LayoutDoc,
    pages: &'a Pages<'a>,
    strides: &'a Strides<'a>,
    consumed: HashSet<ItemRef>,
    fonts: BTreeMap<String, FontDecl>,
    numbering: crate::model::Numbering,
    footnotes: Vec<Footnote>,
    notes: HashMap<NodeId, usize>,
    /// The footnote bodies being lowered around the current node.
    in_note: u32,
    /// Notes whose mark sits outside the body, where Word holds no footnote
    /// reference, in the order their marks are met.
    stranded: Vec<NodeId>,
    /// Notes more than one mark refers to.
    repeated: HashSet<NodeId>,
    /// The bookmark on a repeated note's first footnote reference, which a
    /// later mark's `NOTEREF` field names.
    note_marks: HashMap<NodeId, String>,
    media: Vec<Media>,
    media_of: HashMap<usize, usize>,
    z: u32,
    /// The text boxes being lowered around the current node. A shape inside
    /// one moves with its box, which answers for it.
    boxed: u32,
    /// A header or footer is being set as paragraphs of its own.
    lined: bool,
    /// The document's language, which a run states only where its own
    /// differs.
    language: Option<String>,
    headings: BTreeSet<u8>,
    unlisted: BTreeSet<u8>,
    /// Word's own paragraph styles in use, by id and name.
    builtin: BTreeSet<(&'static str, &'static str)>,
    toc_levels: BTreeSet<u8>,
    /// The deepest level a table of contents collects.
    toc_depth: Option<u8>,
    /// An entry of the table of contents being lowered prints a page number
    /// that is no plain numeral.
    toc_prefixed: bool,
    /// A printed list number the next paragraph opens with, and its label.
    label_prefix: Option<(String, NodeId)>,
    /// The item number of each enclosing numbered list, outermost first.
    enum_path: Vec<u64>,
    /// The numbering of an item whose body opens with a nested list, which
    /// that list's first paragraph carries.
    carry: Option<NumRef>,
    opening: Option<lists::Opening>,
    /// Bottom floats of the first page, which its footer holds and reserves.
    footer_floats: Vec<NodeId>,
    /// Ink a paragraph leaves out: the label a live number replaces.
    skip: HashSet<ItemRef>,
    schemes: Vec<Scheme>,
    /// Per `w:num`, the count Word reaches at each level.
    counters: HashMap<u32, [u64; 9]>,
    /// The level styles of each scheme.
    extra_styles: Vec<Style>,
    /// The style id of each role a paragraph takes, to the style id of the
    /// role after it.
    roles: BTreeMap<String, Option<String>>,
    style_names: StyleNames,
    /// The Word face a family with no metric clone is named as, from the
    /// document's `font` hint, keyed by the family in lower case.
    alt_names: BTreeMap<String, String>,
    /// The bookmarks each paragraph opens with: those of the nodes it is
    /// the first paragraph of.
    bookmarks: HashMap<NodeId, Vec<String>>,
    /// The names of all of them, which a reference links to.
    marked: HashSet<String>,
    bookmark_id: u32,
    tally: Tally,
    /// Per family, each weight Word shows with the others it shows as it.
    flattened: BTreeMap<String, BTreeMap<u16, BTreeSet<u16>>>,
    /// Where the document numbers lines, the nodes a numbered line is in
    /// and those around them.
    numbered: Option<HashSet<NodeId>>,
}

/// Keeps Word from counting a paragraph with no text, such as a rule or a
/// spacer, which Typst does not number.
fn unnumber_blank(body: &mut [Block]) {
    for b in body {
        if let Block::Paragraph(p) = b {
            let text = p.content.iter().any(|c| match c {
                Inline::Run(r) => r
                    .content
                    .iter()
                    .any(|c| matches!(c, RunContent::Text(t) if !t.trim().is_empty())),
                Inline::Hyperlink(_) | Inline::Math(_) => true,
                _ => false,
            });
            if !text {
                p.props.suppress_line_numbers = true;
            }
        }
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The nodes a line with a number in the margin is in, and those around
/// them, where any line number is drawn.
fn numbered_nodes(doc: &LayoutDoc) -> Option<HashSet<NodeId>> {
    doc.nodes
        .iter()
        .any(|n| {
            matches!(
                n.kind,
                NodeKind::Artifact {
                    kind: ArtifactKind::LineNumber
                }
            )
        })
        .then(|| {
            let mut out = HashSet::new();
            for (n, node) in doc.nodes.iter().enumerate() {
                if !node.numbered {
                    continue;
                }
                let mut at = Some(n);
                while let Some(m) = at.filter(|&m| out.insert(m)) {
                    at = doc.nodes[m].parent;
                }
            }
            out
        })
}

/// Each paragraph or display equation that opens a node with a bookmark,
/// outside any table in it, with the bookmarks it carries: a node with no such
/// paragraph takes the first of the nearest node around it that has one. A
/// table figure's bookmark is on its caption.
fn bookmarks(doc: &LayoutDoc) -> HashMap<NodeId, Vec<String>> {
    fn first_par(doc: &LayoutDoc, n: NodeId) -> Option<NodeId> {
        let node = &doc.nodes[n];
        let math = node
            .children
            .iter()
            .any(|c| matches!(c, Child::Item(r) if matches!(doc.item(*r).kind, ItemKind::Math(_))));
        if math || (node.kind.forms_paragraph() && !node.lines.is_empty()) {
            return Some(n);
        }
        if matches!(node.kind, NodeKind::Table { .. }) {
            return None;
        }
        node.children.iter().find_map(|c| match c {
            Child::Node(m) => first_par(doc, *m),
            Child::Item(_) => None,
        })
    }
    let mut out: HashMap<NodeId, Vec<String>> = HashMap::new();
    for (n, node) in doc.nodes.iter().enumerate() {
        if node.bookmarks.is_empty() {
            continue;
        }
        let mut at = Some(n);
        let mut par = None;
        while let Some(m) = at.filter(|&m| m != 0) {
            par = first_par(doc, m);
            if par.is_some() {
                break;
            }
            at = doc.nodes[m].parent;
        }
        if let Some(p) = par {
            out.entry(p).or_default().extend(node.bookmarks.clone());
        }
    }
    out
}

impl<'a> Lower<'a> {
    fn kind(&self, n: NodeId) -> &NodeKind {
        &self.doc.nodes[n].kind
    }

    fn first_page(&self, n: NodeId) -> Option<u32> {
        self.doc.nodes[n].frames.first().map(|f| f.0)
    }

    fn document(&mut self) -> Document {
        let doc = self.doc;
        let groups = &self.pages.groups;
        let starts = &self.pages.starts;
        let mut sections: Vec<Section> = Vec::new();
        let section_of = |page: u32| space::section_of(groups, page);
        let root = doc.nodes[0].children.clone();
        let mut entries = Vec::new();
        let mut current = 0;
        let mut filled = None;
        for c in root {
            let page = match c {
                Child::Node(n) => {
                    if self.separator(n) || self.line_number(n) {
                        self.consume_subtree(n);
                        continue;
                    }
                    if matches!(
                        self.kind(n),
                        NodeKind::Artifact {
                            kind: ArtifactKind::Header
                                | ArtifactKind::Footer
                                | ArtifactKind::Background
                                | ArtifactKind::PageNumber
                        } | NodeKind::Footnote
                    ) {
                        entries.extend(self.backdrops(n));
                        continue;
                    }
                    self.first_page(n)
                }
                Child::Item(r) => Some(r.page),
            };
            entries.push(Entry::Child(page));
            if let Some(p) = page {
                current = section_of(p);
                let last = match c {
                    Child::Node(n) => doc.nodes[n].frames.last().map(|f| f.0),
                    Child::Item(r) => Some(r.page),
                };
                let to = last.map_or(current, section_of);
                if to > current
                    && starts[current + 1..=to] == vec![SectionStart::Continuous; to - current][..]
                {
                    current = to;
                }
            }
            let ctx = Ctx {
                left: doc.pages[groups[current][0]].setup.margins.left,
                ..Ctx::default()
            };
            entries.push(Entry::Section(current));
            let spanning = filled != Some(current) && self.spans_section(&c, &groups[current]);
            if spanning {
                entries.push(Entry::Columns(None));
            }
            entries.extend(self.child(&c, &ctx));
            if spanning {
                entries.push(Entry::Columns(page_columns(&doc.pages[groups[current][0]])));
            } else if page.is_some() {
                filled = Some(current);
            }
        }
        let (mut bodies, cuts): (Vec<_>, Vec<_>) =
            space::body(doc, groups, entries).into_iter().unzip();
        for (body, start) in bodies.iter_mut().zip(starts) {
            if matches!(start, SectionStart::OddPage | SectionStart::EvenPage) {
                drop_opening_break(body);
            }
        }
        let roles = self.role_styles(&mut bodies);
        self.extra_styles.extend(roles);
        if let Some(style) = self.line_number_style() {
            self.extra_styles.push(style);
        }
        let mut headers = Vec::new();
        let mut footers = Vec::new();
        let mut had = [[false; 2]; 2];
        let mut prev_number: Option<u64> = None;
        for (((pages, mut body), &start), cuts) in groups.iter().zip(bodies).zip(starts).zip(cuts) {
            let Some(first) = pages.first().map(|&p| &doc.pages[p]) else {
                continue;
            };
            let s = first.setup;
            let (mut header, mut footer, title_page, [header_at, footer_at]) =
                self.chrome(pages, &mut headers, &mut footers);
            for note in self.stranded_on(pages) {
                let number = RunContent::Text(self.note_number(note));
                body.extend(self.note_blocks(note, number));
            }
            let [had_header, had_footer] = &mut had;
            fill_inherited(&mut header, had_header, &mut headers);
            fill_inherited(&mut footer, had_footer, &mut footers);
            let format = self.pages.printed(pages[0]).map(|p| p.format);
            let restart = match prev_number {
                Some(p) => p + 1 != first.number,
                None => first.number != 1,
            };
            let page_numbers = format.map(|format| PageNumbers {
                format,
                start: restart.then_some(first.number as u32),
            });
            prev_number = Some(doc.pages[*pages.last().expect("a page")].number);
            let line_numbers = self.line_numbers(pages);
            if line_numbers.is_some() {
                unnumber_blank(&mut body);
            }
            let props = SectionProps {
                header,
                footer,
                start,
                page_width: tw(first.size[0]),
                page_height: tw(first.size[1]),
                landscape: s.flipped,
                margins: PageMargins {
                    top: tw(s.margins.top),
                    right: tw(s.margins.right.max(0.0)),
                    bottom: tw(s.margins.bottom),
                    left: tw(s.margins.left.max(0.0)),
                    header: tw(
                        header_at.unwrap_or((s.margins.top - s.header_ascent - 1.0).max(0.0))
                    ),
                    footer: tw(
                        footer_at.unwrap_or((s.margins.bottom - s.footer_descent - 1.0).max(0.0))
                    ),
                },
                page_numbers,
                line_numbers,
                columns: page_columns(first),
                title_page,
            };
            for (i, (body, columns)) in space::split_columns(body, props.columns, &cuts)
                .into_iter()
                .enumerate()
            {
                let props = if i == 0 {
                    SectionProps {
                        columns,
                        ..props.clone()
                    }
                } else {
                    SectionProps {
                        columns,
                        start: SectionStart::Continuous,
                        page_numbers: props.page_numbers.map(|p| PageNumbers { start: None, ..p }),
                        ..props.clone()
                    }
                };
                sections.push(Section { body, props });
            }
        }
        let footnote_count = self.count_notes();
        Document {
            sections,
            headers,
            footers,
            footnotes: std::mem::take(&mut self.footnotes),
            footnote_count,
            styles: self.styles(),
            numbering: std::mem::take(&mut self.numbering),
            fonts: self.fonts.values().cloned().collect(),
            media: std::mem::take(&mut self.media),
            settings: Settings {
                default_tab_stop: 720,
                even_and_odd_headers: false,
                auto_hyphenation: false,
            },
            info: Info {
                title: doc.info.title.clone(),
                author: doc.info.author.clone(),
                description: doc.info.description.clone(),
                keywords: doc.info.keywords.clone(),
                language: self.language.clone(),
            },
        }
    }

    /// Whether `c` is a float placed against the page at the top of the
    /// first page of a multi-column section, `pages`, spanning its columns.
    fn spans_section(&self, c: &Child, pages: &[usize]) -> bool {
        let Child::Node(n) = *c else { return false };
        let NodeKind::Place {
            float: true,
            valign: Some(VAlign::Top),
            page_wide: true,
        } = *self.kind(n)
        else {
            return false;
        };
        let first = pages[0];
        self.doc.pages[first].setup.columns > 1 && self.first_page(n) == Some(first as u32)
    }

    fn child(&mut self, c: &Child, ctx: &Ctx) -> Vec<Entry> {
        match c {
            Child::Node(n) => match self.column(*n, ctx) {
                Some(left) => self.node(
                    *n,
                    &Ctx {
                        left,
                        ..ctx.clone()
                    },
                ),
                None => self.node(*n, ctx),
            },
            Child::Item(r) => self.loose_item(*r, ctx),
        }
    }

    /// The left edge of the column `n` starts in, where `ctx` measures from
    /// the edge of a page's column or of one a `columns` sets, and `n`
    /// starts in another column. Word measures a paragraph's indents from its
    /// own column.
    fn column(&self, n: NodeId, ctx: &Ctx) -> Option<f64> {
        let &(page, rect) = self.doc.nodes[n].frames.first()?;
        if let Some(set) = ctx.columns {
            let edge = set.edge(set.of(rect.x0));
            return ((edge - ctx.left).abs() >= 0.5).then_some(edge);
        }
        let page = &self.doc.pages[page as usize];
        let setup = page.setup;
        if setup.columns < 2 {
            return None;
        }
        let width = column_width(page);
        let edges: Vec<f64> = (0..setup.columns)
            .map(|k| setup.margins.left + k as f64 * (width + setup.gutter))
            .collect();
        if !edges.iter().any(|e| (e - ctx.left).abs() < 0.5) {
            return None;
        }
        let edge = edges.into_iter().rev().find(|e| rect.x0 >= e - 0.5)?;
        ((edge - ctx.left).abs() >= 0.5).then_some(edge)
    }

    /// Columns node `n` in the body as a continuous section of its own set
    /// in its columns, each child measured from the column it starts in. A
    /// paragraph that starts in the next column no lower than the one before
    /// ends, where that one leaves a quarter of its column empty, opens with
    /// a column break, as a `colbreak` does; elsewhere a column Word fills a
    /// little fuller than Typst runs on into the next, where a break would
    /// push the rest a column further. `None` where Word holds no section:
    /// in a cell, a text box, a note, a list or a page already set in
    /// columns.
    fn columns(&mut self, n: NodeId, ctx: &Ctx) -> Option<Vec<Entry>> {
        let NodeKind::Columns { count, gutter } = *self.kind(n) else {
            return None;
        };
        let page = self.first_page(n)?;
        let sectioned = self.in_body()
            && ctx.width <= 0.0
            && ctx.list.is_none()
            && ctx.hint_list.is_none()
            && ctx.toc.is_none()
            && self.doc.pages[page as usize].setup.columns < 2;
        if !sectioned {
            return None;
        }
        let set = ColumnSet {
            left: ctx.left,
            width: (self.right_edge(ctx, page) - ctx.left - gutter * (count - 1) as f64)
                / count as f64,
            gutter,
            count,
        };
        let mut out = vec![Entry::Columns(Some(Columns {
            count,
            space: tw(gutter),
        }))];
        let mut inner = vec![Entry::Open];
        for c in self.doc.nodes[n].children.clone() {
            let x = match c {
                Child::Node(m) => self.doc.nodes[m].frames.first().map(|f| f.1.x0),
                Child::Item(_) => None,
            }
            .unwrap_or(ctx.left);
            let column = Ctx {
                left: set.edge(set.of(x)),
                width: set.width,
                columns: Some(set),
                ..ctx.clone()
            };
            inner.push(Entry::Child(self.child_page(&c)));
            inner.extend(self.child(&c, &column));
        }
        let mut last: Option<(u32, f64, f64)> = None;
        for e in &mut inner {
            if let Entry::Table(_, rows) = e {
                if let Some((page, y)) = rows.end {
                    last = Some((page, y, y));
                }
                continue;
            }
            let Entry::Par(p, at) = e else { continue };
            let page = &self.doc.pages[at.page as usize];
            let foot = page.size[1] - page.setup.margins.bottom;
            let left_room = |end: f64| foot - end > 0.25 * (foot - page.setup.margins.top);
            if !at.joined
                && last.is_some_and(|(page, baseline, end)| {
                    page == at.page && at.baseline < baseline + 0.5 && left_room(end)
                })
            {
                p.content.insert(
                    0,
                    Inline::Run(Run {
                        props: RunProps::default(),
                        content: vec![RunContent::Break(crate::model::BreakKind::Column)],
                    }),
                );
            }
            let end = at.bottom.map_or(at.end.y(), |(_, y)| y);
            last = Some((at.end.page(), at.end.y(), end));
        }
        inner.push(Entry::Close(Hold::None));
        out.extend(inner);
        out.push(Entry::Columns(None));
        Some(out)
    }

    fn children(&mut self, n: NodeId, ctx: &Ctx) -> Vec<Entry> {
        self.held(n, ctx, Hold::None)
    }

    /// `n`'s children, with the keeps `hold` puts on their paragraphs.
    fn held(&mut self, n: NodeId, ctx: &Ctx, hold: Hold) -> Vec<Entry> {
        let kids = self.doc.nodes[n].children.clone();
        let mut out = vec![Entry::Open];
        for c in &kids {
            out.push(Entry::Child(self.child_page(c)));
            out.extend(self.child(c, ctx));
        }
        out.push(Entry::Close(hold));
        out
    }

    fn loose_item(&mut self, r: ItemRef, ctx: &Ctx) -> Vec<Entry> {
        if self.pages.is_own(r) {
            return Vec::new();
        }
        match &self.doc.item(r).kind {
            ItemKind::Mark(PointHint::Keep) => {
                self.consumed.insert(r);
                vec![Entry::Keep]
            }
            ItemKind::Mark(PointHint::Fill) => {
                self.consumed.insert(r);
                vec![Entry::Fill]
            }
            ItemKind::Mark(PointHint::Space(by)) => {
                self.consumed.insert(r);
                vec![Entry::Space(*by)]
            }
            ItemKind::Mark(PointHint::Pull(by)) => {
                self.consumed.insert(r);
                vec![Entry::Pull(*by)]
            }
            ItemKind::Mark(PointHint::Font { .. }) => {
                self.consumed.insert(r);
                Vec::new()
            }
            ItemKind::Mark(PointHint::Break { .. }) => {
                self.consumed.insert(r);
                vec![Entry::Break]
            }
            ItemKind::Mark(PointHint::Task {
                done,
                size,
                baseline,
            }) => {
                self.consumed.insert(r);
                let p = Paragraph {
                    props: space::line_props(1.2 * size, false),
                    content: vec![Inline::Run(paragraph::task_box(*done, *size))],
                };
                let at = Placed {
                    page: r.page,
                    baseline: *baseline,
                    pitch: 1.2 * size,
                    key: None,
                    spacing: 0.0,
                    object: false,
                    rule: false,
                    end: Prev::Bottom(r.page, *baseline),
                    bottom: None,
                    anchored: false,
                    joined: false,
                    under: None,
                };
                vec![Entry::Par(p, at)]
            }
            ItemKind::Shape(shape) => {
                self.consumed.insert(r);
                let decoration = self.decorates(self.doc.item(r).node);
                if decoration
                    || ((shape.backdrop.is_some() || shape.edge)
                        && self.framed(self.doc.item(r).node)
                        && (self.in_line(self.doc.item(r).node)
                            || self.claimed(self.doc.item(r).node, r.page)))
                    || (shape.fill.is_none() && shape.stroke.is_none())
                    || self.shades(r)
                {
                    return Vec::new();
                }
                let drawing = self.shape(shape);
                let node = self.doc.item(r).node;
                let placed = self.doc.ancestor(node, |k| {
                    matches!(k, NodeKind::Place { .. } | NodeKind::Artifact { .. })
                });
                match self.boxed == 0 && placed.is_none() {
                    true => vec![Entry::Flowing(r.page, drawing)],
                    false => vec![Entry::Drawing(r.page, drawing)],
                }
            }
            ItemKind::Math(eq) => {
                self.consumed.insert(r);
                let node = self.doc.item(r).node;
                let align = match ctx.align.or(self.par_style(node).map(|s| s.align)) {
                    Some(HAlign::Start) => Align::Start,
                    Some(HAlign::End) => Align::End,
                    _ => Align::Center,
                };
                let mut p = Paragraph {
                    props: space::line_props(eq.rect.height(), true),
                    content: Vec::new(),
                };
                let math = |display, number| {
                    Inline::Math(OfficeMath {
                        body: eq.body.clone(),
                        size: Some((eq.size * 2.0).round().max(2.0) as u32),
                        display,
                        number,
                    })
                };
                match &eq.number {
                    None => p.content.push(math(Some(align), None)),
                    Some(number) if !number.start && align != Align::Start => {
                        p.content.push(math(Some(align), Some(number.text.clone())))
                    }
                    Some(number) => {
                        let page = &self.doc.pages[r.page as usize];
                        let width = if ctx.width > 0.0 {
                            ctx.width
                        } else {
                            page.size[0] - page.setup.margins.right - ctx.left
                        };
                        let stop = |kind, at: f64| TabStop {
                            kind,
                            pos: tw(at),
                            leader: TabLeader::None,
                        };
                        let tab = || {
                            Inline::Run(Run {
                                props: RunProps::default(),
                                content: vec![RunContent::Tab],
                            })
                        };
                        let text = Inline::Run(Run {
                            props: RunProps::default(),
                            content: vec![RunContent::Text(number.text.clone())],
                        });
                        let (at, kind) = match align {
                            Align::Start => (eq.rect.x0 - ctx.left, TabKind::Left),
                            Align::End => (eq.rect.x1 - ctx.left, TabKind::Right),
                            _ => (width / 2.0, TabKind::Center),
                        };
                        if number.start {
                            p.props.tabs.push(stop(kind, at));
                            p.content.extend([text, tab(), math(None, None)]);
                        } else {
                            if at >= 2.0 {
                                p.props.tabs.push(stop(TabKind::Left, at));
                                p.content.push(tab());
                            }
                            p.props.tabs.push(stop(TabKind::Right, width));
                            p.content.extend([math(None, None), tab(), text]);
                        }
                    }
                }
                self.mark(node, &mut p.content);
                let at = Placed {
                    page: r.page,
                    baseline: eq.rect.y1,
                    pitch: eq.rect.height(),
                    key: None,
                    spacing: 0.0,
                    object: true,
                    rule: false,
                    end: Prev::Bottom(r.page, eq.rect.y1),
                    bottom: None,
                    anchored: false,
                    joined: false,
                    under: None,
                };
                vec![Entry::Par(p, at)]
            }
            ItemKind::Image { .. } | ItemKind::Raster { .. } => {
                self.consumed.insert(r);
                let (image, rect, alt, flow) = match &self.doc.item(r).kind {
                    ItemKind::Image {
                        image,
                        rect,
                        alt,
                        flow,
                    }
                    | ItemKind::Raster {
                        image,
                        rect,
                        alt,
                        flow,
                    } => (*image, *rect, alt.clone(), *flow),
                    _ => unreachable!(),
                };
                if let Some(flow) = flow.filter(|_| self.in_body()) {
                    return self.drawn_apart(r, image, rect, alt, flow, ctx);
                }
                if rect.x0 < ctx.left - 0.5 || rect.x1 > self.right_edge(ctx, r.page) + 0.5 {
                    return vec![self.anchored_picture(r.page, image, rect, alt)];
                }
                let rect = &rect;
                let drawing = self.picture(image, *rect, alt, Placement::Inline);
                let mut p = Paragraph {
                    props: space::line_props(rect.height(), true),
                    content: vec![Inline::Run(Run {
                        props: RunProps::default(),
                        content: vec![RunContent::Drawing(drawing)],
                    })],
                };
                let node = self.doc.item(r).node;
                p.props.align = match ctx.align.or(self.par_style(node).map(|s| s.align)) {
                    Some(HAlign::Center) => Some(Align::Center),
                    Some(HAlign::End) => Some(Align::End),
                    _ => None,
                };
                let inset = rect.x0 - ctx.left;
                if p.props.align.is_none() && inset > 1.0 {
                    p.props.indent = Some(Indent {
                        left: Some(tw(inset)),
                        right: None,
                        first: None,
                    });
                }
                let at = Placed {
                    page: r.page,
                    baseline: rect.y1,
                    pitch: rect.height(),
                    key: None,
                    spacing: 0.0,
                    object: true,
                    rule: false,
                    end: Prev::Bottom(r.page, rect.y1),
                    bottom: None,
                    anchored: false,
                    joined: false,
                    under: None,
                };
                vec![Entry::Par(p, at)]
            }
            _ => Vec::new(),
        }
    }

    /// The x where a line of text in `ctx` ends at the most on `page`: its
    /// container's right edge, or the edge of the page column it starts in.
    fn text_edge(&self, ctx: &Ctx, page: u32) -> f64 {
        let p = &self.doc.pages[page as usize];
        if ctx.width <= 0.0 && p.setup.columns > 1 {
            ctx.left + column_width(p)
        } else {
            self.right_edge(ctx, page)
        }
    }

    /// The x of the right edge of the container `ctx` measures from on
    /// `page`: its own, else that of the page's column it starts in.
    fn right_edge(&self, ctx: &Ctx, page: u32) -> f64 {
        if ctx.width > 0.0 {
            return ctx.left + ctx.width;
        }
        let page = &self.doc.pages[page as usize];
        let setup = page.setup;
        if setup.columns < 2 {
            return page.size[0] - setup.margins.right;
        }
        let width = column_width(page);
        let column = (0..setup.columns)
            .map(|k| setup.margins.left + k as f64 * (width + setup.gutter))
            .rfind(|e| ctx.left >= e - 0.5)
            .unwrap_or(setup.margins.left);
        column + width
    }

    /// The blocks inside paragraph `n`'s inline boxes that its lines do not
    /// set, as a box holding an aligned paragraph beside a heading leaves:
    /// each the outermost node none of whose text was set, that holds a
    /// paragraph of its own.
    fn stranded(&self, n: NodeId) -> Vec<NodeId> {
        let doc = self.doc;
        let texts = |m: NodeId| -> Vec<ItemRef> {
            doc.subtree(m)
                .into_iter()
                .flat_map(|k| doc.nodes[k].children.iter())
                .filter_map(|c| match c {
                    Child::Item(r) if matches!(doc.item(*r).kind, ItemKind::Text(_)) => Some(*r),
                    _ => None,
                })
                .collect()
        };
        let mut out = Vec::new();
        let mut stack: Vec<NodeId> = doc.nodes[n]
            .children
            .iter()
            .rev()
            .filter_map(|c| match c {
                Child::Node(m) => Some(*m),
                Child::Item(_) => None,
            })
            .collect();
        while let Some(m) = stack.pop() {
            let items = texts(m);
            if items.is_empty() {
                continue;
            }
            let paragraph = doc
                .subtree(m)
                .into_iter()
                .any(|k| doc.nodes[k].kind.forms_paragraph() && !doc.nodes[k].lines.is_empty());
            if paragraph && items.iter().all(|r| !self.consumed.contains(r)) {
                out.push(m);
                continue;
            }
            stack.extend(doc.nodes[m].children.iter().rev().filter_map(|c| match c {
                Child::Node(k) => Some(*k),
                Child::Item(_) => None,
            }));
        }
        out
    }

    /// Whether `m`'s first line sits on the baseline of one of `n`'s, as a
    /// date set right of a title does.
    fn on_a_line_of(&self, m: NodeId, n: NodeId) -> bool {
        let first = self
            .doc
            .subtree(m)
            .into_iter()
            .find_map(|k| self.doc.nodes[k].lines.first());
        first.is_some_and(|f| {
            self.doc.nodes[n]
                .lines
                .iter()
                .any(|l| l.page == f.page && (l.baseline - f.baseline).abs() < 1.0)
        })
    }

    fn node(&mut self, n: NodeId, ctx: &Ctx) -> Vec<Entry> {
        let kind = self.kind(n).clone();
        if kind == NodeKind::Unstructured && !self.doc.nodes[n].lines.is_empty() {
            let lines = self.doc.nodes[n].lines.clone();
            self.tally.count(Code::UnstructuredText, "", lines.len());
            return lines
                .into_iter()
                .flat_map(|line| {
                    let line = crate::layout::Line {
                        end: LineEnd::Last,
                        ..line
                    };
                    self.paragraph_of(n, vec![line], ctx)
                })
                .collect();
        }
        if kind.forms_paragraph() && !self.doc.nodes[n].lines.is_empty() {
            let mut own = self.paragraph(n, ctx);
            let mut out = Vec::new();
            let mut beside = Vec::new();
            for m in self.stranded(n) {
                if self.on_a_line_of(m, n) {
                    let page = self.first_page(m).unwrap_or_default();
                    let drawings = self.text_box(m, ctx);
                    beside.extend(drawings.into_iter().map(|d| Entry::Flowing(page, d)));
                } else {
                    out.extend(self.node(m, ctx));
                }
            }
            // A line holding nothing but the space before a box set beside
            // it is no paragraph of its own in Word, where it would push the
            // box a line down.
            if !beside.is_empty() && self.line_text(n).trim().is_empty() {
                own.retain(|e| !matches!(e, Entry::Par(..)));
            }
            beside.extend(own);
            beside.extend(out);
            return beside;
        }
        if matches!(kind, NodeKind::Block { .. })
            && self.boxed == 0
            && let Some(r) = self.rule_of(n)
        {
            return self.rule(r, ctx);
        }
        match kind {
            NodeKind::Hint(BracketHint::List { name, levels }) => {
                let list = self.scheme(&name, &levels);
                let ctx = Ctx {
                    hint_list: Some(list),
                    ..ctx.clone()
                };
                self.children(n, &ctx)
            }
            NodeKind::Table { .. } if ctx.toc.is_some() => match self.tabbed(n, ctx) {
                Some(entries) => entries,
                None => self.children(n, ctx),
            },
            NodeKind::Table { .. } if tabbed_hint(self.doc, n).is_some() => {
                match self.tabbed(n, ctx) {
                    Some(entries) => entries,
                    None => {
                        self.tally.count(Code::GridUntabbed, "", 1);
                        self.table(n, ctx)
                    }
                }
            }
            NodeKind::Table { .. } => self.table(n, ctx),
            NodeKind::List { .. } => self.list(n, ctx),
            NodeKind::Block {
                sticky, breakable, ..
            } => self.held(n, ctx, Hold::Block { sticky, breakable }),
            NodeKind::Align { h } | NodeKind::Raw { align: h } => {
                let ctx = Ctx {
                    align: Some(h),
                    ..ctx.clone()
                };
                self.children(n, &ctx)
            }
            NodeKind::Columns { count, .. } if count > 1 => match self.columns(n, ctx) {
                Some(entries) => entries,
                None => {
                    self.tally.count(Code::ColumnsFlattened, "", 1);
                    self.children(n, ctx)
                }
            },
            NodeKind::Artifact {
                kind: ArtifactKind::Other,
            } if self.doc.nodes[n].parent == Some(0) => {
                let drawings = self.text_box(n, ctx);
                let page = self.first_page(n).unwrap_or_default();
                drawings
                    .into_iter()
                    .map(|d| Entry::Drawing(page, d))
                    .collect()
            }
            NodeKind::Place {
                float,
                valign,
                page_wide,
            } => {
                if self.pages.is_chrome_place(n) {
                    return Vec::new();
                }
                if float && valign == Some(VAlign::Bottom) && self.first_page(n) == Some(0) {
                    self.footer_floats.push(n);
                    return Vec::new();
                }
                if float && (page_wide || valign == Some(VAlign::Top)) {
                    return self.children(n, ctx);
                }
                let under = self.under_later_text(n);
                let mut drawings = self.text_box(n, ctx);
                if let Some(Placement::Anchor(a)) = drawings.first_mut().map(|d| &mut d.placement) {
                    a.behind_text |= under;
                }
                if float {
                    if let Some(Placement::Anchor(a)) =
                        drawings.first_mut().map(|d| &mut d.placement)
                    {
                        a.wrap = Wrap::TopAndBottom;
                    }
                }
                let page = self.first_page(n).unwrap_or_default();
                let in_flow = !float && valign.is_none();
                drawings
                    .into_iter()
                    .map(|d| match in_flow {
                        true => Entry::Flowing(page, d),
                        false => Entry::Drawing(page, d),
                    })
                    .collect()
            }
            NodeKind::ListLabel => {
                self.consume_subtree(n);
                Vec::new()
            }
            NodeKind::Toc { depth } => self.toc(n, depth, ctx),
            NodeKind::Figure => self.held(n, ctx, Hold::Figure),
            NodeKind::Heading { .. } => self.held(
                n,
                ctx,
                Hold::Block {
                    sticky: true,
                    breakable: false,
                },
            ),
            NodeKind::TocEntry { level } => {
                let ctx = Ctx {
                    toc: Some(level),
                    ..ctx.clone()
                };
                self.children(n, &ctx)
            }
            NodeKind::Root
            | NodeKind::Unstructured
            | NodeKind::Par { .. }
            | NodeKind::ListBody
            | NodeKind::InlineRun { .. }
            | NodeKind::Caption
            | NodeKind::RawLine
            | NodeKind::Strong
            | NodeKind::Emph
            | NodeKind::Underline(_)
            | NodeKind::Strike
            | NodeKind::Highlight { .. }
            | NodeKind::Sub
            | NodeKind::Super
            | NodeKind::SmallCaps
            | NodeKind::Link { .. }
            | NodeKind::Ref { .. }
            | NodeKind::NoBreak
            | NodeKind::Columns { .. }
            | NodeKind::Cell { .. }
            | NodeKind::Artifact { .. }
            | NodeKind::Footnote
            | NodeKind::PageNumber
            | NodeKind::Hint(
                BracketHint::Label { .. }
                | BracketHint::Role { .. }
                | BracketHint::Tabbed
                | BracketHint::Chrome,
            )
            | NodeKind::TocFill
            | NodeKind::Leader
            | NodeKind::TocPage
            | NodeKind::Quote
            | NodeKind::Title
            | NodeKind::Pad { .. } => self.children(n, ctx),
        }
    }

    /// Whether `n` holds no text and text painted after it on its page,
    /// outside it, overlaps it: Typst sets that text over it, and Word sets
    /// running text over only what lies behind it.
    fn under_later_text(&self, n: NodeId) -> bool {
        let Some(&(page, rect)) = self.doc.nodes[n].frames.first() else {
            return false;
        };
        let inside: std::collections::HashSet<NodeId> = self.doc.subtree(n).into_iter().collect();
        let items = &self.doc.pages[page as usize].items;
        let Some(last) = items.iter().rposition(|i| inside.contains(&i.node)) else {
            return false;
        };
        if items
            .iter()
            .any(|i| inside.contains(&i.node) && matches!(i.kind, ItemKind::Text(_)))
        {
            return false;
        }
        items[last + 1..].iter().any(|i| match &i.kind {
            ItemKind::Text(t) if !inside.contains(&i.node) => {
                let [x, y] = t.origin;
                x < rect.x1 && x + t.width > rect.x0 && y - t.size < rect.y1 && y > rect.y0
            }
            _ => false,
        })
    }

    /// A table of contents: its title paragraphs, then one field whose
    /// stored result is its entries.
    fn toc(&mut self, n: NodeId, depth: Option<u8>, ctx: &Ctx) -> Vec<Entry> {
        let mut before = Vec::new();
        let mut entries = Vec::new();
        let mut after = Vec::new();
        self.toc_prefixed = false;
        for c in self.doc.nodes[n].children.clone() {
            let entry = matches!(c, Child::Node(m) if self.doc.subtree(m).iter().any(|&e| {
                matches!(self.kind(e), NodeKind::TocEntry { .. })
            }));
            let produced = self.child(&c, ctx);
            if entry {
                entries.extend(produced);
            } else if !entries.iter().any(|e| matches!(e, Entry::Par(..))) {
                before.extend(produced);
            } else {
                after.extend(produced);
            }
        }
        let locked = self.toc_prefixed;
        if entries.iter().any(|e| matches!(e, Entry::Par(..))) {
            self.tally.count(Code::TocFrozen, "", locked as usize);
        }
        let depth = depth.unwrap_or(9).clamp(1, 9);
        self.toc_depth = self.toc_depth.max(Some(depth));
        let toc = Toc {
            instruction: format!("TOC \\o \"1-{depth}\" \\h \\z \\u"),
            locked,
            entries: Vec::new(),
        };
        before.push(Entry::Toc(toc, entries));
        before.extend(after);
        before
    }

    fn consume_subtree(&mut self, n: NodeId) {
        for m in self.doc.subtree(n) {
            for c in &self.doc.nodes[m].children {
                if let Child::Item(r) = c {
                    self.consumed.insert(*r);
                }
            }
        }
    }

    fn line_number(&self, n: NodeId) -> bool {
        matches!(
            self.kind(n),
            NodeKind::Artifact {
                kind: ArtifactKind::LineNumber
            }
        )
    }

    /// Word's style for its line numbers, in the face, size and colour of
    /// Typst's first.
    fn line_number_style(&mut self) -> Option<Style> {
        let t = (0..self.doc.nodes.len())
            .filter(|&n| self.line_number(n))
            .flat_map(|n| self.doc.subtree(n))
            .flat_map(|m| self.doc.nodes[m].children.clone())
            .find_map(|c| match c {
                Child::Item(r) => match &self.doc.item(r).kind {
                    ItemKind::Text(t) => Some(t.clone()),
                    _ => None,
                },
                Child::Node(_) => None,
            })?;
        let run = self.run_props(&t, &[]);
        Some(Style {
            kind: crate::model::StyleKind::Character,
            based_on: None,
            semi_hidden: true,
            run,
            ..Style::paragraph("LineNumber", "line number", true)
        })
    }

    /// How `pages` number their lines: from the text to the numbers' end as
    /// far as Typst sets the nearest of them to the left margin, and
    /// counting by the step every number it shows is a multiple of, as a
    /// numbering that shows every fifth line sets it.
    fn line_numbers(&self, pages: &[usize]) -> Option<LineNumbers> {
        let mut distance: Option<f64> = None;
        let mut step = 0u32;
        for n in 0..self.doc.nodes.len() {
            if !self.line_number(n) {
                continue;
            }
            let shown: String = self
                .doc
                .subtree(n)
                .into_iter()
                .flat_map(|m| self.doc.nodes[m].children.clone())
                .filter_map(|c| match c {
                    Child::Item(r) if pages.contains(&(r.page as usize)) => {
                        match &self.doc.item(r).kind {
                            ItemKind::Text(t) => Some(t.text.clone()),
                            _ => None,
                        }
                    }
                    _ => None,
                })
                .collect();
            if let Ok(k) = shown.trim().parse::<u32>() {
                step = gcd(step, k);
            }
            for r in self.doc.subtree(n).into_iter().flat_map(|m| {
                self.doc.nodes[m].children.iter().filter_map(|c| match c {
                    Child::Item(r) => Some(*r),
                    Child::Node(_) => None,
                })
            }) {
                if !pages.contains(&(r.page as usize)) {
                    continue;
                }
                let ItemKind::Text(t) = &self.doc.item(r).kind else {
                    continue;
                };
                let page = &self.doc.pages[r.page as usize];
                let gap = page.setup.margins.left - t.rect().x1;
                if gap >= 0.0 {
                    distance = Some(distance.map_or(gap, |d| d.min(gap)));
                }
            }
        }
        let first = &self.doc.pages[*pages.first()?];
        distance.map(|d| LineNumbers {
            distance: tw(d),
            restart: first.setup.lines_restart,
            count_by: step.max(1),
        })
    }

    fn separator(&self, n: NodeId) -> bool {
        matches!(
            self.kind(n),
            NodeKind::Artifact {
                kind: ArtifactKind::FootnoteSeparator
            }
        )
    }

    fn child_page(&self, c: &Child) -> Option<u32> {
        match c {
            Child::Node(n) => self.first_page(*n),
            Child::Item(r) => Some(r.page),
        }
    }

    fn footnote(&mut self, note: NodeId) -> usize {
        if let Some(&i) = self.notes.get(&note) {
            return i;
        }
        let i = self.footnotes.len();
        self.notes.insert(note, i);
        self.footnotes.push(Footnote::default());
        let blocks = self.note_blocks(note, RunContent::FootnoteMark);
        self.footnotes[i].body = Blocks::from_blocks(blocks);
        i
    }

    /// Whether a footnote reference may stand where the walk is: only the
    /// body holds one.
    fn in_body(&self) -> bool {
        self.boxed == 0 && self.in_note == 0
    }

    /// The label of a note's entry, at any depth but in a list, whose labels
    /// are its items'.
    fn note_label(&self, within: NodeId) -> Option<NodeId> {
        self.doc.nodes[within]
            .children
            .iter()
            .find_map(|c| match c {
                Child::Node(m) => match self.kind(*m) {
                    NodeKind::ListLabel => Some(*m),
                    NodeKind::List { .. } => None,
                    _ => self.note_label(*m),
                },
                Child::Item(_) => None,
            })
    }

    /// The number a footnote's mark prints: its entry's label, or for a note
    /// Typst sets no entry for, its place among the document's notes.
    fn note_number(&self, note: NodeId) -> String {
        match self.note_label(note).map(|m| self.text_of(m)) {
            Some(text) if !text.trim().is_empty() => text.trim().to_string(),
            _ => (0..=note)
                .filter(|&n| matches!(self.kind(n), NodeKind::Footnote))
                .count()
                .to_string(),
        }
    }

    /// How Word counts the notes for the most of them to print the mark Typst
    /// prints. Each other note takes its own mark, which Word counts past.
    fn count_notes(&mut self) -> FootnoteCount {
        let mut printed = vec![(None, None); self.footnotes.len()];
        for (&note, &i) in &self.notes {
            let label = self.note_label(note).map(|m| self.text_of(m));
            let label = label.map(|t| t.trim().to_string());
            printed[i] = (label.filter(|t| !t.is_empty()), self.first_page(note));
        }
        let counted = |count: FootnoteCount| -> Vec<bool> {
            let (mut n, mut on) = (0, None);
            let stands = |(mark, page): &(Option<String>, Option<u32>)| {
                if count.per_page && on != Some(*page) {
                    (n, on) = (0, Some(*page));
                }
                let next = sections::word_number(n + 1, count.format);
                let stands = mark.is_none() || *mark == next;
                n += u64::from(stands);
                stands
            };
            printed.iter().map(stands).collect()
        };
        let plain = FootnoteCount::default();
        let mut best = (plain, counted(plain));
        let of = |stands: &[bool]| stands.iter().filter(|&&s| s).count();
        for per_page in [false, true] {
            for format in sections::FORMATS.into_iter().chain([NumFormat::Chicago]) {
                let count = FootnoteCount { format, per_page };
                let stands = counted(count);
                if of(&stands) > of(&best.1) {
                    best = (count, stands);
                }
            }
        }
        for (i, stands) in best.1.into_iter().enumerate() {
            if !stands {
                self.footnotes[i].mark = printed[i].0.take();
                self.tally.count(Code::FootnoteMarked, "", 1);
            }
        }
        best.0
    }

    /// A mark outside the body: its number as printed, with its note held
    /// until the footnote or section that takes the note's text.
    fn stranded_mark(&mut self, note: NodeId) -> Run {
        if !self.stranded.contains(&note) {
            self.stranded.push(note);
            let code = if self.in_note > 0 {
                Code::FootnoteNested
            } else {
                Code::FootnoteBoxed
            };
            self.tally.count(code, "", 1);
        }
        Run {
            props: RunProps {
                vert: Some(VertAlign::Superscript),
                ..RunProps::default()
            },
            content: vec![RunContent::Text(self.note_number(note))],
        }
    }

    /// The notes left stranded by marks outside the body whose text Typst
    /// sets on one of `pages`.
    fn stranded_on(&mut self, pages: &[usize]) -> Vec<NodeId> {
        let (on, rest) = std::mem::take(&mut self.stranded)
            .into_iter()
            .partition(|&n| {
                self.first_page(n)
                    .is_some_and(|p| pages.contains(&(p as usize)))
            });
        self.stranded = rest;
        on
    }

    /// A footnote's paragraphs, the first opening with `mark`, then those of
    /// each note marked inside it, each opening with its number.
    fn note_blocks(&mut self, note: NodeId, mark: RunContent) -> Vec<Block> {
        let held = self.stranded.len();
        let page = self.first_page(note).unwrap_or(0) as usize;
        let left = self
            .doc
            .pages
            .get(page)
            .map_or(0.0, |p| p.setup.margins.left);
        let ctx = Ctx {
            left,
            ..Ctx::default()
        };
        let indent = self
            .note_label(note)
            .and_then(|m| self.doc.nodes[m].frames.first())
            .map(|f| f.1.x0 - left);
        self.in_note += 1;
        let entries = self.children(note, &ctx);
        self.in_note -= 1;
        let (mut blocks, _, _) = space::nested(entries, None, None, 0.0);
        if let Some(Block::Paragraph(p)) = blocks.first_mut() {
            if let Some(x) = indent.filter(|x| x.abs() >= 0.25) {
                p.props.indent = Some(Indent {
                    left: None,
                    right: None,
                    first: Some(if x >= 0.0 {
                        FirstLine::Indent(tw(x))
                    } else {
                        FirstLine::Hanging(tw(-x))
                    }),
                });
            }
            let text = p
                .content
                .iter()
                .find_map(|i| match i {
                    Inline::Run(r) if r.props.size.is_some() => Some(RunProps {
                        font: r.props.font.clone(),
                        size: r.props.size,
                        ..RunProps::default()
                    }),
                    _ => None,
                })
                .unwrap_or_default();
            p.content.insert(
                0,
                Inline::Run(Run {
                    props: RunProps {
                        vert: Some(VertAlign::Superscript),
                        ..text.clone()
                    },
                    content: vec![mark],
                }),
            );
            p.content.insert(
                1,
                Inline::Run(Run {
                    props: text,
                    content: vec![RunContent::Text(" ".into())],
                }),
            );
        }
        for inner in self.stranded.split_off(held) {
            let number = RunContent::Text(self.note_number(inner));
            blocks.extend(self.note_blocks(inner, number));
        }
        blocks
    }
}
