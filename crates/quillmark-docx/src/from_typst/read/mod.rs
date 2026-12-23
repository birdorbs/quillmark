//! The reader: a laid-out Typst document to the Layout IR.
//!
//! One walk over the pages in paint order. A start tag of an element the IR
//! names opens a node under the innermost open one, its end tag closes it,
//! and ink joins the innermost open node. A bracket probe opens and closes a
//! node the same way; the par probe gives the paragraph it opens its style.
//! Inside a barrier (an artifact, or a group [`relocated`](super::tags::relocated) from its anchor)
//! the flow's open nodes do not apply and are restored at its end; a
//! repeated table cell and a footnote's reference mark drop their ink. A
//! group whose logical parent stays in the flow, a table cell broken across
//! pages, is read under that parent's node, and what one of its fragments
//! leaves open the next reopens, as Typst's own PDF tagger does.
//!
//! [`normalize`] then forms the tree's paragraphs, lines and frames, and the
//! reader measures table columns, which need the engine's track sizes.

mod counter;
mod geom;
mod hints;
mod kinds;
mod math;
mod spread;
mod tables;
mod walk;

use std::collections::{HashMap, HashSet};

use crate::Options;
use crate::layout::normalize::{Engine, normalize};
use crate::layout::{
    Child, DocInfo, Flow, FontId, HAlign, ImageData, ImageFormat, ImageId, Item, ItemKind, ItemRef,
    LayoutDoc, Line, Node, NodeId, NodeKind, Page, PageSetup, Rect, Rgb, SideStrokes, Sides,
};
use crate::notice::{Code, Tally};
use typst::World;
use typst::foundations::{Dict, Smart, Value};
use typst::introspection::Location;
use typst::layout::{Point, Transform};
use typst::visualize::Paint;
use typst_layout::{PagedDocument, PagedIntrospector};

use geom::{could_wrap, lang_rtl, over};
use hints::{length, page_probe, page_setup};
use tables::{Tracks, measure_tables};

const HINT: &str = "__qm_hint__";

/// Typst's text size where nothing sets one.
const DEFAULT_TEXT_SIZE: f64 = 11.0;

/// The setup of a page with no page probe: 1 in margins.
const ASSUMED_SETUP: PageSetup = PageSetup {
    margins: Sides {
        top: 72.0,
        right: 72.0,
        bottom: 72.0,
        left: 72.0,
    },
    columns: 1,
    gutter: 0.0,
    flipped: false,
    header_ascent: 0.3 * 72.0,
    footer_descent: 0.3 * 72.0,
    lines_restart: false,
};

/// The opaque paper colour a page fill prints as: the paint over white, or
/// white when the page leaves its fill unset.
fn page_fill(fill: &Smart<Option<Paint>>) -> Rgb {
    match fill {
        Smart::Custom(Some(p)) => over(p, Rgb(255, 255, 255)),
        _ => Rgb(255, 255, 255),
    }
}

/// What a painted block or box's probe records of its paint.
struct Backdrop {
    inset: Sides,
    /// Whether the probe records a fill, which Typst draws before the
    /// strokes.
    filled: bool,
    /// The stroke on each side, where the probe records one.
    sides: Option<SideStrokes>,
    /// The page the backdrop was last read on.
    seen: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Key {
    Elem(Location),
    Bracket(Bracket),
}

/// A bracket a hint or probe opens and closes by name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bracket {
    List,
    Label,
    Role,
    Layout,
    Chrome,
    Repeat,
    Block,
    Align,
    Columns,
    Box,
    Pad,
    Task,
    SmallCaps,
}

impl Bracket {
    fn named(name: &str) -> Option<Bracket> {
        Some(match name {
            "list" => Bracket::List,
            "label" => Bracket::Label,
            "role" => Bracket::Role,
            "layout" => Bracket::Layout,
            "chrome" => Bracket::Chrome,
            "repeat" => Bracket::Repeat,
            "block" => Bracket::Block,
            "align" => Bracket::Align,
            "columns" => Bracket::Columns,
            "box" => Bracket::Box,
            "pad" => Bracket::Pad,
            "task" => Bracket::Task,
            "smallcaps" => Bracket::SmallCaps,
            _ => return None,
        })
    }

