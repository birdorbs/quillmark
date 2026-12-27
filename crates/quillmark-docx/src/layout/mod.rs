//! The Layout IR: a laid-out document as a tree in reading order whose leaves
//! are ink, plus each page's items in paint order.
//!
//! Points, `f64`, the page's top-left corner as origin, every length
//! absolute. Nothing here names a Word concept or a Typst element: a reader
//! fills it from its own engine's output, [`normalize`](normalize::normalize)
//! completes it, and lowering turns it into a
//! [`Document`](crate::model::Document).

pub mod normalize;

pub use crate::notice::Notice;

/// An index into [`LayoutDoc::nodes`]. Node 0 is the root.
pub type NodeId = usize;
/// An index into [`LayoutDoc::images`].
pub type ImageId = usize;
/// An index into [`LayoutDoc::fonts`].
pub type FontId = usize;

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutDoc {
    pub pages: Vec<Page>,
    pub nodes: Vec<Node>,
    pub fonts: Vec<FontFace>,
    pub images: Vec<ImageData>,
    pub info: DocInfo,
    /// What the reader itself found that the export carries less of.
    pub notices: Vec<Notice>,
}

impl Default for LayoutDoc {
    fn default() -> Self {
        Self {
            pages: Vec::new(),
            nodes: vec![Node::new(None, NodeKind::Root)],
            fonts: Vec::new(),
            images: Vec::new(),
            info: DocInfo::default(),
            notices: Vec::new(),
        }
    }
}

impl LayoutDoc {
    pub fn item(&self, r: ItemRef) -> &Item {
        &self.pages[r.page as usize].items[r.index as usize]
    }

