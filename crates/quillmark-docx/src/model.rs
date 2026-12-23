//! The typed Word document the writer serializes.
//!
//! Every container that Word requires to end in a paragraph (a section, a
//! table cell, a header, a footer, a text box) holds a [`Blocks`], whose last
//! member is a [`Paragraph`] by its type. Lengths are integers in Word's own
//! units: [`Twips`] (1/20 pt), [`HalfPoints`] and [`Emu`] (1/12700 pt).

/// 1/20 of a point.
pub type Twips = i32;
/// Half a point: a font size.
pub type HalfPoints = u32;
/// English Metric Unit: 1/12700 of a point.
pub type Emu = i64;

/// A whole Word document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    /// The last section's properties close the body.
    pub sections: Vec<Section>,
    pub headers: Vec<Blocks>,
    pub footers: Vec<Blocks>,
    pub footnotes: Vec<Footnote>,
    pub footnote_count: FootnoteCount,
    pub styles: Styles,
    pub numbering: Numbering,
    pub fonts: Vec<FontDecl>,
    pub media: Vec<Media>,
    pub settings: Settings,
    pub info: Info,
}

/// The properties for `docProps/core.xml`. No dates: Word stamps them on save.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Info {
    pub title: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub keywords: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub default_tab_stop: Twips,
    /// Whether the even-page header and footer of a section differ from the
    /// default ones.
    pub even_and_odd_headers: bool,
    /// Word hyphenates every paragraph whose `suppress_auto_hyphens` is not
    /// on.
    pub auto_hyphenation: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_tab_stop: 720,
            even_and_odd_headers: false,
            auto_hyphenation: false,
        }
    }
}

/// A run of body blocks ending in a paragraph.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blocks {
    pub blocks: Vec<Block>,
    pub last: Paragraph,
}

impl Blocks {
    /// `paragraphs` in order; an empty list is one empty paragraph.
    pub fn from_paragraphs(mut paragraphs: Vec<Paragraph>) -> Self {
        let last = paragraphs.pop().unwrap_or_default();
        Self {
            blocks: paragraphs.into_iter().map(Block::Paragraph).collect(),
            last,
        }
    }

    /// `blocks` in order, closed by an empty paragraph when the last of them
    /// is not a paragraph.
    pub fn from_blocks(mut blocks: Vec<Block>) -> Self {
        let last = match blocks.pop() {
            Some(Block::Paragraph(p)) => p,
            Some(other) => {
                blocks.push(other);
                Paragraph::default()
            }
            None => Paragraph::default(),
        };
        Self { blocks, last }
    }