    /// A hint the document emits itself, as against a probe's, which a
    /// notice reports when its element ends it.
    fn hinted(self) -> bool {
        matches!(
            self,
            Bracket::List | Bracket::Label | Bracket::Role | Bracket::Layout | Bracket::Chrome
        )
    }
}

/// What the flow has open that a barrier sets aside until its end: the
/// equations whose ink is carried already, and a held display equation.
struct Aside {
    equations: Vec<Location>,
    held: Option<(u32, ItemKind)>,
}

#[derive(Clone, Copy)]
struct Open {
    key: Key,
    /// `None` drops the ink inside.
    node: Option<NodeId>,
    hidden: bool,
}

struct Reader<'a> {
    flow: &'a PagedIntrospector,
    /// The sources an equation's alt text is taken from.
    world: &'a dyn World,
    /// The longest side, in pixels, of a picture the reader draws.
    max_raster_side: u32,
    out: LayoutDoc,
    stack: Vec<Open>,
    saved: Vec<(Location, Vec<Open>, Aside)>,
    /// What the last fragment of a broken element left open, by element.
    unfinished: HashMap<Location, Vec<Open>>,
    by_loc: HashMap<Location, NodeId>,
    fonts: HashMap<(String, bool, bool), FontId>,
    images: HashMap<u128, ImageId>,
    origins: HashMap<NodeId, (u32, Point)>,
    page: u32,
    /// The last page record on this page, and the page number text after
    /// it. The background's record comes first and the foreground's last,
    /// and only the foreground sees a page counter update the page's body
    /// makes.
    probe: Option<Dict>,
    number_text: Option<String>,
    /// A par or block node's text edges, resolved against the face of its
    /// first text.
    edges: HashMap<NodeId, (Value, Value)>,
    /// Each painted block and box.
    backdrops: HashMap<NodeId, Backdrop>,
    /// The node whose backdrop the walk has just read, while the shapes
    /// after it are its strokes, and its widest side's stroke.
    rail: Option<(NodeId, f64)>,
    /// The paint of a `rect` with a body, for the block its layout opens
    /// next: the block paints nothing, the rect paints behind its content.
    paint: Option<Dict>,
    /// What sets the content of a block, pad or columns node apart from the
    /// edges of what holds it, to measure once the tree is read.
    extents: HashMap<NodeId, tables::Extent>,
    /// The cells whose inset Typst has opened as a pad.
    cell_pads: HashSet<NodeId>,
    /// A table node's track sizes.
    sizings: HashMap<NodeId, Tracks>,
    /// The alignment set rules in a cell's body give all its content, by
    /// the cell's node. A block that opens directly in the cell, as the one
    /// its inset pads does, takes it: its probe sees only the styles outside
    /// the body.
    shared_aligns: HashMap<NodeId, HAlign>,
    /// Inside ink already carried as a picture: tags still open and close
    /// nodes, and nothing else is read.
    in_raster: u32,
    /// The rounded clip of the group whose one item is the next image.
    corner: Option<f64>,
    /// The outline entry whose leader has closed, and the node holding the
    /// page number after it.
    toc_led: Option<(NodeId, Option<NodeId>)>,
    /// The text size the page probe records for the page being read, which
    /// it paints last.
    page_text: f64,
    /// The equations carried already, as Office Math or a picture, whose
    /// end tag is still to come.
    equations: Vec<Location>,
    /// A display equation's item and the page it is on, until the block
    /// that shows it opens.
    held: Option<(u32, ItemKind)>,
    /// The ink of each equation Typst sets across frames.
    spread: HashMap<Location, Vec<spread::Piece>>,
    /// Inside the group Typst places directly before a page's footnote
    /// entries: the footnote separator.
    before_notes: bool,
    /// The brackets the last element end closed, for the close markers that
    /// trail it to claim.
    cut: Vec<Bracket>,
    /// How many frames deep the walk is.
    depth: u32,
    /// The depth each box opens at.
    boxes: HashMap<NodeId, u32>,
    /// Each element a reference leads to, with its place among them and how
    /// many references lead to it.
    refs: HashMap<Location, (usize, usize)>,
    /// The node open where each element that opens none of its own starts.
    within: HashMap<Location, NodeId>,
    /// Display equations a show rule sets as equations of their own, which
    /// the next display equation placed stands for.
    shown_as: Vec<Location>,
    /// The node of a float the walk reached ahead of its tags, by the node
    /// of the element around those tags, such as a figure.
    ahead: HashMap<NodeId, NodeId>,
    /// The footnote whose reference mark takes its origin from the ink Typst
    /// prints it with. A footnote that starts a cell's, list item's or
    /// block's text is tagged at the top of its line, and its ink sits on
    /// the baseline.
    note_ink: Option<(Location, ItemRef)>,
    /// The scales, rotations and moves open around the walk, innermost
    /// last.
    transforms: Vec<Transformed>,
    /// What each glyph span's expression prints of the page counter.
    counts: HashMap<typst::syntax::Span, Option<counter::Count>>,
    tally: Tally,
}