    /// `id` and its descendants' ids, depth first in reading order.
    pub fn subtree(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            let at = out[i];
            let kids: Vec<NodeId> = self.nodes[at]
                .children
                .iter()
                .filter_map(|c| match c {
                    Child::Node(n) => Some(*n),
                    Child::Item(_) => None,
                })
                .collect();
            out.splice(i + 1..i + 1, kids);
            i += 1;
        }
        out
    }

    /// The nearest ancestor of `id`, `id` included, whose kind `pred` accepts.
    pub fn ancestor(&self, id: NodeId, pred: impl Fn(&NodeKind) -> bool) -> Option<NodeId> {
        let mut at = Some(id);
        while let Some(n) = at {
            if pred(&self.nodes[n].kind) {
                return Some(n);
            }
            at = self.nodes[n].parent;
        }
        None
    }

    /// The style content at `id`, `id` included, inherits: its nearest
    /// block's, aligned as a table cell nearer than that block aligns its
    /// content. The block around a table holds the alignment around the
    /// table, which a cell's own alignment overrides.
    pub fn inherited_style(&self, id: NodeId) -> Option<ParStyle> {
        let mut align = None;
        let mut at = Some(id);
        while let Some(n) = at {
            match self.nodes[n].kind {
                NodeKind::Block { mut style, .. } => {
                    style.align = align.unwrap_or(style.align);
                    return Some(style);
                }
                NodeKind::Cell { align: a, .. } if align.is_none() => align = a,
                _ => {}
            }
            at = self.nodes[n].parent;
        }
        None
    }

    /// The cells of `table` itself, not of a table nested in it, in reading
    /// order.
    pub fn cells_of(&self, table: NodeId) -> Vec<NodeId> {
        self.subtree(table)
            .into_iter()
            .filter(|&n| {
                matches!(self.nodes[n].kind, NodeKind::Cell { .. })
                    && self.ancestor(self.nodes[n].parent.unwrap_or(0), |k| {
                        matches!(k, NodeKind::Table { .. })
                    }) == Some(table)
            })
            .collect()
    }

    /// Whether `node` lies in a superscript or subscript inside `top`.
    pub fn raised(&self, mut node: NodeId, top: NodeId) -> bool {
        while node != top {
            if matches!(self.nodes[node].kind, NodeKind::Super | NodeKind::Sub) {
                return true;
            }
            match self.nodes[node].parent {
                Some(p) => node = p,
                None => return false,
            }
        }
        false
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocInfo {
    pub title: Option<String>,
    /// The authors, joined with `; `.
    pub author: Option<String>,
    pub description: Option<String>,
    /// The keywords, joined with `, `.
    pub keywords: Option<String>,
    /// The document's language, as a BCP 47 tag. Where it is `None`, the
    /// language most of the text is set in.
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontFace {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// The OpenType weights text is drawn in under this face, `data`'s first.
    pub weights: Vec<u16>,
    pub monospace: bool,
    /// It has small capital glyphs (`smcp`). Typst sets small caps only
    /// from these, and prints a face without them in its own lowercase.
    pub small_caps: bool,
    /// The face's font file, when it is one face alone rather than a member
    /// of a collection.
    pub data: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageData {
    pub format: ImageFormat,
    pub bytes: Vec<u8>,
    /// The same picture as SVG, for a picture drawn from vectors.
    pub svg: Option<Vec<u8>>,
    /// The width and height one copy covers, for a picture repeated across
    /// the box it fills from the box's top-left corner.
    pub tile: Option<[f64; 2]>,
    /// The radius of the rounded corners it is clipped to, as a share of its
    /// shorter side.
    pub corner: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    pub fn union(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sides {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub size: [f64; 2],
    /// From the page probe, or assumed with a notice when it is missing.
    pub setup: PageSetup,
    /// The engine's logical page number.
    pub number: u64,
    /// What the page's number displays as, when the reader could see it.
    pub number_text: Option<String>,
    /// The page's fill as opaque paper, white when the engine leaves it unset.
    /// A see-through block or box fill blends over this for Word shading.
    pub fill: Rgb,
    /// Paint order, which is also stacking order.
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    pub margins: Sides,
    pub columns: u32,
    pub gutter: f64,
    pub flipped: bool,
    /// How far the header's bottom sits above the top margin.
    pub header_ascent: f64,
    /// How far the footer's top sits below the bottom margin.
    pub footer_descent: f64,
    /// Line numbers count from one again on each page.
    pub lines_restart: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub node: NodeId,
    pub kind: ItemKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Text(TextRun),
    Image {
        image: ImageId,
        rect: Rect,
        alt: Option<String>,
        /// The box the flow gives it, where that is not the box it is drawn
        /// in, as a scale, rotation or move that does not reflow draws it.
        flow: Option<Rect>,
    },
    Shape(Shape),
    /// Ink the IR cannot hold, as a picture of it.
    Raster {
        image: ImageId,
        rect: Rect,
        alt: Option<String>,
        /// As an image's.
        flow: Option<Rect>,
    },
    Mark(PointHint),
    /// An equation Word can edit.
    Math(Equation),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Equation {
    pub body: Vec<crate::math::Math>,
    /// The box its ink fills, its number aside.
    pub rect: Rect,
    /// The text size it is set at, as the largest of its text shows it.
    pub size: f64,
    /// The number a display equation prints beside it.
    pub number: Option<EquationNumber>,
    /// It is a display equation.
    pub display: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EquationNumber {
    pub text: String,
    /// It prints before the equation, not after.
    pub start: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    /// The baseline start.
    pub origin: [f64; 2],
    pub text: String,
    pub font: FontId,
    pub size: f64,
    pub fill: Rgb,
    /// The advance width as laid out.
    pub width: f64,
    /// The advance width of the face's own advances and the tracking, as a
    /// writer that does not kern sets the text.
    pub natural: f64,
    /// The extra advance after each character, in points.
    pub tracking: Option<f64>,
    /// Whether a space in it is set wider or narrower than the face's own
    /// and the tracking make it, as justification sets one.
    pub justified: bool,
    /// The language the text is set in, as a BCP 47 tag: `de`, or `de-DE`
    /// with a region.
    pub lang: Option<String>,
    /// It reads right to left: the engine shaped it so, or it sits in text
    /// that does.
    pub rtl: bool,
    /// How far its glyphs' ink reaches above the baseline, where the face
    /// says.
    pub ink_top: Option<f64>,
    /// Where it prints the page counter, by the source that made the text.
    pub counted: Counted,
}

/// Where a run prints the page's number and the page count, as byte ranges
/// of its text.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Counted {
    pub page: Option<(usize, usize)>,
    pub total: Option<(usize, usize)>,
}

impl TextRun {
    /// The run's box from an approximate ascent and descent.
    pub fn rect(&self) -> Rect {
        Rect {
            x0: self.origin[0],
            y0: self.origin[1] - 0.8 * self.size,
            x1: self.origin[0] + self.width,
            y1: self.origin[1] + 0.2 * self.size,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub geometry: Geometry,
    pub fill: Option<Rgb>,
    pub stroke: Option<(f64, Rgb)>,
    /// How opaque the fill and the stroke are, from 0 to 1.
    pub opacity: Opacity,
    /// The shape is what the block or box of its node paints behind its
    /// content, which sits this far inside it.
    pub backdrop: Option<Sides>,
    /// Its stroke's dash pattern in points, alternately drawn and gapped,
    /// when it is dashed or dotted.
    pub dash: Option<Vec<f64>>,
    /// A backdrop's stroke on each side, top, right, bottom and left, where
    /// the element says it: Typst draws a stroke that differs by side or
    /// rounds a corner as shapes of their own after the backdrop, each
    /// marked `edge`.
    pub sides: Option<SideStrokes>,
    /// The shape is a stroke of its node's backdrop that `sides` carries.
    pub edge: bool,
    /// A linear gradient the shape is filled with in place of `fill`, which
    /// holds its middle colour.
    pub gradient: Option<Gradient>,
}

/// A linear gradient across a shape's box.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// Each stop's place from 0 to 1, colour and opacity.
    pub stops: Vec<(f64, Rgb, f64)>,
    /// The direction, in degrees clockwise from left to right, in the box
    /// stretched to a square, so the ends of the gradient meet its corners.
    pub angle: f64,
}

/// A stroke's width and colour on each side: top, right, bottom, left.
pub type SideStrokes = [Option<(f64, Rgb, LineStyle)>; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opacity {
    pub fill: f64,
    pub stroke: f64,
}

impl Default for Opacity {
    fn default() -> Self {
        Opacity {
            fill: 1.0,
            stroke: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    /// From the rect's top-left corner to its bottom-right, or from its
    /// bottom-left to its top-right when `rising`.
    Line {
        rising: bool,
        /// Drawn level across the page, as a rule is.
        horizontal: bool,
    },
    Rect,
    /// A rectangle whose corners are rounded by this radius.
    RoundRect(f64),
    /// A path, in points from the rect's top-left corner.
    Path(Vec<PathOp>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathOp {
    Move([f64; 2]),
    Line([f64; 2]),
    Cubic([f64; 2], [f64; 2], [f64; 2]),
    Close,
}

/// How a line is drawn: an underline, or a border.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineStyle {
    #[default]
    Single,
    Dotted,
    Dashed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parity {
    Odd,
    Even,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PointHint {
    /// A forced line break.
    Br,
    /// A forced page break.
    Break { weak: bool, to: Option<Parity> },
    /// The reference mark of a footnote, at `origin` on its line's baseline.
    FootnoteRef { note: NodeId, origin: [f64; 2] },
    /// No page break between the block before and the block after.
    Keep,
    /// The block before and the block after are set apart by the room their
    /// region has left.
    Fill,
    /// A fixed spacing of this much stands between the block before and the
    /// block after.
    Space(f64),
    /// A negative spacing pulls the block after it up by this much.
    Pull(f64),
    /// The name a reader without the face should use for `family`.
    Font { family: String, alt: String },
    /// A task item's box, ticked where `done`, on `baseline` in text of
    /// `size`.
    Task {
        done: bool,
        size: f64,
        baseline: f64,
    },
}

/// One level of a numbering scheme, as the document's hint describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct HintLevel {
    pub format: NumberFormat,
    pub prefix: String,
    /// What follows the number, spacing included.
    pub suffix: String,
    pub underline: bool,
    /// False for a level that counts and prints no number.
    pub visible: bool,
    /// The first line's indent from the column's edge; none to take it from
    /// the level's first printed label.
    pub indent: Option<f64>,
}

/// What a hint says about the content between a bracket's open and close.
#[derive(Debug, Clone, PartialEq)]
pub enum BracketHint {
    /// One instance of the numbering scheme `name`.
    List {
        name: String,
        levels: Vec<HintLevel>,
    },
    /// The automatic number, at 1-based `level`, of the paragraph it sits in.
    Label { level: u8 },
    /// A named role for the paragraphs inside, and the role after them.
    Role { name: String, next: Option<String> },
    /// A grid that is a line of label, tab and text.
    Tabbed,
    /// A placed object that belongs to the page.
    Chrome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemRef {
    pub page: u32,
    pub index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    Node(NodeId),
    Item(ItemRef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnd {
    /// A wrap: the line's text ends where the next line's continues, with
    /// the space the line broke at, if any, still in it.
    Soft,
    /// A wrap at a hyphen the engine inserted, which ends the line's text.
    Hyphenated,
    /// A line the engine did not end by wrapping: a forced break, or lines
    /// laid out apart, such as a stack's children.
    Forced,
    Last,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub page: u32,
    pub baseline: f64,
    pub x0: f64,
    pub x1: f64,
    /// Text items, the marks that sit on the line and the fill-in rules
    /// set in it, in logical order.
    pub items: Vec<ItemRef>,
    pub end: LineEnd,
    /// The line's base direction is right to left.
    pub rtl: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub kind: NodeKind,
    /// Reading order.
    pub children: Vec<Child>,
    /// On paragraph-forming nodes.
    pub lines: Vec<Line>,
    /// The node's ink box, one per page it appears on.
    pub frames: Vec<(u32, Rect)>,
    /// The name a [`NodeKind::Ref`] leads to it by.
    pub bookmarks: Vec<String>,
    /// A line of it has its number in the margin.
    pub numbered: bool,
}

impl Node {
    pub fn new(parent: Option<NodeId>, kind: NodeKind) -> Self {
        Self {
            parent,
            kind,
            children: Vec::new(),
            lines: Vec::new(),
            frames: Vec::new(),
            bookmarks: Vec::new(),
            numbered: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HAlign {
    #[default]
    Start,
    Center,
    End,
}

/// What the par and block probes resolve from the style chain.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ParStyle {
    pub align: HAlign,
    pub size: f64,
    pub leading: f64,
    pub spacing: f64,
    /// How far a line's box reaches above and below its baseline, from the
    /// text edges in force and the face; zero when they are not known.
    pub top_edge: f64,
    pub bottom_edge: f64,
    /// The size of the text whose face the edges were measured in, where
    /// they follow a face's metrics; zero where they are lengths.
    pub edge_size: f64,
    /// The paragraph's base direction is right to left.
    pub rtl: bool,
}

impl ParStyle {
    /// How far a line's box of text at `size` reaches above and below its
    /// baseline: a block's edges follow the face of each paragraph in it,
    /// not only of the first text they were measured from.
    pub fn edges(&self, size: f64) -> f64 {
        let edges = self.top_edge + self.bottom_edge;
        if self.edge_size > 0.0 {
            edges * size / self.edge_size
        } else {
            edges
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Horizon,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactKind {
    Header,
    Footer,
    Background,
    PageNumber,
    /// The rule a page's footnotes print under; Word draws its own.
    FootnoteSeparator,
    /// A line's number in the margin; Word numbers lines itself.
    LineNumber,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberFormat {
    Decimal,
    LowerLetter,
    UpperLetter,
    LowerRoman,
    UpperRoman,
}

/// What a list prints before each item, from the list's own fields.
#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    /// The glyph printed at this nesting depth, empty where the list prints
    /// no marker.
    Bullet(String),
    /// The counters printed at this level, outermost first, each with the
    /// text before it, then the text after the last; `start` is the first
    /// item's number.
    Numbered {
        counters: Vec<(String, NumberFormat)>,
        suffix: String,
        start: u64,
    },
    /// Numbers no pattern describes, which the labels' ink holds as printed.
    Printed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    Root,
    /// A run of in-flow ink under no paragraph-forming node.
    Unstructured,
    Par {
        justify: bool,
        first_line: f64,
        hanging: f64,
        style: Option<ParStyle>,
        /// The x where its lines start before any indent, on its first page.
        left: Option<f64>,
    },
    Heading {
        level: u8,
        outlined: bool,
        numbered: bool,
        /// The text of its body, which names its title among the paragraphs
        /// a show rule sets it in.
        title: String,
    },
    ListBody,
    /// A run of inline children of a non-inline node.
    InlineRun {
        style: Option<ParStyle>,
    },
    Caption,
    /// The document's title, as `title()` prints it.
    Title,
    Strong,
    Emph,
    Underline(LineStyle),
    Strike,
    Highlight {
        fill: Rgb,
    },
    Sub,
    Super,
    /// Small capitals for its lowercase letters.
    SmallCaps,
    Link {
        url: String,
    },
    /// Inline content that leads to the node one of whose `bookmarks` is this,
    /// as a reference or citation does.
    Ref {
        bookmark: String,
    },
    /// Inline content that must not wrap.
    NoBreak,
    Block {
        sticky: bool,
        breakable: bool,
        above: f64,
        below: f64,
        style: ParStyle,
        /// The page, top and bottom of a block Typst gave a fixed height,
        /// which its content may overflow.
        extent: Option<(u32, f64, f64)>,
        /// The x of its content's left and right edges, where its width or
        /// inset sets them apart from those of what holds it.
        edges: Option<(f64, f64)>,
    },
    /// Padding around block content, which may reach past what holds it.
    Pad {
        /// The x of its content's left and right edges, where they differ
        /// from those of what holds it.
        edges: Option<(f64, f64)>,
    },
    Align {
        h: HAlign,
    },
    Columns {
        count: u32,
        gutter: f64,
    },
    Figure,
    /// `columns` holds the n + 1 column boundaries; `content_sized` says
    /// which columns are as wide as their content; `rows` holds each row's
    /// page and top; `fixed_rows` holds the height of each row sized at a
    /// fixed length, which its content may overflow.
    Table {
        columns: Vec<f64>,
        content_sized: Vec<bool>,
        rows: Vec<(u32, f64)>,
        fixed_rows: Vec<Option<f64>>,
        header_rows: u32,
        grid: bool,
    },
    /// A cell's `borders` are its top, right, bottom and left strokes.
    Cell {
        col: u32,
        row: u32,
        colspan: u32,
        rowspan: u32,
        header: bool,
        /// Whether Typst may break the cell, and so its rows, across pages.
        breakable: bool,
        fill: Option<Rgb>,
        inset: Sides,
        borders: SideStrokes,
        /// The horizontal alignment the cell sets its content in, where it
        /// sets one, which wins over the alignment around the table.
        align: Option<HAlign>,
        /// Where the cell sets its content in the row's height, where it sets
        /// it anywhere.
        valign: Option<VAlign>,
    },
    List {
        marker: Marker,
        /// Whether each label is set flush against the body's edge.
        label_end: bool,
    },
    /// The label Typst prints before a list item's or a footnote entry's
    /// body.
    ListLabel,
    Place {
        float: bool,
        valign: Option<VAlign>,
        /// Placed against the page rather than its column, spanning every
        /// column of a multi-column page.
        page_wide: bool,
    },
    Artifact {
        kind: ArtifactKind,
    },
    Footnote,
    /// Inline content a hint tags as the page number.
    PageNumber,
    Hint(BracketHint),
    /// A table of contents over the heading levels to `depth`, or all.
    Toc {
        depth: Option<u8>,
    },
    /// One entry of a table of contents, for a heading at `level`.
    TocEntry {
        level: u8,
    },
    /// The ink that leads from an entry's text to its page number.
    TocFill,
    /// A `repeat` in running text, which fills its box with copies of its
    /// body, as a leader of dots or a fill-in line of underscores does.
    Leader,
    /// An entry's page number as printed.
    TocPage,
    /// A block quote: its body and its attribution.
    Quote,
    /// A raw block, whose lines take `align` whatever the block sits in.
    Raw {
        align: HAlign,
    },
    /// One line of a raw block.
    RawLine,
}

/// How a node sits in the flow of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Its content is one Word paragraph.
    Paragraph,
    /// It sits inside a line of text.
    Inline,
    /// It brackets content of either kind, and a paragraph reads through
    /// one that holds inline content only.
    Bracket,
    /// It holds paragraphs and other containers.
    Container,
}

impl NodeKind {
    /// Names every variant, so a new one is classified before it compiles.
    pub fn flow(&self) -> Flow {
        match self {
            NodeKind::Par { .. }
            | NodeKind::Heading { .. }
            | NodeKind::ListBody
            | NodeKind::InlineRun { .. }
            | NodeKind::Caption
            | NodeKind::Unstructured
            | NodeKind::RawLine => Flow::Paragraph,
            NodeKind::Strong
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
            | NodeKind::Hint(BracketHint::Label { .. })
            | NodeKind::TocFill
            | NodeKind::Leader
            | NodeKind::TocPage => Flow::Inline,
            NodeKind::Block { .. }
            | NodeKind::Pad { .. }
            | NodeKind::Align { .. }
            | NodeKind::Hint(
                BracketHint::List { .. }
                | BracketHint::Role { .. }
                | BracketHint::Tabbed
                | BracketHint::Chrome,
            ) => Flow::Bracket,
            NodeKind::Root
            | NodeKind::Columns { .. }
            | NodeKind::Figure
            | NodeKind::Table { .. }
            | NodeKind::Cell { .. }
            | NodeKind::List { .. }
            | NodeKind::ListLabel
            | NodeKind::Place { .. }
            | NodeKind::Artifact { .. }
            | NodeKind::Footnote
            | NodeKind::PageNumber
            | NodeKind::Toc { .. }
            | NodeKind::TocEntry { .. }
            | NodeKind::Quote
            | NodeKind::Title
            | NodeKind::Raw { .. } => Flow::Container,
        }
    }

    /// An underline, strike or highlight, whose shape is its text's
    /// formatting.
    pub fn decorates(&self) -> bool {
        matches!(
            self,
            NodeKind::Underline(_) | NodeKind::Strike | NodeKind::Highlight { .. }
        )
    }

    /// A node a decoration above it formats the text through: an inline
    /// element, or a paragraph Typst splits that decoration's content into.
    pub fn passes_decoration(&self) -> bool {
        self.is_inline() || matches!(self, NodeKind::Par { .. } | NodeKind::InlineRun { .. })
    }

    /// A node whose content Word holds as one paragraph.
    pub fn forms_paragraph(&self) -> bool {
        self.flow() == Flow::Paragraph
    }

    /// A node that sits inside a line of text.
    pub fn is_inline(&self) -> bool {
        self.flow() == Flow::Inline
    }
}
