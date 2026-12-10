use std::collections::{HashMap, HashSet};

use crate::layout::{ItemKind, LayoutDoc, LineEnd, NodeId, NodeKind, ParStyle};
use crate::model::{
    AnchorFrom, Block, Blocks, BreakKind, Columns, Drawing, Frame, Inline, Line, ParProps,
    Paragraph, Placement, Row, Run, RunContent, RunProps, Spacing, Table, Toc, Twips,
};

use super::drawings::{EMU_PER_PT, emu};
use super::paragraph::style_of;
use super::{Ctx, Lower, spacer, tw};

/// Clears the page break before the first paragraph `blocks` set, in a
/// table's first cell when they open with a table, and whether they open
/// with anything.
pub(super) fn drop_opening_break(blocks: &mut [Block]) -> bool {
    match blocks.first_mut() {
        Some(Block::Paragraph(p)) => p.props.page_break_before = false,
        Some(Block::Table(t)) => {
            if let Some(cell) = t.rows.first_mut().and_then(|r| r.cells.first_mut())
                && !drop_opening_break(&mut cell.body.blocks)
            {
                cell.body.last.props.page_break_before = false;
            }
        }
        Some(Block::Toc(_)) => {}
        None => return false,
    }
    true
}

#[derive(Clone, Copy)]
pub(super) enum Prev {
    Baseline(u32, f64),
    Bottom(u32, f64),
}

impl Prev {
    pub(super) fn page(self) -> u32 {
        match self {
            Prev::Baseline(p, _) | Prev::Bottom(p, _) => p,
        }
    }

    pub(super) fn y(self) -> f64 {
        match self {
            Prev::Baseline(_, y) | Prev::Bottom(_, y) => y,
        }
    }
}

type StrideKey = (usize, i64, i64);

/// What makes paragraphs alike in the space Typst sets above them: the list
/// level they are numbered at, or else their heading level, their style's
/// size, leading and spacing, and their block's space above and below, in
/// hundredths of a point.
pub(super) type SpaceKey = (Option<(u32, u8)>, Option<u8>, [i64; 5]);

/// The face, size and leading a paragraph's first text is set in.
fn stride_key(doc: &LayoutDoc, n: NodeId) -> Option<StrideKey> {
    let t = doc.nodes[n]
        .lines
        .iter()
        .flat_map(|l| &l.items)
        .find_map(|r| match &doc.item(*r).kind {
            ItemKind::Text(t) => Some(t),
            _ => None,
        })?;
    let leading = style_of(doc, n).map_or(0.0, |s| s.leading);
    Some((
        t.font,
        (t.size * 100.0).round() as i64,
        (leading * 100.0).round() as i64,
    ))
}

/// The baseline strides after each of `lines` that wraps, to the next line
/// on its page, that can be a line pitch for text `size` tall: a stride under
/// half the size is one line read as two.
fn wrap_strides(lines: &[crate::layout::Line], size: f64) -> impl Iterator<Item = f64> + '_ {
    lines
        .windows(2)
        .filter(|w| matches!(w[0].end, LineEnd::Soft | LineEnd::Hyphenated))
        .filter(|w| w[0].page == w[1].page)
        .map(|w| w[1].baseline - w[0].baseline)
        .filter(move |s| *s >= 0.5 * size)
}

/// The usual baseline stride of paragraphs of one face, size and leading,
/// which sets the pitch of a paragraph that has no stride of its own.
pub(super) struct Strides<'a> {
    doc: &'a LayoutDoc,
    usual: HashMap<StrideKey, f64>,
}

impl<'a> Strides<'a> {
    /// The median stride per face, size and leading, over the wraps of
    /// paragraphs with two or more lines on one page. Lines Typst set apart,
    /// as a stack's children are, stand wherever the quill puts them, so
    /// their distance is no pitch.
    pub(super) fn new(doc: &'a LayoutDoc) -> Self {
        let mut all: HashMap<StrideKey, Vec<f64>> = HashMap::new();
        for n in 0..doc.nodes.len() {
            if !doc.nodes[n].kind.forms_paragraph() {
                continue;
            }
            let Some(key) = stride_key(doc, n) else {
                continue;
            };
            let size = key.1 as f64 / 100.0;
            all.entry(key)
                .or_default()
                .extend(wrap_strides(&doc.nodes[n].lines, size));
        }
        let usual = all
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, mut v)| {
                v.sort_by(f64::total_cmp);
                (k, v[v.len() / 2])
            })
            .collect();
        Strides { doc, usual }
    }

    /// A paragraph's exact line height: its own median stride; else, for a
    /// line with no stride of its own, the room Typst gives it between
    /// paragraphs, as far as its [`natural`](Self::natural) pitch, and never
    /// under the 1.2 em Word clips a tall glyph's top at.
    pub(super) fn pitch(
        &self,
        n: NodeId,
        lines: &[crate::layout::Line],
        style: Option<ParStyle>,
    ) -> f64 {
        let size = text_size(self.doc, lines);
        let natural = self.natural(n, lines, style);
        let mut strides: Vec<f64> = lines
            .windows(2)
            .filter(|w| w[0].page == w[1].page && !apart(&w[0], &w[1], natural))
            .map(|w| w[1].baseline - w[0].baseline)
            .filter(|s| *s >= 0.5 * size)
            .collect();
        if strides.is_empty() {
            return style
                .filter(|s| s.top_edge + s.bottom_edge > 0.0)
                .map_or(natural, |s| {
                    (s.spacing + s.edges(size)).max(1.2 * size).min(natural)
                });
        }
        strides.sort_by(f64::total_cmp);
        strides[strides.len() / 2]
    }

    /// The pitch of a wrapped line of paragraph `n`: the stride of paragraphs
    /// of its face, size and leading, else its style's leading plus its line
    /// box. A single line takes no leading in Typst, only the spacing between
    /// paragraphs, so where that is the smaller a pitch of the leading set
    /// each such line further down than the last.
    pub(super) fn natural(
        &self,
        n: NodeId,
        lines: &[crate::layout::Line],
        style: Option<ParStyle>,
    ) -> f64 {
        stride_key(self.doc, n)
            .and_then(|k| self.usual.get(&k).copied())
            .or_else(|| {
                style
                    .filter(|s| s.top_edge + s.bottom_edge > 0.0)
                    .map(|s| s.leading + s.edges(text_size(self.doc, lines)))
            })
            .unwrap_or(1.2 * text_size(self.doc, lines))
    }
}