/// A scale, rotation or move the transform probe brackets.
struct Transformed {
    /// It lays its content out at the size it draws it, so the flow gives
    /// its ink the box it is drawn in.
    reflow: bool,
    /// How far a move draws its content from where it lays it out.
    shift: Option<(f64, f64)>,
    /// The walk has met the group that draws its content scaled or
    /// rotated.
    met: bool,
    /// The box the flow gives its content, where that group draws it in
    /// another.
    flow: Option<Rect>,
}

fn doc_info(document: &PagedDocument, options: &Options) -> DocInfo {
    use typst::model::Document;
    let info = document.info();
    let joined = |items: &[_], sep: &str| (!items.is_empty()).then(|| items.join(sep));
    DocInfo {
        title: options
            .title
            .clone()
            .or_else(|| info.title.as_ref().map(ToString::to_string)),
        author: joined(&info.author, "; "),
        description: info.description.as_ref().map(ToString::to_string),
        keywords: joined(&info.keywords, ", "),
        language: None,
    }
}

/// The Layout IR of `document`, compiled from `world`'s sources.
pub fn read(document: &PagedDocument, world: &dyn World, options: &Options) -> LayoutDoc {
    let mut r = Reader {
        flow: document.introspector(),
        world,
        max_raster_side: options.max_raster_side,
        out: LayoutDoc {
            info: doc_info(document, options),
            ..LayoutDoc::default()
        },
        stack: Vec::new(),
        saved: Vec::new(),
        unfinished: HashMap::new(),
        by_loc: HashMap::new(),
        fonts: HashMap::new(),
        images: HashMap::new(),
        origins: HashMap::new(),
        page: 0,
        probe: None,
        number_text: None,
        edges: HashMap::new(),
        backdrops: HashMap::new(),
        paint: None,
        rail: None,
        extents: HashMap::new(),
        cell_pads: HashSet::new(),
        sizings: HashMap::new(),
        shared_aligns: HashMap::new(),
        in_raster: 0,
        corner: None,
        toc_led: None,
        before_notes: false,
        page_text: DEFAULT_TEXT_SIZE,
        equations: Vec::new(),
        held: None,
        spread: spread::spread_equations(document),
        cut: Vec::new(),
        depth: 0,
        boxes: HashMap::new(),
        refs: HashMap::new(),
        within: HashMap::new(),
        shown_as: Vec::new(),
        ahead: HashMap::new(),
        note_ink: None,
        transforms: Vec::new(),
        counts: HashMap::new(),
        tally: Tally::default(),
    };
    let mut guessed = Vec::new();
    for (i, page) in document.pages().iter().enumerate() {
        r.page = i as u32;
        r.probe = None;
        r.number_text = None;
        r.page_text = page_probe(&page.frame)
            .and_then(|d| length(&d.get("size").ok()?.clone(), 0.0))
            .unwrap_or(DEFAULT_TEXT_SIZE);
        let size = [page.frame.width().to_pt(), page.frame.height().to_pt()];
        r.out.pages.push(Page {
            size,
            setup: ASSUMED_SETUP,
            number: page.number as u64,
            number_text: None,
            fill: page_fill(&page.fill),
            items: Vec::new(),
        });
        r.walk(&page.frame, Transform::identity());
        let setup = r.probe.as_ref().and_then(|d| page_setup(d, size));
        if setup.is_none() {
            r.tally.count(Code::MarginsAssumed, "", 1);
        }
        let p = &mut r.out.pages[i];
        p.setup = setup.unwrap_or(ASSUMED_SETUP);
        // Without the page probe, as where probes are disabled, the number
        // a page prints is taken to be its count in arabic numerals.
        p.number_text = match &r.probe {
            Some(_) => r.number_text.take(),
            None => {
                guessed.push(i);
                Some(page.number.to_string())
            }
        };
    }
    if !counts_alone(&r.out, &guessed) {
        for &i in &guessed {
            r.out.pages[i].number_text = None;
        }
    }
    r.flush_cut();
    let mut refs: Vec<_> = std::mem::take(&mut r.refs).into_iter().collect();
    refs.sort_unstable_by_key(|&(_, (place, _))| place);
    for (target, (place, uses)) in refs {
        let within = r.within.get(&target).filter(|&&n| n != 0);
        match r.by_loc.get(&target).or(within) {
            Some(&n) => {
                let n = r.ahead.get(&n).copied().unwrap_or(n);
                r.out.nodes[n].bookmarks.push(bookmark_name(place));
            }
            None => r.tally.count(Code::LinkInternal, "", uses),
        }
    }
    r.out.notices = r.tally.notices();
    let mut out = r.out;
    let origins = r.origins;
    let sizings = std::mem::take(&mut r.sizings);
    let extents = std::mem::take(&mut r.extents);
    normalize(&mut out, &Typst);
    measure_tables(&mut out, &origins, &sizings, &extents);
    out
}