    pub fn iter(&self) -> impl Iterator<Item = BlockRef<'_>> {
        self.blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) => BlockRef::Paragraph(p),
                Block::Table(t) => BlockRef::Table(t),
                Block::Toc(t) => BlockRef::Toc(t),
            })
            .chain(std::iter::once(BlockRef::Paragraph(&self.last)))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BlockRef<'a> {
    Paragraph(&'a Paragraph),
    Table(&'a Table),
    Toc(&'a Toc),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    Toc(Toc),
}

/// One Word section: its body and its page setup.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Section {
    pub body: Blocks,
    pub props: SectionProps,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectionProps {
    /// Indices into [`Document::headers`].
    pub header: HeaderRefs,
    /// Indices into [`Document::footers`].
    pub footer: HeaderRefs,
    /// How this section starts after the one before it.
    pub start: SectionStart,
    pub page_width: Twips,
    pub page_height: Twips,
    pub landscape: bool,
    pub margins: PageMargins,
    pub page_numbers: Option<PageNumbers>,
    pub line_numbers: Option<LineNumbers>,
    pub columns: Option<Columns>,
    pub title_page: bool,
}

impl Default for SectionProps {
    fn default() -> Self {
        Self {
            header: HeaderRefs::default(),
            footer: HeaderRefs::default(),
            start: SectionStart::NextPage,
            page_width: 12240,
            page_height: 15840,
            landscape: false,
            margins: PageMargins::default(),
            page_numbers: None,
            line_numbers: None,
            columns: None,
            title_page: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeaderRefs {
    pub default: Option<usize>,
    pub first: Option<usize>,
    pub even: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionStart {
    NextPage,
    OddPage,
    EvenPage,
    Continuous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageMargins {
    pub top: Twips,
    pub right: Twips,
    pub bottom: Twips,
    pub left: Twips,
    /// From the page's top edge to the header's top.
    pub header: Twips,
    /// From the page's bottom edge to the footer's bottom.
    pub footer: Twips,
}

impl Default for PageMargins {
    fn default() -> Self {
        Self {
            top: 1440,
            right: 1440,
            bottom: 1440,
            left: 1440,
            header: 720,
            footer: 720,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageNumbers {
    pub format: NumFormat,
    /// Written only where the number restarts.
    pub start: Option<u32>,
}

/// Every line numbered in the margin, `distance` from the text to the
/// number's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineNumbers {
    pub distance: Twips,
    /// Counting starts again on each page, else runs on through the document.
    pub restart: bool,
    /// Only every this many lines shows its number.
    pub count_by: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    pub count: u32,
    pub space: Twips,
}

/// A paragraph: its properties and inline content.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub props: ParProps,
    pub content: Vec<Inline>,
}

impl Paragraph {
    pub fn text(props: ParProps, run: RunProps, text: impl Into<String>) -> Self {
        Self {
            props,
            content: vec![Inline::Run(Run {
                props: run,
                content: vec![RunContent::Text(text.into())],
            })],
        }
    }
}

/// `w:pPr`, field by field in schema order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParProps {
    /// A style id from [`Styles`].
    pub style: Option<String>,
    /// `None` leaves the style's keep standing.
    pub keep_next: Option<bool>,
    pub keep_lines: bool,
    pub page_break_before: bool,
    pub widow_control: Option<bool>,
    pub numbering: Option<NumRef>,
    /// Word skips its lines when it numbers the section's lines.
    pub suppress_line_numbers: bool,
    pub tabs: Vec<TabStop>,
    pub spacing: Option<Spacing>,
    pub indent: Option<Indent>,
    pub align: Option<Align>,
    /// 0-based; `Some(9)` is Word's "body text" level, outside the outline.
    pub outline_level: Option<u8>,
    /// A rule drawn below the paragraph, from its left indent to its right.
    pub bottom_border: Option<Border>,
    /// A box around the paragraph. Word draws one box around consecutive
    /// paragraphs whose frames and indents are equal.
    pub frame: Option<Frame>,
    /// Properties of the paragraph mark.
    pub mark: Option<RunProps>,
    /// `None` leaves the style's setting standing.
    pub suppress_auto_hyphens: Option<bool>,
    /// The paragraph's base direction is right to left.
    pub bidi: bool,
}

/// A paragraph's fill and the line around it, each side this many points
/// outside the text. A frame with no line pads its fill.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// `RRGGBB`.
    pub fill: Option<String>,
    /// The line on each side: top, right, bottom, left.
    pub lines: [Option<Border>; 4],
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

impl Frame {
    /// The line Word draws on `side` (0 top, 1 right, 2 bottom, 3 left):
    /// the frame's own, else a hairline in its fill, which carries the
    /// padding.
    pub fn border(&self, side: usize) -> Option<Border> {
        self.lines[side].clone().or_else(|| {
            Some(Border {
                size: 2,
                style: BorderStyle::Single,
                color: self.fill.clone()?,
            })
        })
    }

    /// The room Word gives `side` outside the text: its padding and its
    /// line, none where it draws no line.
    pub fn edge(&self, side: usize) -> f64 {
        let pad = [self.top, self.right, self.bottom, self.left][side];
        self.border(side).map_or(0.0, |b| pad as f64 + b.width())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumRef {
    /// 0-based level.
    pub level: u8,
    pub num: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabStop {
    pub kind: TabKind,
    pub pos: Twips,
    pub leader: TabLeader,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Left,
    Center,
    Right,
    Decimal,
    /// Removes an inherited stop at the same position.
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabLeader {
    None,
    Dot,
    Hyphen,
    Underscore,
    MiddleDot,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Spacing {
    pub before: Option<Twips>,
    pub after: Option<Twips>,
    pub line: Option<Line>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Exact(Twips),
    AtLeast(Twips),
    /// In 240ths of single spacing.
    Auto(i32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Indent {
    pub left: Option<Twips>,
    pub right: Option<Twips>,
    pub first: Option<FirstLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstLine {
    Indent(Twips),
    Hanging(Twips),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Both,
}

/// Inline content of a paragraph.
#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Run(Run),
    Hyperlink(Hyperlink),
    /// A complex field: `instruction` and the stored result.
    Field(Field),
    /// A rich-text content control.
    Control(Control),
    BookmarkStart {
        name: String,
        id: u32,
    },
    BookmarkEnd {
        id: u32,
    },
    /// An equation Word edits as math.
    Math(OfficeMath),
}

/// `m:oMath`, or where `display` gives its alignment, `m:oMathPara`, which
/// sets it on a line of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct OfficeMath {
    pub body: Vec<crate::math::Math>,
    pub size: Option<HalfPoints>,
    pub display: Option<Align>,
    /// The number a display equation prints at the right margin, as Word
    /// numbers one: its body in an `m:eqArr` row that ends in `#` and the
    /// number.
    pub number: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub props: RunProps,
    pub content: Vec<RunContent>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RunContent {
    Text(String),
    Tab,
    Break(BreakKind),
    Drawing(Drawing),
    /// A reference to [`Document::footnotes`] by index.
    FootnoteRef(usize),
    /// The number mark inside a footnote's own text.
    FootnoteMark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakKind {
    Line,
    Page,
    Column,
}

/// `w:rPr`, field by field in schema order.
/// Word's underline of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Underline {
    Single,
    /// Under each word and not the spaces between.
    Words,
    Dotted,
    Dash,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunProps {
    pub style: Option<String>,
    /// The face, by name: ascii, high ANSI and complex script alike.
    pub font: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// Lowercase letters as small capitals.
    pub small_caps: bool,
    pub strike: bool,
    pub no_proof: bool,
    /// `RRGGBB`.
    pub color: Option<String>,
    /// Extra advance per character.
    pub spacing: Option<Twips>,
    /// Character scale in percent.
    pub scale: Option<u32>,
    /// Pair kerning for text at this size and above.
    pub kern: Option<HalfPoints>,
    /// Raise (positive) or lower, in half-points.
    pub position: Option<i32>,
    pub size: Option<HalfPoints>,
    pub underline: Option<Underline>,
    /// A line around the run.
    pub border: Option<Border>,
    /// A background fill, `RRGGBB`, as cell shading on the run.
    pub shade: Option<String>,
    pub vert: Option<VertAlign>,
    pub lang: Option<String>,
    /// Right-to-left text, formatted with the complex-script bold, italic
    /// and language.
    pub rtl: bool,
    /// On a paragraph mark: hidden, and the next paragraph set on its line,
    /// as Word's style separator is.
    pub joined: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertAlign {
    Superscript,
    Subscript,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hyperlink {
    pub target: LinkTarget,
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LinkTarget {
    Url(String),
    Bookmark(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// For example `PAGE` or `TOC \o "1-3" \h`.
    pub instruction: String,
    pub props: RunProps,
    /// What the field shows until it is updated.
    pub result: Vec<Run>,
    pub locked: bool,
}

/// A field whose stored result is whole paragraphs, such as a table of
/// contents. The field opens in the first entry and closes in the last.
#[derive(Debug, Clone, PartialEq)]
pub struct Toc {
    pub instruction: String,
    pub locked: bool,
    pub entries: Vec<Paragraph>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    /// The schema address.
    pub tag: String,
    /// What Word shows on the control's tab.
    pub title: String,
    pub kind: ControlKind,
    pub content: Vec<Inline>,
    /// Shown while the control is empty.
    pub placeholder: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    RichText,
    Date,
}

/// A picture, a text box or a shape, in line or anchored.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub placement: Placement,
    pub width: Emu,
    pub height: Emu,
    pub content: DrawingContent,
    /// Alternative text.
    pub descr: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    Inline,
    Anchor(Anchor),
}

/// An anchored object: offsets from where `from` says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: Emu,
    pub y: Emu,
    pub from: AnchorFrom,
    pub behind_text: bool,
    /// Stacking order: a larger value paints later.
    pub z: u32,
    pub wrap: Wrap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorFrom {
    /// The page's top-left corner.
    Page,
    /// The left edge of the column of text the anchor's paragraph is set
    /// in, a table cell's inside its margin, and the top of that paragraph,
    /// above its space before.
    Paragraph,
    /// The page's left edge, and the top of the anchor's paragraph, above
    /// its space before, so the object moves down with the text above it.
    PageParagraph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    None,
    TopAndBottom,
    Square,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawingContent {
    /// An index into [`Document::media`], and the radius of the rounded
    /// corners it is clipped to, in thousandths of a percent of its shorter
    /// side.
    Picture(usize, Option<u32>),
    TextBox(TextBox),
    Shape(Shape),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    pub body: Blocks,
    /// Whether text wraps at the box's width.
    pub wrap: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub geometry: ShapeGeometry,
    /// `RRGGBB`.
    pub fill: Option<String>,
    /// The fill's opacity in thousandths of a percent, when it is not opaque.
    pub fill_alpha: Option<u32>,
    pub stroke: Option<Stroke>,
    /// A picture repeated across the shape in place of its fill.
    pub texture: Option<Texture>,
    /// A linear gradient in place of its fill.
    pub gradient: Option<Gradient>,
}

/// A linear gradient whose ends meet the corners of the shape's box.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    /// Each stop's place in thousandths of a percent, `RRGGBB` colour, and
    /// opacity in thousandths of a percent when it is not opaque.
    pub stops: Vec<(u32, String, Option<u32>)>,
    /// The direction in 60,000ths of a degree clockwise from left to right,
    /// in the box stretched to a square.
    pub angle: u32,
}

/// A picture that fills a shape by repeating from its top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    /// An index into [`Document::media`].
    pub media: usize,
    /// The width and height one copy covers.
    pub size: [Emu; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeGeometry {
    Rect,
    /// A rectangle whose corner radius is `adjust` hundred-thousandths of
    /// its shorter side, as Word's `roundRect` preset sets it.
    RoundRect {
        adjust: u32,
    },
    /// From the top-left to the bottom-right of the drawing's box, flipped
    /// vertically when `rising`.
    Line {
        rising: bool,
    },
    /// A path from the drawing's top-left corner.
    Path(Vec<PathCmd>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathCmd {
    Move([Emu; 2]),
    Line([Emu; 2]),
    Cubic([[Emu; 2]; 3]),
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub width: Emu,
    /// The dash pattern, each length in thousandths of a percent of the
    /// width, alternately drawn and gapped.
    pub dash: Option<Vec<u32>>,
    /// `RRGGBB`.
    pub color: String,
    /// The opacity in thousandths of a percent, when it is not opaque.
    pub alpha: Option<u32>,
}

/// A picture's bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub kind: MediaKind,
    pub bytes: Vec<u8>,
    /// An SVG copy, which Word 2016 and later shows and prints in place of
    /// `bytes`.
    pub svg: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Png,
    Jpeg,
    Gif,
}

impl MediaKind {
    pub fn extension(self) -> &'static str {
        match self {
            MediaKind::Png => "png",
            MediaKind::Jpeg => "jpeg",
            MediaKind::Gif => "gif",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Footnote {
    /// At least one paragraph; the first carries the [`RunContent::FootnoteMark`].
    pub body: Blocks,
    /// The mark the note prints in place of its number, where Word's count
    /// passes it over.
    pub mark: Option<String>,
}

/// How Word counts the footnotes that carry no mark of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootnoteCount {
    pub format: NumFormat,
    /// Whether the count restarts on each page.
    pub per_page: bool,
}

impl Default for FootnoteCount {
    fn default() -> Self {
        Self {
            format: NumFormat::Decimal,
            per_page: false,
        }
    }
}

/// A table: its grid, rows and cells.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub props: TableProps,
    /// Column widths.
    pub grid: Vec<Twips>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableProps {
    pub style: Option<String>,
    pub width: Option<Twips>,
    pub indent: Option<Twips>,
    pub borders: Option<Borders>,
    /// The fixed layout, so Word keeps the grid's widths.
    pub fixed: bool,
    pub cell_margins: Option<CellMargins>,
    /// Where it floats, in place of a place in the flow.
    pub float: Option<TableFloat>,
}

/// A floating table: its top-left corner's offset from the page's margins,
/// and how far text keeps from each side.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TableFloat {
    pub x: Twips,
    pub y: Twips,
    pub left: Twips,
    pub right: Twips,
    pub bottom: Twips,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Borders {
    pub top: Option<Border>,
    pub left: Option<Border>,
    pub bottom: Option<Border>,
    pub right: Option<Border>,
    pub inside_h: Option<Border>,
    pub inside_v: Option<Border>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BorderStyle {
    #[default]
    Single,
    Dotted,
    Dashed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    /// In eighths of a point.
    pub size: u32,
    pub style: BorderStyle,
    /// `RRGGBB`.
    pub color: String,
}

impl Border {
    /// Its width in points.
    pub fn width(&self) -> f64 {
        self.size as f64 / 8.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CellMargins {
    pub top: Twips,
    pub left: Twips,
    pub bottom: Twips,
    pub right: Twips,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub props: RowProps,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RowProps {
    pub cant_split: bool,
    /// The row repeats at the top of each page the table continues on.
    pub header: bool,
    /// The least height of the row's content. Word sets the row that tall,
    /// or as tall as its content, and adds the cells' top and bottom margins
    /// and the row's top border.
    pub min_height: Option<Twips>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub props: CellProps,
    pub body: Blocks,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellProps {
    pub width: Option<Twips>,
    pub span: u32,
    pub merge: Option<VMerge>,
    pub borders: Option<Borders>,
    /// `RRGGBB`.
    pub fill: Option<String>,
    pub no_wrap: bool,
    pub margins: Option<CellMargins>,
    pub valign: Option<VAlign>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VMerge {
    Restart,
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Center,
    Bottom,
}

/// `styles.xml`: document defaults and named styles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Styles {
    pub default_run: RunProps,
    pub default_par: ParProps,
    pub styles: Vec<Style>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub id: String,
    /// A built-in style is named as Word names it (`heading 1`, `toc 2`) and
    /// written without `customStyle`.
    pub name: String,
    pub kind: StyleKind,
    pub builtin: bool,
    pub based_on: Option<String>,
    pub next: Option<String>,
    pub ui_priority: Option<u32>,
    pub semi_hidden: bool,
    pub quick: bool,
    /// A style names its parent in `based_on`, so `par.style`, `par.mark` and
    /// `run.style` are not written here.
    pub par: ParProps,
    pub run: RunProps,
}

impl Style {
    pub fn paragraph(id: impl Into<String>, name: impl Into<String>, builtin: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: StyleKind::Paragraph,
            builtin,
            based_on: None,
            next: None,
            ui_priority: None,
            semi_hidden: false,
            quick: false,
            par: ParProps::default(),
            run: RunProps::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    Paragraph,
    Character,
}

/// `numbering.xml`: list schemes and their instances.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbering {
    pub abstracts: Vec<AbstractNum>,
    pub nums: Vec<Num>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AbstractNum {
    pub id: u32,
    /// Eight hex digits.
    pub nsid: String,
    /// Up to nine, level 0 first.
    pub levels: Vec<Level>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub start: u32,
    pub format: NumFormat,
    pub style: Option<String>,
    pub suffix: LevelSuffix,
    /// `%1`, `%2` .. stand for the levels' counters.
    pub text: String,
    pub align: Align,
    pub indent: Indent,
    pub tabs: Vec<TabStop>,
    pub run: RunProps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelSuffix {
    Tab,
    Space,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumFormat {
    Decimal,
    LowerLetter,
    UpperLetter,
    LowerRoman,
    UpperRoman,
    /// `*`, `†`, `‡`, `§`, then each of them twice.
    Chicago,
    Bullet,
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Num {
    pub id: u32,
    pub abstract_id: u32,
    /// `(level, start)` pairs.
    pub starts: Vec<(u8, u32)>,
}

/// A face named in `fontTable.xml`.
#[derive(Debug, Clone, PartialEq)]
pub struct FontDecl {
    pub name: String,
    pub alt_name: Option<String>,
    pub family: FontFamily,
    pub pitch_fixed: bool,
    /// The font files the document carries for it: regular, bold, italic
    /// and bold italic.
    pub embedded: [Option<Vec<u8>>; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontFamily {
    Roman,
    Swiss,
    Modern,
    Auto,
}