/// The size of the first text among `lines`.
fn text_size(doc: &LayoutDoc, lines: &[crate::layout::Line]) -> f64 {
    lines
        .iter()
        .flat_map(|l| &l.items)
        .find_map(|r| match &doc.item(*r).kind {
            ItemKind::Text(t) => Some(t.size),
            _ => None,
        })
        .unwrap_or(11.0)
}

/// Whether `next` stands apart from `prev`, a line Typst did not wrap, more
/// than half a `pitch` further below it than a pitch, as a stack's children
/// with space between them do. Their distance is the quill's, not a pitch.
pub(super) fn apart(prev: &crate::layout::Line, next: &crate::layout::Line, pitch: f64) -> bool {
    prev.end == LineEnd::Forced
        && prev.page == next.page
        && next.baseline - prev.baseline > 1.5 * pitch
}

/// Where a section's blocks start to be set in other columns, and in which.
pub(super) type Cuts = Vec<(usize, Option<Columns>)>;

/// What lowering yields, in reading order: the blocks of a scope and what
/// they ask of their neighbours, which [`Flow`] settles in one pass.
#[derive(Clone)]
pub(super) enum Entry {
    /// A paragraph and where its lines sit.
    Par(Paragraph, Placed),
    /// A table and where its rows sit.
    Table(Table, Rows),
    /// A table of contents whose entries are the paragraphs these set.
    Toc(Toc, Vec<Entry>),
    /// No page break between the block before and the one after.
    Keep,
    /// A fractional spacing: the block after takes no measure of the gap
    /// above it, whose height is the room Typst's page break left.
    Fill,
    /// A negative spacing the quill writes pulls the next paragraph or
    /// table up by this much.
    Pull(f64),
    /// A page break before the next paragraph or table on a later page.
    Break,
    /// An object placed on a page, waiting for a paragraph there to be
    /// anchored in.
    Drawing(u32, Drawing),
    /// A shape drawn in the body's flow, anchored in the paragraph it
    /// waits for when that starts on its page, so it moves with the text.
    Flowing(u32, Drawing),
    /// A child of the flow begins, on this page when it has one.
    Child(Option<u32>),
    /// A node's children begin.
    Open,
    /// They end, with the keeps the node puts on their paragraphs.
    Close(Hold),
    /// The entries after it belong to this section of the body.
    Section(usize),
    /// The blocks after it, up to the next of these, are set in these
    /// columns, or in one where it gives none: Word sets them in a
    /// continuous section of their own.
    Columns(Option<Columns>),
}

/// Where a paragraph's lines sit.
#[derive(Clone)]
pub(super) struct Placed {
    pub(super) page: u32,
    pub(super) baseline: f64,
    pub(super) pitch: f64,
    pub(super) key: Option<SpaceKey>,
    /// Its style's space above, for a paragraph with no measure of its own.
    pub(super) spacing: f64,
    /// A picture, whose line Word sizes to it.
    pub(super) object: bool,
    /// A rule, whose space above runs from the descent of the line before.
    pub(super) rule: bool,
    pub(super) end: Prev,
    /// Where its last line box ends, which the gap above a table after it
    /// is measured from.
    pub(super) bottom: Option<(u32, f64)>,
    /// It holds drawings anchored at offsets from the top of its line box,
    /// which its space before moves down.
    pub(super) anchored: bool,
    /// It continues the line of the paragraph before, whose mark is hidden,
    /// so it takes no space above.
    pub(super) joined: bool,
    /// The page and height where the top of the bottom line of the box
    /// framing it stands.
    pub(super) under: Option<(u32, f64)>,
    /// How far the ink of its one line reaches above its baseline, zero
    /// where it has more lines or none is known.
    pub(super) ink: f64,
}

impl Placed {
    /// Where its first line box starts.
    fn top(&self) -> f64 {
        self.baseline - if self.object { 1.0 } else { 0.8 } * self.pitch
    }
}

/// Where a table's rows sit.
#[derive(Clone)]
pub(super) struct Rows {
    /// The page of its first row and where the first line box in it starts.
    pub(super) top: Option<(u32, f64)>,
    /// Its first cell opens with a paragraph, which takes a page break.
    pub(super) opens: bool,
    /// The page of its last row and where Word ends it.
    pub(super) end: Option<(u32, f64)>,
}

/// The keeps a node puts on the paragraphs of its children.
#[derive(Clone, Copy)]
pub(super) enum Hold {
    None,
    /// A block that does not break keeps each paragraph's lines together
    /// and with the next, and each table row whole and with the next; a
    /// sticky one keeps its last with what follows.
    Block {
        sticky: bool,
        breakable: bool,
    },
    /// A figure keeps all but its last with the next.
    Figure,
}

impl Hold {
    fn apply(self, blocks: &mut [Block]) {
        let count = blocks.len();
        for (i, b) in blocks.iter_mut().enumerate() {
            let last = i + 1 == count;
            let p = match b {
                Block::Paragraph(p) => p,
                Block::Table(t) => {
                    match self {
                        Hold::Block {
                            breakable: false,
                            sticky,
                        } => keep_whole(t, !last || sticky),
                        Hold::Block { sticky: true, .. } if last => keep_last(t),
                        Hold::Figure if !last => keep_last(t),
                        _ => {}
                    }
                    continue;
                }
                _ => continue,
            };
            match self {
                Hold::None => {}
                Hold::Block { sticky, breakable } => {
                    p.props.keep_lines |= !breakable;
                    if (last && sticky) || (!last && !breakable) {
                        p.props.keep_next = Some(true);
                    }
                }
                Hold::Figure if !last => p.props.keep_next = Some(true),
                Hold::Figure => {}
            }
        }
    }
}

/// Holds a table's rows on one page, each kept whole and with the next, and
/// its last with what follows when `through`. Word keeps a table together only
/// through its cells' paragraphs.
fn keep_whole(t: &mut Table, through: bool) {
    let count = t.rows.len();
    for (i, row) in t.rows.iter_mut().enumerate() {
        row.props.cant_split = true;
        if i + 1 < count || through {
            keep_row(row);
        }
    }
}