/// The bookmark on the element the `place`th reference target is.
fn bookmark_name(place: usize) -> String {
    format!("_Ref{place}")
}

/// Whether every number the headers and footers of `pages` print is that
/// page's own count, so a guessed page number is not a total, a chapter or
/// a count that starts elsewhere.
fn counts_alone(doc: &LayoutDoc, pages: &[usize]) -> bool {
    pages.iter().all(|&i| {
        let page = &doc.pages[i];
        let own = page.number.to_string();
        page.items.iter().all(|item| {
            let ItemKind::Text(t) = &item.kind else {
                return true;
            };
            let chrome = doc
                .ancestor(item.node, |k| {
                    matches!(
                        k,
                        NodeKind::Artifact {
                            kind: crate::layout::ArtifactKind::Header
                                | crate::layout::ArtifactKind::Footer
                                | crate::layout::ArtifactKind::PageNumber
                        }
                    )
                })
                .is_some();
            !chrome
                || t.text
                    .split(|c: char| !c.is_ascii_digit())
                    .filter(|d| !d.is_empty())
                    .all(|d| d == own)
        })
    })
}

/// `f` run with an engine outside the compile, over `world` and the
/// compiled document's introspector `flow`.
fn with_engine<T>(
    world: &dyn World,
    flow: &dyn typst::introspection::Introspector,
    f: impl FnOnce(&mut typst::engine::Engine) -> T,
) -> T {
    use typst::comemo::Track;
    let traced = typst::engine::Traced::default();
    let mut sink = typst::engine::Sink::new();
    let mut engine = typst::engine::Engine {
        library: world.library(),
        world: world.track(),
        introspector: typst::utils::Protected::new(flow.track()),
        traced: traced.track(),
        sink: sink.track_mut(),
        route: typst::engine::Route::default(),
    };
    f(&mut engine)
}