/// Keeps a table's last row with what follows it.
fn keep_last(t: &mut Table) {
    if let Some(row) = t.rows.last_mut() {
        keep_row(row);
    }
}

fn keep_row(row: &mut Row) {
    for cell in &mut row.cells {
        for b in &mut cell.body.blocks {
            if let Block::Paragraph(p) = b {
                p.props.keep_next = Some(true);
            }
        }
        cell.body.last.props.keep_next = Some(true);
    }
}

/// Paragraph properties for lines at `pitch`: an exact line height, none for
/// a picture, and the space above, which [`Flow`] sets.
pub(super) fn line_props(pitch: f64, object: bool) -> ParProps {
    ParProps {
        spacing: Some(Spacing {
            before: None,
            after: None,
            line: (!object).then_some(Line::Exact(tw(pitch))),
        }),
        ..ParProps::default()
    }
}

/// A section's `body` split where `cuts` start other columns, each part
/// with its columns, the first with `own`; a part that holds no block is
/// left out. The space above the first block of a part is the space after
/// the paragraph that ends the part before it, a spacer of that height when
/// a table ends it, then a paragraph one twip tall for the break, since
/// LibreOffice drops an empty paragraph that holds a section's break: Word
/// sets a paragraph's space before in the first column alone, and the
/// paragraph that ends a section holds its break. A part that ends in a
/// table closes with a paragraph one twip tall, which a full page or column
/// still holds.
pub(super) fn split_columns(
    mut body: Vec<Block>,
    own: Option<Columns>,
    cuts: &[(usize, Option<Columns>)],
) -> Vec<(Blocks, Option<Columns>)> {
    let mut parts: Vec<(Vec<Block>, Option<Columns>)> = Vec::new();
    let mut push = |part: Vec<Block>, columns| match parts.last_mut() {
        Some((last, c)) if *c == columns => last.extend(part),
        _ if part.is_empty() => {}
        _ => parts.push((part, columns)),
    };
    let mut columns = own;
    let mut taken = 0;
    for &(at, next) in cuts {
        let rest = body.split_off(at.saturating_sub(taken).min(body.len()));
        taken = at.max(taken);
        push(std::mem::replace(&mut body, rest), columns);
        columns = next;
    }
    push(body, columns);
    if parts.is_empty() {
        parts.push((Vec::new(), own));
    }
    for k in 1..parts.len() {
        let gap = match parts[k].0.first_mut() {
            Some(Block::Paragraph(p)) => p
                .props
                .spacing
                .as_mut()
                .and_then(|s| s.before.replace(0))
                .unwrap_or(0),
            _ => 0,
        };
        let before = &mut parts[k - 1].0;
        match before.last_mut() {
            Some(Block::Paragraph(p)) => {
                let spacing = p.props.spacing.get_or_insert_with(Spacing::default);
                spacing.after = Some(spacing.after.unwrap_or(0) + gap);
            }
            _ if gap > 0 => {
                before.push(Block::Paragraph(spacer(gap)));
                before.push(Block::Paragraph(spacer(1)));
            }
            _ => {}
        }
    }
    parts
        .into_iter()
        .map(|(mut blocks, columns)| {
            if !matches!(blocks.last(), None | Some(Block::Paragraph(_))) {
                blocks.push(Block::Paragraph(spacer(1)));
            }
            (Blocks::from_blocks(blocks), columns)
        })
        .collect()
}

/// The section of `groups` that holds `page`.
pub(super) fn section_of(groups: &[Vec<usize>], page: u32) -> usize {
    groups
        .iter()
        .position(|g| g.contains(&(page as usize)))
        .unwrap_or(0)
}

/// The document body's pages and the space above a paragraph Typst put at a
/// page top, by what paragraphs are alike in.
#[derive(Clone, Copy)]
struct Body<'a> {
    doc: &'a LayoutDoc,
    groups: &'a [Vec<usize>],
    usual: &'a HashMap<SpaceKey, f64>,
}

/// One pass over a scope's entries that decides what depends on a
/// neighbour: the space above each paragraph, the gap above a table, keeps,
/// page breaks, and the paragraph each drawing is anchored in. A cell, text
/// box or footnote has no body: space above only from what stands above on
/// its page, and no page break. A cell's drawings are anchored in its own
/// paragraphs; a text box's or footnote's are left to the scope around it.
/// How far the twips each gap and line is rounded to can add up to on a
/// page.
const ROUNDING: f64 = 1.0;

struct Flow<'a> {
    body: Option<Body<'a>>,
    /// The left edge of the cell whose drawings are anchored in it.
    cell: Option<f64>,
    /// The last paragraph set: its place among the blocks, its page and
    /// where it starts, above its space before.
    line: Option<(usize, u32, f64)>,
    /// The page of the last block set, when it is a paragraph of one line.
    lone: Option<u32>,
    bodies: Vec<Vec<Block>>,
    section: usize,
    /// Where the blocks of each open node begin in the section's body.
    scopes: Vec<usize>,
    prev: Option<Prev>,
    /// Where the last paragraph or table ends, for the gap above a table.
    bottom: Option<(u32, f64)>,
    /// A page break waits for the next paragraph or table.
    broken: bool,
    /// The lowest block ended since columns last changed, which the block
    /// after columns follows, whichever column ended last.
    deepest: Option<Prev>,
    /// The flow is in a columns block, where a paragraph that starts no
    /// lower than the one before starts the next column.
    columned: bool,
    /// The lowest line box bottom ended since columns last changed.
    deepest_bottom: Option<(u32, f64)>,
    /// A fractional spacing stands above the next paragraph or table.
    fill: bool,
    pending: Vec<(u32, Drawing)>,
    /// The z order of each waiting drawing that moves with the flow.
    flowing: HashSet<u32>,
    /// The space above each paragraph that follows a paragraph on its page.
    measured: HashMap<SpaceKey, Vec<f64>>,
    /// How far the last paragraph's line box reaches below its baseline.
    descent: f64,
    /// Per section, where its blocks start to be set in other columns, and
    /// in which.
    cuts: Vec<Cuts>,
    /// The space above the last block that Word could not take because it
    /// was negative, on its page, which the next gap there gives back.
    owed: Option<(u32, f64)>,
    /// How far negative spacings the quill writes pull the next block up.
    pulled: f64,
    /// The room above the first block that it may rise into, as a cell's
    /// top margin gives, and how far it rose.
    room: f64,
    lifted: f64,
    /// The page the body last set a paragraph on, the paragraphs there with
    /// space above them by their place among the section's blocks, and how
    /// much of that space was given up so Word ends the page within it.
    /// A fractional spacing the page left out sets what follows higher than
    /// Typst does, so nothing there is given up.
    gaps: Option<(usize, u32, Vec<usize>, f64, bool)>,
}

/// The blocks of each section's body, and how many of its first blocks span
/// its columns. The entries are spaced twice: a paragraph Typst put at a page
/// top takes the median space above the paragraphs alike in it that the
/// first pass measured.
pub(super) fn body(
    doc: &LayoutDoc,
    groups: &[Vec<usize>],
    entries: Vec<Entry>,
) -> Vec<(Vec<Block>, Cuts)> {
    let none = HashMap::new();
    let usual: HashMap<SpaceKey, f64> = Flow::new(
        Some(Body {
            doc,
            groups,
            usual: &none,
        }),
        groups.len(),
    )
    .run(entries.clone())
    .measured
    .into_iter()
    .map(|(k, mut v)| {
        v.sort_by(f64::total_cmp);
        (k, v[v.len() / 2])
    })
    .collect();
    let body = Body {
        doc,
        groups,
        usual: &usual,
    };
    let flow = Flow::new(Some(body), groups.len()).run(entries);
    flow.bodies.into_iter().zip(flow.cuts).collect()
}

/// The blocks of a cell, text box or footnote, and its drawings with their
/// pages when `cell` does not give the left edge of a cell to anchor them
/// in. A paragraph takes the space above it from the one before it on its
/// page, the first from where its scope's text starts when `top` gives that.
pub(super) fn nested(
    entries: Vec<Entry>,
    top: Option<(u32, f64)>,
    cell: Option<f64>,
    room: f64,
) -> (Vec<Block>, Vec<(u32, Drawing)>, f64) {
    let mut flow = Flow::new(None, 1);
    flow.cell = cell;
    flow.room = room;
    flow.prev = top.map(|(page, y)| Prev::Bottom(page, y));
    let mut flow = flow.run(entries);
    (
        flow.bodies.pop().unwrap_or_default(),
        flow.pending,
        flow.lifted,
    )
}

/// `drawings` with their offsets counted from a cell's `left` edge and the
/// `top` of the paragraph they are anchored in.
fn in_cell(mut drawings: Vec<(u32, Drawing)>, left: f64, top: f64) -> Vec<(u32, Drawing)> {
    for (_, d) in &mut drawings {
        if let Placement::Anchor(a) = &mut d.placement {
            a.x -= emu(left);
            a.y -= emu(top);
            a.from = AnchorFrom::Paragraph;
        }
    }
    drawings
}

/// Moves the drawings anchored in `p` down by its space before, `before`
/// twips, which Word counts their offsets from above.
fn lower_anchors(p: &mut Paragraph, before: Twips) {
    for c in &mut p.content {
        let Inline::Run(run) = c else { continue };
        for rc in &mut run.content {
            if let RunContent::Drawing(Drawing {
                placement: Placement::Anchor(a),
                ..
            }) = rc
            {
                a.y += emu(before as f64 / 20.0);
            }
        }
    }
}

fn drawing_run(drawings: Vec<(u32, Drawing)>) -> Inline {
    Inline::Run(Run {
        props: RunProps::default(),
        content: drawings
            .into_iter()
            .map(|(_, d)| RunContent::Drawing(d))
            .collect(),
    })
}

impl<'a> Flow<'a> {
    fn new(body: Option<Body<'a>>, sections: usize) -> Self {
        Flow {
            body,
            cell: None,
            line: None,
            bodies: vec![Vec::new(); sections.max(1)],
            section: 0,
            scopes: Vec::new(),
            prev: None,
            bottom: None,
            broken: false,
            deepest: None,
            columned: false,
            deepest_bottom: None,
            fill: false,
            pending: Vec::new(),
            flowing: HashSet::new(),
            measured: HashMap::new(),
            descent: 0.0,
            cuts: vec![Vec::new(); sections.max(1)],
            owed: None,
            pulled: 0.0,
            room: 0.0,
            gaps: None,
            lifted: 0.0,
            lone: None,
        }
    }

    fn run(mut self, entries: Vec<Entry>) -> Self {
        for e in entries {
            self.entry(e);
        }
        if self.anchors() {
            self.flush(None);
        }
        // A break with nothing after it still starts the page Typst prints.
        let last = self.body.map(|b| b.doc.pages.len() as u32);
        if let (true, Some(prev), Some(pages)) = (self.broken, self.prev, last)
            && prev.page() + 1 < pages
        {
            let mut p = Paragraph::default();
            p.props.page_break_before = true;
            self.out().push(Block::Paragraph(p));
        }
        self
    }

    fn out(&mut self) -> &mut Vec<Block> {
        &mut self.bodies[self.section]
    }

    /// Whether the scope anchors its drawings in its own paragraphs.
    fn anchors(&self) -> bool {
        self.body.is_some() || self.cell.is_some()
    }

    fn entry(&mut self, e: Entry) {
        if matches!(e, Entry::Columns(_))
            && let (Some(deep), Some(prev)) = (self.deepest.take(), self.prev)
            && deep.page() == prev.page()
            && deep.y() > prev.y()
        {
            self.prev = Some(deep);
        }
        if matches!(e, Entry::Columns(_))
            && let (Some(deep), Some(bottom)) = (self.deepest_bottom.take(), self.bottom)
            && deep.0 == bottom.0
            && deep.1 > bottom.1
        {
            self.bottom = Some(deep);
        }
        self.entry_at(e);
        if let Some(bottom) = self.bottom
            && self.deepest_bottom.is_none_or(|d| bottom > d)
        {
            self.deepest_bottom = Some(bottom);
        }
        if let Some(prev) = self.prev
            && self
                .deepest
                .is_none_or(|d| (prev.page(), prev.y()) > (d.page(), d.y()))
        {
            self.deepest = Some(prev);
        }
    }