impl Reader<'_> {
    /// Whether a pad opening under `top` is the one Typst sets a cell's body
    /// in for the cell's inset: the first pad directly in a cell with an
    /// inset, past the cell's alignment and the text styles a show rule
    /// wraps the cell in, such as small caps or strong.
    fn cell_pad(&mut self, top: NodeId) -> bool {
        let mut at = top;
        while matches!(self.out.nodes[at].kind, NodeKind::Align { .. })
            || self.out.nodes[at].kind.is_inline()
        {
            match self.out.nodes[at].parent {
                Some(p) => at = p,
                None => return false,
            }
        }
        let NodeKind::Cell { inset, .. } = self.out.nodes[at].kind else {
            return false;
        };
        let padded = [inset.top, inset.right, inset.bottom, inset.left]
            .iter()
            .any(|&s| s != 0.0);
        padded && self.cell_pads.insert(at)
    }

    /// Whether `top` is inside a line of text, where a pad's edges set no
    /// paragraph's.
    fn in_line(&self, top: NodeId) -> bool {
        let mut at = Some(top);
        while let Some(n) = at {
            let kind = &self.out.nodes[n].kind;
            if kind.is_inline() || kind.forms_paragraph() {
                return true;
            }
            if matches!(kind, NodeKind::Block { .. }) || kind.flow() == Flow::Container {
                return false;
            }
            at = self.out.nodes[n].parent;
        }
        false
    }

    fn top(&self) -> Option<NodeId> {
        match self.stack.last() {
            Some(o) => o.node,
            None => Some(0),
        }
    }

    fn hidden(&self) -> bool {
        self.stack.last().is_some_and(|o| o.hidden)
    }

    fn add_node(&mut self, kind: NodeKind) -> NodeId {
        let parent = self.top().unwrap_or(0);
        self.add_node_under(parent, kind)
    }

    fn add_node_under(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = self.out.nodes.len();
        self.out.nodes.push(Node::new(Some(parent), kind));
        self.out.nodes[parent].children.push(Child::Node(id));
        id
    }

    fn push(&mut self, key: Key, node: Option<NodeId>, hide: bool) {
        let hidden = hide || self.hidden();
        self.stack.push(Open { key, node, hidden });
    }

    /// Sets aside what the flow has open, at a barrier's start.
    fn set_aside(&mut self) -> Aside {
        let equations = std::mem::take(&mut self.equations);
        self.in_raster -= equations.len() as u32;
        Aside {
            equations,
            held: self.held.take(),
        }
    }

    /// Restores what [`Self::set_aside`] set aside, at the barrier's end.
    fn restore(&mut self, aside: Aside) {
        self.in_raster += aside.equations.len() as u32;
        self.equations = aside.equations;
        self.held = aside.held;
    }

    /// Closes the element at `loc`.
    fn close(&mut self, loc: Location) {
        if let Some(i) = self.stack.iter().rposition(|o| o.key == Key::Elem(loc)) {
            self.truncate(i, true);
        }
    }

    /// Closes everything open from `i` up. Brackets an element's end cuts
    /// wait for a close marker right after it, since Typst tags an element
    /// before the zero-width markers that trail it.
    fn truncate(&mut self, i: usize, end: bool) {
        let above: Vec<Bracket> = self.stack[i + 1..]
            .iter()
            .filter_map(|o| match o.key {
                Key::Bracket(k) => Some(k),
                Key::Elem(_) => None,
            })
            .collect();
        let clean = above.len() == self.stack.len() - i - 1;
        if end && clean {
            self.flush_cut();
            self.cut = above;
        } else if above.iter().any(|k| k.hinted()) {
            self.tally.raise(Code::HintUnclosed, "");
        }
        self.stack.truncate(i);
    }

    /// Raises the notice for the document's own brackets an element's end cut that no
    /// close marker right after it claimed.
    fn flush_cut(&mut self) {
        if self.cut.drain(..).any(|k| k.hinted()) {
            self.tally.raise(Code::HintUnclosed, "");
        }
    }

    /// Typst tags an element after the zero-width markers that lead it, so a
    /// bracket whose open marker leads an element and whose close falls
    /// inside it is read as opened inside it: the element takes the
    /// bracket's place, and the bracket takes what the element holds so
    /// far. The bracket's stack index after the move, when the bracket at
    /// `i` is such a one.
    fn lead_in(&mut self, i: usize) -> Option<usize> {
        let Open {
            key: Key::Bracket(_),
            node: Some(b),
            ..
        } = self.stack[i]
        else {
            return None;
        };
        let Some(Open {
            key: Key::Elem(_),
            node: Some(e),
            ..
        }) = self.stack.get(i + 1).copied()
        else {
            return None;
        };
        if self.out.nodes[b].children != [Child::Node(e)] {
            return None;
        }
        let parent = self.out.nodes[b].parent.expect("a bracket has a parent");
        let inner = std::mem::take(&mut self.out.nodes[e].children);
        for c in &inner {
            match c {
                Child::Node(n) => self.out.nodes[*n].parent = Some(b),
                Child::Item(r) => self.out.pages[r.page as usize].items[r.index as usize].node = b,
            }
        }
        self.out.nodes[b].children = inner;
        self.out.nodes[b].parent = Some(e);
        self.out.nodes[e].children = vec![Child::Node(b)];
        self.out.nodes[e].parent = Some(parent);
        for c in &mut self.out.nodes[parent].children {
            if *c == Child::Node(b) {
                *c = Child::Node(e);
            }
        }
        let open = self.stack.remove(i);
        self.stack.insert(i + 1, open);
        Some(i + 1)
    }

    /// Closes the bracket `kind` opened under the innermost open element,
    /// or leading it; a close with no such open is dropped.
    fn close_bracket(&mut self, kind: Bracket) {
        if self.cut.last() == Some(&kind) {
            self.cut.pop();
            return;
        }
        for i in (0..self.stack.len()).rev() {
            match self.stack[i].key {
                Key::Bracket(k) if k == kind => return self.truncate(i, false),
                Key::Elem(_) => {
                    if let Some(b) = i
                        .checked_sub(1)
                        .filter(|&b| self.stack[b].key == Key::Bracket(kind))
                    {
                        let at = self.lead_in(b).unwrap_or(b);
                        self.truncate(at, false);
                    }
                    return;
                }
                Key::Bracket(_) => {}
            }
        }
    }

    fn toc_entry(&self) -> Option<NodeId> {
        self.stack
            .iter()
            .rev()
            .filter_map(|o| o.node)
            .find(|&n| matches!(self.out.nodes[n].kind, NodeKind::TocEntry { .. }))
    }

    /// The node an outline entry's page number goes in: everything the entry
    /// prints after its leader closes.
    fn toc_page(&mut self) -> Option<NodeId> {
        let (entry, page) = self.toc_led?;
        if self.toc_entry() != Some(entry) {
            self.toc_led = None;
            return None;
        }
        if let Some(page) = page {
            return Some(page);
        }
        let page = self.add_node_under(self.top()?, NodeKind::TocPage);
        self.toc_led = Some((entry, Some(page)));
        Some(page)
    }

    fn ink(&mut self, kind: ItemKind) {
        let Some(node) = self.top() else { return };
        self.ink_under(node, kind);
    }

    fn ink_under(&mut self, node: NodeId, kind: ItemKind) {
        if self.in_raster == 0 {
            self.add_item(self.page, node, kind);
        }
    }

    fn add_item(&mut self, page: u32, node: NodeId, kind: ItemKind) {
        let at = ItemRef {
            page,
            index: self.out.pages[page as usize].items.len() as u32,
        };
        let page = &mut self.out.pages[page as usize];
        page.items.push(Item { node, kind });
        self.out.nodes[node].children.push(Child::Item(at));
    }

    fn image(&mut self, format: ImageFormat, bytes: &[u8], svg: Option<Vec<u8>>) -> ImageId {
        self.image_tiled(format, bytes, svg, None)
    }

    fn image_tiled(
        &mut self,
        format: ImageFormat,
        bytes: &[u8],
        svg: Option<Vec<u8>>,
        tile: Option<[f64; 2]>,
    ) -> ImageId {
        let corner = self.corner.take();
        let hash = typst::utils::hash128(&(
            bytes,
            tile.map(|t| t.map(f64::to_bits)),
            corner.map(f64::to_bits),
        ));
        let next = self.out.images.len();
        let id = *self.images.entry(hash).or_insert(next);
        if id == next {
            self.out.images.push(ImageData {
                format,
                bytes: bytes.to_vec(),
                svg,
                tile,
                corner,
            });
        }
        id
    }
}

/// What normalizing the layout asks of the engine that set it, answered by
/// Typst.
struct Typst;

impl Engine for Typst {
    fn could_wrap(&self, doc: &LayoutDoc, line: &Line, next: &Line) -> bool {
        could_wrap(doc, line, next)
    }

    fn reads_rtl(&self, lang: &str) -> bool {
        lang_rtl(lang)
    }
}