    fn entry_at(&mut self, e: Entry) {
        match e {
            Entry::Par(p, at) => self.paragraph(p, at),
            Entry::Table(t, rows) => self.table(t, rows),
            Entry::Toc(mut toc, entries) => {
                let start = self.out().len();
                for e in entries {
                    self.entry(e);
                }
                toc.entries = self
                    .out()
                    .drain(start..)
                    .filter_map(|b| match b {
                        Block::Paragraph(p) => Some(p),
                        _ => None,
                    })
                    .collect();
                if !toc.entries.is_empty() {
                    self.out().push(Block::Toc(toc));
                }
            }
            Entry::Keep => match self.out().last_mut() {
                Some(Block::Paragraph(p)) => p.props.keep_next = Some(true),
                Some(Block::Table(t)) => keep_last(t),
                _ => {}
            },
            Entry::Fill => self.fill = true,
            Entry::Pull(by) => self.pulled += by,
            Entry::Break => {
                self.broken |= self.body.is_some();
                self.fill = false;
            }
            Entry::Drawing(page, d) => self.pending.push((page, d)),
            Entry::Flowing(page, d) => {
                if let Placement::Anchor(a) = d.placement {
                    self.flowing.insert(a.z);
                }
                self.pending.push((page, d));
            }
            Entry::Child(page) => {
                if self.anchors() {
                    self.flush(page);
                }
            }
            Entry::Open => {
                let start = self.out().len();
                self.scopes.push(start);
            }
            Entry::Close(hold) => {
                let start = self.scopes.pop().unwrap_or(0);
                if let Some(left) = self.cell {
                    self.close_cell_node(start, left);
                }
                hold.apply(&mut self.out()[start..]);
            }
            Entry::Section(s) => self.section = s,
            Entry::Columns(columns) => {
                self.columned = columns.is_some();
                let at = self.bodies[self.section].len();
                self.cuts[self.section].push((at, columns));
            }
        }
    }

    /// A spacer the block after it needs, which belongs to the node around
    /// the open nodes that hold nothing yet.
    fn separate(&mut self, height: Twips) {
        let len = self.out().len();
        for s in self.scopes.iter_mut().rev().take_while(|s| **s == len) {
            *s += 1;
        }
        self.out().push(Block::Paragraph(spacer(height)));
    }

    /// The page break and the waiting drawings a paragraph on `page` opens
    /// with: those of its page or an earlier one, since Word draws a drawing
    /// on the page its paragraph starts on, so one for a later page waits
    /// for a paragraph that starts there.
    fn open(&mut self, p: &mut Paragraph, page: u32, top: Option<f64>) {
        if self.broken && self.prev.is_some_and(|q| q.page() < page) {
            p.props.page_break_before = true;
        }
        self.broken = false;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|d| d.0 <= page);
        self.pending = later;
        if !due.is_empty() {
            let here = self.with_flow(due, page, top);
            p.content.insert(0, drawing_run(here));
        }
    }

    /// `drawings`, those drawn in the flow on `page` counted down from
    /// `top`, the top of the paragraph they are anchored in, when it has
    /// one; the rest stay where they sit on their page.
    fn with_flow(
        &mut self,
        mut drawings: Vec<(u32, Drawing)>,
        page: u32,
        top: Option<f64>,
    ) -> Vec<(u32, Drawing)> {
        for (p, d) in &mut drawings {
            if let Placement::Anchor(a) = &mut d.placement
                && self.flowing.remove(&a.z)
                && *p == page
                && let Some(top) = top
            {
                a.y -= emu(top);
                a.from = AnchorFrom::PageParagraph;
            }
        }
        drawings
    }

    fn before(&mut self, at: &Placed) -> f64 {
        if std::mem::take(&mut self.fill) {
            return if self.broken {
                0.0
            } else {
                self.unmeasured(at)
            };
        }
        match self.prev {
            Some(Prev::Baseline(p, y)) if p == at.page => {
                let gap = at.baseline - y - at.pitch;
                if let Some(key) = at.key {
                    self.measured.entry(key).or_default().push(gap);
                }
                gap
            }
            Some(Prev::Bottom(p, y)) if p == at.page => at.baseline - y - 0.8 * at.pitch,
            _ => match self.body {
                Some(body) => self.across(body, at),
                None => 0.0,
            },
        }
    }

    /// The space Word takes for a `gap` on `page`: the gap less what the
    /// block above it still owes, never below zero. What it cannot give
    /// back is owed by the next gap on the page, so a block Typst sets
    /// closer than Word's line model allows does not push down the rest.
    /// A negative spacing the quill writes is never owed: Word drops it.
    fn settle_owed(&mut self, page: u32, gap: f64) -> f64 {
        let owed = match self.owed.take() {
            Some((p, owed)) if p == page => owed,
            _ => 0.0,
        };
        let pulled = std::mem::take(&mut self.pulled);
        let gap = gap - owed;
        let lift = (-gap - pulled).clamp(0.0, std::mem::take(&mut self.room));
        self.lifted += lift;
        let gap = gap + lift;
        let short = -gap - pulled;
        if short > 0.0 {
            self.owed = Some((page, short));
        }
        gap.max(0.0)
    }

    /// Gives back what the gap above one-line paragraph `p` in a cell or
    /// text box owes from its exact line, where no gap can: Word sets the baseline four fifths of
    /// the way down an exact line, so a shorter line raises it, as far as
    /// its ink still clears the line's top. Typst sets such a line closer
    /// than its pitch where a negative inset or leading pulls it up. Space
    /// after keeps the paragraph's bottom where the table's row counts on.
    /// A framed paragraph keeps its line, since its frame's padding places it.
    fn shrink_owed(&mut self, p: &mut Paragraph, at: &Placed) {
        let Some((page, short)) = self.owed else {
            return;
        };
        let Some(Line::Exact(h)) = p.props.spacing.as_ref().and_then(|s| s.line) else {
            return;
        };
        if self.body.is_some()
            || page != at.page
            || at.ink <= 0.0
            || at.object
            || at.rule
            || p.props.frame.is_some()
        {
            return;
        }
        let height = f64::from(h) / 20.0;
        let floor = (at.ink / 0.8).max(1.0);
        let cut = (short / 0.8).min(height - floor);
        if cut < 0.5 {
            return;
        }
        let left = short - 0.8 * cut;
        let under = 0.2 * cut - left;
        if let Some(s) = p.props.spacing.as_mut() {
            s.line = Some(Line::Exact(tw(height - cut)));
            if under > 0.0 {
                s.after = Some(s.after.unwrap_or(0) + tw(under));
            }
        }
        self.owed = (under < 0.0).then_some((page, -under));
    }

    /// The space above a paragraph with nothing above it on its page.
    fn across(&self, body: Body, at: &Placed) -> f64 {
        match self.prev {
            Some(_) if !self.broken => self.unmeasured(at),
            _ => {
                let top = body.doc.pages[at.page as usize].setup.margins.top;
                at.baseline - top - 0.8 * at.pitch
            }
        }
    }

    /// The space above a paragraph that has no measure of it: that of the
    /// paragraphs alike in it, in the body or else so far in this scope,
    /// else its style's.
    fn unmeasured(&self, at: &Placed) -> f64 {
        let Some(key) = at.key else {
            return at.spacing;
        };
        let here = || {
            let mut v = self.measured.get(&key)?.clone();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied()
        };
        self.body
            .and_then(|body| body.usual.get(&key).copied())
            .or_else(here)
            .unwrap_or(at.spacing)
    }

    fn paragraph(&mut self, mut p: Paragraph, at: Placed) {
        if self.cell.is_some() {
            self.flush(Some(at.page));
        }
        // A one-line paragraph set on a picture's page, as a letter's closing
        // above its signature is, keeps with the picture.
        let picture = !p.content.is_empty()
            && p.content.iter().all(|c| {
                matches!(c, Inline::Run(r) if r.content.iter().all(|k| matches!(k, RunContent::Drawing(_))))
            });
        if picture && std::mem::take(&mut self.lone) == Some(at.page) {
            if let Some(Block::Paragraph(prev)) = self.out().last_mut() {
                prev.props.keep_next = Some(true);
            }
        }
        self.lone = match at.end {
            Prev::Baseline(page, y)
                if !picture && !at.object && page == at.page && (y - at.baseline).abs() < 0.01 =>
            {
                Some(page)
            }
            _ => None,
        };
        let display = p
            .content
            .iter()
            .any(|c| matches!(c, Inline::Math(m) if m.display.is_some()));
        let filled = self.fill;
        let column = matches!(p.content.first(),
            Some(Inline::Run(r)) if r.content.first() == Some(&RunContent::Break(BreakKind::Column)))
            || self.columned
                && !at.joined
                && self
                    .prev
                    .is_some_and(|q| q.page() == at.page && at.baseline < q.y() + 0.5);
        if column {
            self.owed = None;
        }
        let before = if at.joined || column {
            0.0
        } else {
            self.before(&at)
        };
        let before = if column {
            0.0
        } else if at.rule {
            match self.prev {
                Some(Prev::Baseline(p, _)) if p == at.page => before - self.descent,
                _ => before,
            }
        } else if at.object && !display {
            match self.prev {
                Some(Prev::Baseline(p, _)) if p == at.page => before - self.descent,
                _ => before - 0.2 * at.pitch,
            }
        } else if at.object {
            before.max(0.0) - 0.2 * at.pitch
        } else {
            match self.prev {
                Some(Prev::Baseline(p, _)) if p == at.page && !at.joined => {
                    before + 0.2 * at.pitch - self.descent
                }
                _ => before,
            }
        };
        self.descent = if at.object || at.rule {
            0.0
        } else {
            0.2 * at.pitch
        };
        self.reach_under(&mut p, &at);
        let before = before - self.frame_edges(&p);
        let before = match at.joined || column {
            true => 0,
            false => tw(self.settle_owed(at.page, before)),
        };
        self.shrink_owed(&mut p, &at);
        let spacing = p.props.spacing.get_or_insert_with(Spacing::default);
        match display {
            true => {
                spacing.before = Some(0);
                spacing.line = Some(Line::AtLeast(before + tw(at.pitch)));
            }
            false => spacing.before = Some(before),
        }
        if at.anchored {
            lower_anchors(&mut p, before);
        }
        let top = at.top() - before as f64 / 20.0;
        self.bottom = at.bottom.or(self.bottom);
        if self.body.is_some() {
            self.open(&mut p, at.page, Some(top));
        } else if let Some(left) = self.cell {
            let here = self.waiting_on(at.page);
            if !here.is_empty() {
                p.content.insert(0, drawing_run(in_cell(here, left, top)));
            }
        }
        self.prev = Some(at.end);
        self.line = Some((self.out().len(), at.page, top));
        let index = self.out().len();
        self.out().push(Block::Paragraph(p));
        if !display && !at.object {
            self.fit_page(index, &at, filled);
        }
    }

    /// Typst ends a page's last line at its baseline, and Word an exact
    /// line 0.2 of its height below that, so a page Typst fills to its
    /// bottom margin overflows by that much in Word and its last line
    /// moves to the next page. The overflow comes out of the largest
    /// space above a paragraph on the page.
    fn fit_page(&mut self, index: usize, at: &Placed, filled: bool) {
        let Some(body) = self.body.filter(|_| self.cell.is_none()) else {
            return;
        };
        let Prev::Baseline(page, baseline) = at.end else {
            return;
        };
        let section = self.section;
        let gaps = match &mut self.gaps {
            Some((s, p, gaps, shaved, loose)) if *s == section && *p == at.page => {
                (gaps, shaved, loose)
            }
            slot => {
                let (_, _, gaps, shaved, loose) =
                    slot.insert((section, at.page, Vec::new(), 0.0, false));
                (gaps, shaved, loose)
            }
        };
        gaps.0.push(index);
        *gaps.2 |= filled;
        if page != at.page || *gaps.2 || self.columned {
            return;
        }
        let setup = &body.doc.pages[page as usize];
        let limit = setup.size[1] - setup.setup.margins.bottom;
        let over = baseline + 0.2 * at.pitch - limit - *gaps.1;
        if over <= 0.0 || baseline > limit + 0.5 {
            return;
        }
        let blocks = &mut self.bodies[section];
        let widest = gaps
            .0
            .iter()
            .filter_map(|&i| match blocks.get(i) {
                Some(Block::Paragraph(p)) => Some((i, p.props.spacing?.before?)),
                _ => None,
            })
            .max_by_key(|&(_, before)| before);
        let Some((i, before)) = widest else {
            return;
        };
        let cut = tw(over + ROUNDING).min(before);
        if let Some(Block::Paragraph(p)) = blocks.get_mut(i)
            && let Some(spacing) = p.props.spacing.as_mut()
        {
            spacing.before = Some(before - cut);
            *gaps.1 += cut as f64 / 20.0;
        }
    }

    /// Anchors the drawings a cell's node holds after its last paragraph,
    /// as a heading's underline, in that paragraph when it starts on their
    /// page, so they go where it goes.
    fn close_cell_node(&mut self, start: usize, left: f64) {
        let Some((i, page, top)) = self.line else {
            return;
        };
        if i < start || i + 1 != self.out().len() {
            return;
        }
        let here = self.waiting_on(page);
        if here.is_empty() {
            return;
        }
        if let Some(Block::Paragraph(p)) = self.out().last_mut() {
            p.content.insert(0, drawing_run(in_cell(here, left, top)));
        }
    }

    /// Takes the drawings waiting for a paragraph on `page`.
    fn waiting_on(&mut self, page: u32) -> Vec<(u32, Drawing)> {
        let (here, rest) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|d| d.0 == page);
        self.pending = rest;
        here
    }

    /// A cell's drawings waiting on `page`, anchored in its last paragraph
    /// when that starts there, else in a 1 pt paragraph of their own under
    /// what stands above them on the page, or where the first of them sits
    /// when nothing does.
    fn settle(&mut self, page: u32, left: f64) {
        let here = self.waiting_on(page);
        let at = self.out().len();
        match (self.line, self.out().last_mut()) {
            (Some((i, p, top)), Some(Block::Paragraph(last))) if i + 1 == at && p == page => {
                last.content
                    .insert(0, drawing_run(in_cell(here, left, top)));
            }
            _ => {
                let top = match self.prev {
                    Some(Prev::Baseline(p, y)) if p == page => y + self.descent,
                    Some(Prev::Bottom(p, y)) if p == page => y,
                    _ => here
                        .iter()
                        .filter_map(|(_, d)| match d.placement {
                            Placement::Anchor(a) => Some(a.y as f64 / EMU_PER_PT),
                            Placement::Inline => None,
                        })
                        .reduce(f64::min)
                        .unwrap_or_default(),
                };
                let mut anchor = spacer(20);
                anchor.content.push(drawing_run(in_cell(here, left, top)));
                self.prev = Some(Prev::Bottom(page, top + 1.0));
                self.descent = 0.0;
                self.line = Some((at, page, top));
                self.out().push(Block::Paragraph(anchor));
            }
        }
    }

    /// Pads the bottom of `p`'s frame, and of the frames equal to it just
    /// above, so Word draws its line where Typst does: Word measures the
    /// padding from the last line box, which reaches below Typst's text.
    fn reach_under(&mut self, p: &mut Paragraph, at: &Placed) {
        let (Some(f), Some((page, y)), Some((last, bottom))) =
            (p.props.frame.as_mut(), at.under, at.bottom)
        else {
            return;
        };
        if page != last {
            return;
        }
        let pad = ((y - bottom).round().max(0.0) as u32).min(31);
        let own = f.clone();
        f.bottom = pad;
        for b in self.out().iter_mut().rev() {
            match b {
                Block::Paragraph(q)
                    if q.props.frame.as_ref().is_some_and(|g| {
                        Frame {
                            bottom: own.bottom,
                            ..g.clone()
                        } == own
                    }) =>
                {
                    if let Some(g) = q.props.frame.as_mut() {
                        g.bottom = pad;
                    }
                }
                _ => break,
            }
        }
    }

    /// The height Word gives the frame edges between the block before and
    /// `p`: the bottom of a frame that ends there and the top of one that
    /// begins, none inside the one box Word draws around equal frames.
    fn frame_edges(&mut self, p: &Paragraph) -> f64 {
        let edge = |f: &Option<Frame>, side: usize| f.as_ref().map_or(0.0, |f| f.edge(side));
        let sides = |p: &Paragraph| p.props.indent.map(|i| (i.left, i.right));
        let above = match self.out().last() {
            Some(Block::Paragraph(q)) => Some(q),
            _ => None,
        };
        match above {
            Some(q) if q.props.frame == p.props.frame && sides(q) == sides(p) => 0.0,
            Some(q) => edge(&q.props.frame, 2) + edge(&p.props.frame, 0),
            None => edge(&p.props.frame, 0),
        }
    }

    /// A table in the flow: the paragraph before it takes the gap above it
    /// as space after, or a spacer of that height stands for it after a
    /// table or contents, and a spacer separates two tables Word would join. In a
    /// cell, the drawings waiting for a paragraph are anchored above it, so
    /// a height Word gives the table differently does not move them.
    fn table(&mut self, mut t: Table, rows: Rows) {
        if self.cell.is_some() {
            self.flush(None);
        }
        let gap = match (rows.top, self.bottom) {
            _ if std::mem::take(&mut self.fill) => None,
            (Some((page, first)), Some((p, bottom))) if p == page && t.props.float.is_none() => {
                Some(tw(self.settle_owed(page, first - bottom)))
            }
            _ => None,
        };
        if let Some(gap) = gap {
            match self.out().last_mut() {
                Some(Block::Paragraph(p)) => {
                    p.props.spacing.get_or_insert_with(Spacing::default).after = Some(gap);
                }
                Some(_) => {
                    self.separate(gap);
                    if self.cell.is_none()
                        && !self.pending.is_empty()
                        && let Some((page, bottom)) = self.bottom
                    {
                        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
                            .into_iter()
                            .partition(|d| d.0 <= page);
                        self.pending = later;
                        let here = self.with_flow(due, page, Some(bottom));
                        if !here.is_empty()
                            && let Some(Block::Paragraph(p)) = self.out().last_mut()
                        {
                            p.content.insert(0, drawing_run(here));
                        }
                    }
                }
                None => {}
            }
        }
        if let Some(body) = self.body {
            let forced = self.broken
                && match (self.prev, rows.top) {
                    (Some(p), Some((q, _))) => p.page() < q,
                    _ => false,
                };
            // A table that opens the body or a page a break starts keeps the
            // space Typst sets above it from the top margin.
            let above = match rows.top {
                Some((page, first))
                    if gap.is_none() && (self.prev.is_none() || forced && rows.opens) =>
                {
                    let top = body.doc.pages[page as usize].setup.margins.top;
                    Some(tw(first - top)).filter(|g| *g > 20)
                }
                _ => None,
            };
            self.broken = false;
            if let Some(above) = above {
                self.separate(above);
                if forced && let Some(Block::Paragraph(p)) = self.out().last_mut() {
                    p.props.page_break_before = true;
                }
            } else if forced && rows.opens {
                if let Some(cell) = t.rows.first_mut().and_then(|r| r.cells.first_mut()) {
                    let body = &mut cell.body;
                    match body.blocks.first_mut() {
                        Some(Block::Paragraph(p)) => p.props.page_break_before = true,
                        _ => body.last.props.page_break_before = true,
                    }
                }
            }
        }
        if matches!(self.out().last(), Some(Block::Table(_))) {
            self.separate(0);
        }
        self.lone = None;
        self.out().push(Block::Table(t));
        if let Some((page, bottom)) = rows.end {
            self.prev = Some(Prev::Bottom(page, bottom));
            self.bottom = rows.end;
        }
    }

    /// The drawings waiting for a paragraph on an earlier page than
    /// `before` (or any, with none), set on that page: on the last paragraph
    /// of the node being lowered, or of the section at the top level, when
    /// it ends there, else on a 1 pt paragraph of their own, which the next
    /// page breaks after when it stands for a page with no flow.
    fn flush(&mut self, before: Option<u32>) {
        let Some(&(page, _)) = self.pending.first() else {
            return;
        };
        if before.is_some_and(|q| q <= page) {
            return;
        }
        if let Some(left) = self.cell {
            self.settle(page, left);
            return self.flush(before);
        }
        let (section, start) = match (self.scopes.last(), self.body) {
            (Some(&start), _) => (self.section, start),
            (None, Some(body)) => (section_of(body.groups, page), 0),
            (None, None) => (self.section, 0),
        };
        let prev = self.prev.map(Prev::page);
        let out = &mut self.bodies[section];
        if prev == Some(page) && out.len() > start {
            if let Some(Block::Paragraph(_)) = out.last() {
                let top = match self.line {
                    Some((i, p, top))
                        if p == page && section == self.section && i + 1 == out.len() =>
                    {
                        Some(top)
                    }
                    _ => None,
                };
                let pending = std::mem::take(&mut self.pending);
                let here = self.with_flow(pending, page, top);
                if let Some(Block::Paragraph(p)) = self.bodies[section].last_mut() {
                    p.content.push(drawing_run(here));
                }
                return;
            }
        }
        let top = match self.prev {
            Some(Prev::Baseline(p, y)) if p == page => y + self.descent,
            Some(Prev::Bottom(p, y)) if p == page => y,
            _ => -1.0,
        };
        let mut anchor = spacer(20);
        self.broken |= prev.is_some_and(|p| p < page);
        self.open(&mut anchor, page, None);
        self.prev = Some(Prev::Bottom(page, top + 1.0));
        self.descent = 0.0;
        self.broken = prev != Some(page);
        self.bodies[section].push(Block::Paragraph(anchor));
    }
}

impl<'a> Lower<'a> {
    /// Where lines from `first` to `last` of paragraph `n` sit, set at
    /// `pitch` in `style`.
    pub(super) fn placed(
        &self,
        n: NodeId,
        ctx: &Ctx,
        style: Option<ParStyle>,
        first: &crate::layout::Line,
        last: &crate::layout::Line,
        pitch: f64,
    ) -> Placed {
        Placed {
            page: first.page,
            baseline: first.baseline,
            pitch,
            key: Some(self.space_key(n, ctx)),
            spacing: style.map_or(0.0, |s| s.spacing),
            object: false,
            rule: false,
            end: Prev::Baseline(last.page, last.baseline),
            bottom: Some((last.page, last.baseline + 0.2 * pitch)),
            anchored: false,
            joined: false,
            under: None,
            ink: if std::ptr::eq(first, last) {
                first
                    .items
                    .iter()
                    .filter_map(|r| match &self.doc.item(*r).kind {
                        crate::layout::ItemKind::Text(t) => Some(t.ink_top.unwrap_or(0.8 * t.size)),
                        _ => None,
                    })
                    .fold(0.0, f64::max)
            } else {
                0.0
            },
        }
    }

    pub(super) fn space_key(&self, n: NodeId, ctx: &Ctx) -> SpaceKey {
        if ctx.list.is_some() {
            let list = ctx
                .list
                .map(|(num, level)| (self.abstract_of(num) as u32, level));
            return (list, None, [0; 5]);
        }
        let heading = match self.kind(n) {
            NodeKind::Heading { level, .. } => Some(*level),
            _ => None,
        };
        let c = |v: f64| (v * 100.0).round() as i64;
        let style = self.par_style(n);
        let block = self
            .doc
            .ancestor(n, |k| matches!(k, NodeKind::Block { .. }))
            .and_then(|b| match self.doc.nodes[b].kind {
                NodeKind::Block { above, below, .. } => Some((above, below)),
                _ => None,
            });
        (
            None,
            heading,
            [
                style.map_or(0, |s| c(s.size)),
                style.map_or(0, |s| c(s.leading)),
                style.map_or(0, |s| c(s.spacing)),
                block.map_or(-1, |b| c(b.0)),
                block.map_or(-1, |b| c(b.1)),
            ],
        )
    }
}

/// The room past its width a line that does not wrap keeps, so Word sets it
/// whole where it measures the same face a little wider than Typst.
pub(super) const SPARE: f64 = 2.0;
