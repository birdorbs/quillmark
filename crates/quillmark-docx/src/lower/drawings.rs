use std::collections::HashSet;

use crate::layout::{
    ArtifactKind, Child, Flow, Geometry, HAlign, ImageFormat, ItemKind, ItemRef, LineEnd, NodeId,
    NodeKind, PathOp, Rect,
};
use crate::model::{
    Anchor, AnchorFrom, Block, Blocks, Border, BreakKind, Cell, Drawing, DrawingContent, Indent,
    Inline, Line, Media, MediaKind, Paragraph, PathCmd, Placement, Run, RunContent, RunProps,
    ShapeGeometry, Stroke, TextBox, Texture, Twips, Wrap,
};

use super::paragraph::read_into;
use super::space::{self, Entry, Placed, Prev};
use super::{Ctx, Lower, border, hex, tw};

pub(super) const EMU_PER_PT: f64 = 12700.0;

pub(super) fn emu(pt: f64) -> i64 {
    (pt * EMU_PER_PT).round() as i64
}

/// The exact line height of the first paragraph in `blocks` that holds
/// something and has one, a table's cells read in order.
fn first_pitch(blocks: &[Block]) -> Option<f64> {
    let exact = |p: &Paragraph| match p.props.spacing.as_ref()?.line? {
        Line::Exact(v) if !p.content.is_empty() => Some(v as f64 / 20.0),
        _ => None,
    };
    blocks.iter().find_map(|b| match b {
        Block::Paragraph(p) => exact(p),
        Block::Table(t) => t
            .rows
            .iter()
            .flat_map(|r| &r.cells)
            .find_map(|c| first_pitch(&c.body.blocks).or_else(|| exact(&c.body.last))),
        _ => None,
    })
}

impl<'a> Lower<'a> {
    pub(super) fn picture(
        &mut self,
        image: usize,
        rect: Rect,
        alt: Option<String>,
        placement: Placement,
    ) -> Drawing {
        let next = self.media.len();
        let index = *self.media_of.entry(image).or_insert(next);
        if index == next {
            let data = &self.doc.images[image];
            self.media.push(Media {
                kind: match data.format {
                    ImageFormat::Png => MediaKind::Png,
                    ImageFormat::Jpeg => MediaKind::Jpeg,
                    ImageFormat::Gif => MediaKind::Gif,
                },
                bytes: data.bytes.clone(),
                svg: data.svg.clone(),
            });
        }
        let content = match self.doc.images[image].tile {
            Some([w, h]) => DrawingContent::Shape(crate::model::Shape {
                geometry: ShapeGeometry::Rect,
                fill: None,
                fill_alpha: None,
                stroke: None,
                texture: Some(Texture {
                    media: index,
                    size: [emu(w), emu(h)],
                }),
                gradient: None,
            }),
            None => DrawingContent::Picture(
                index,
                self.doc.images[image]
                    .corner
                    .map(|c| (c * 100_000.0).round() as u32),
            ),
        };
        Drawing {
            placement,
            width: emu(rect.width().max(1.0)),
            height: emu(rect.height().max(1.0)),
            content,
            descr: alt,
        }
    }

    /// Picture `image` anchored to `page` where it sits.
    pub(super) fn anchored_picture(
        &mut self,
        page: u32,
        image: usize,
        rect: Rect,
        alt: Option<String>,
    ) -> Entry {
        Entry::Drawing(page, self.page_picture(image, rect, alt, false))
    }

    /// A picture anchored to the page where Typst draws it in `rect`,
    /// `behind` the text or in front of it.
    fn page_picture(
        &mut self,
        image: usize,
        rect: Rect,
        alt: Option<String>,
        behind: bool,
    ) -> Drawing {
        self.z += 1;
        let placement = Placement::Anchor(Anchor {
            x: emu(rect.x0),
            y: emu(rect.y0),
            from: AnchorFrom::Page,
            behind_text: behind,
            z: self.z,
            wrap: Wrap::None,
        });
        self.picture(image, rect, alt, placement)
    }

    /// A picture Typst draws in `rect` and lays out in `flow`: a paragraph
    /// whose one line is as tall as `flow`, with the picture anchored in it
    /// where Typst draws it, in front of the text around, so Word gives it
    /// the space Typst gives it and prints it where Typst does.
    pub(super) fn drawn_apart(
        &mut self,
        r: ItemRef,
        image: usize,
        rect: Rect,
        alt: Option<String>,
        flow: Rect,
        ctx: &Ctx,
    ) -> Vec<Entry> {
        self.z += 1;
        let placement = Placement::Anchor(Anchor {
            x: emu(rect.x0 - ctx.left),
            y: emu(rect.y0 - flow.y0),
            from: AnchorFrom::Paragraph,
            behind_text: false,
            z: self.z,
            wrap: Wrap::None,
        });
        let drawing = self.picture(image, rect, alt, placement);
        let mut props = space::line_props(flow.height().max(0.05), false);
        props.keep_lines = true;
        let p = Paragraph {
            props,
            content: vec![Inline::Run(Run {
                props: RunProps::default(),
                content: vec![RunContent::Drawing(drawing)],
            })],
        };
        let at = Placed {
            page: r.page,
            baseline: flow.y1,
            pitch: flow.height(),
            key: None,
            spacing: 0.0,
            object: true,
            rule: false,
            end: Prev::Bottom(r.page, flow.y1),
            bottom: Some((r.page, flow.y1)),
            anchored: true,
            joined: false,
            under: None,
        };
        vec![Entry::Par(p, at)]
    }

    /// A drawn line or box as a shape anchored to the page where it sits.
    pub(super) fn shape(&mut self, shape: &crate::layout::Shape) -> Drawing {
        self.z += 1;
        // A line no longer across than its stroke is wide, as a filled bar
        // read as a rule is, runs along its middle: Word draws a line
        // corner to corner of its box, and its stroke about that.
        let mut rect = shape.rect;
        if let (Geometry::Line { .. }, Some((w, _))) = (&shape.geometry, shape.stroke) {
            if rect.height() <= w + 0.01 && rect.width() > rect.height() {
                let y = (rect.y0 + rect.y1) / 2.0;
                (rect.y0, rect.y1) = (y, y);
            } else if rect.width() <= w + 0.01 && rect.height() > rect.width() {
                let x = (rect.x0 + rect.x1) / 2.0;
                (rect.x0, rect.x1) = (x, x);
            }
        }
        let shape = &crate::layout::Shape {
            rect,
            ..shape.clone()
        };
        // A level line keeps its box flat: Word draws a line from corner to
        // corner, so any height would tilt it.
        let floor = match shape.geometry {
            Geometry::Line { .. } => 0.0,
            _ => 0.05,
        };
        Drawing {
            placement: Placement::Anchor(Anchor {
                x: emu(shape.rect.x0),
                y: emu(shape.rect.y0),
                from: AnchorFrom::Page,
                behind_text: shape.fill.is_some() && !matches!(shape.geometry, Geometry::Path(_)),
                z: self.z,
                wrap: Wrap::None,
            }),
            width: emu(shape.rect.width().max(floor)),
            height: emu(shape.rect.height().max(floor)),
            content: DrawingContent::Shape(crate::model::Shape {
                geometry: match &shape.geometry {
                    Geometry::Line { rising, .. } => ShapeGeometry::Line { rising: *rising },
                    Geometry::Rect => ShapeGeometry::Rect,
                    Geometry::RoundRect(radius) => {
                        let side = shape.rect.width().min(shape.rect.height()).max(0.05);
                        ShapeGeometry::RoundRect {
                            adjust: (radius / side * 100_000.0).round().clamp(0.0, 50_000.0) as u32,
                        }
                    }
                    Geometry::Path(ops) => {
                        let p = |[x, y]: [f64; 2]| [emu(x), emu(y)];
                        ShapeGeometry::Path(
                            ops.iter()
                                .map(|op| match *op {
                                    PathOp::Move(a) => PathCmd::Move(p(a)),
                                    PathOp::Line(a) => PathCmd::Line(p(a)),
                                    PathOp::Cubic(a, b, c) => PathCmd::Cubic([p(a), p(b), p(c)]),
                                    PathOp::Close => PathCmd::Close,
                                })
                                .collect(),
                        )
                    }
                },
                fill: shape.fill.map(hex),
                fill_alpha: alpha(shape.opacity.fill),
                texture: None,
                gradient: shape.gradient.as_ref().map(|g| crate::model::Gradient {
                    stops: g
                        .stops
                        .iter()
                        .map(|&(at, c, o)| {
                            (
                                (at.clamp(0.0, 1.0) * 100_000.0).round() as u32,
                                hex(c),
                                alpha(o * shape.opacity.fill),
                            )
                        })
                        .collect(),
                    angle: (g.angle.rem_euclid(360.0) * 60_000.0).round() as u32 % 21_600_000,
                }),
                stroke: shape.stroke.filter(|&(w, _)| w > 0.0).map(|(w, c)| Stroke {
                    width: emu(w),
                    dash: shape.dash.as_deref().and_then(|d| dash_of(d, w)),
                    color: hex(c),
                    alpha: alpha(shape.opacity.stroke),
                }),
            }),
            descr: None,
        }
    }

    /// The one horizontal stroked line block `n` draws and nothing else, as
    /// Typst lays out a `line` in the flow.
    pub(super) fn rule_of(&self, n: NodeId) -> Option<ItemRef> {
        let mut found = None;
        for m in self.doc.subtree(n) {
            if !matches!(self.kind(m), NodeKind::Block { .. }) {
                return None;
            }
            for c in &self.doc.nodes[m].children {
                let Child::Item(r) = c else { continue };
                let ItemKind::Shape(s) = &self.doc.item(*r).kind else {
                    return None;
                };
                let (
                    Geometry::Line {
                        horizontal: true, ..
                    },
                    Some(_),
                ) = (&s.geometry, s.stroke)
                else {
                    return None;
                };
                if found.replace(*r).is_some() {
                    return None;
                }
            }
        }
        found
    }

    /// A line in the flow as an empty paragraph whose bottom border spans
    /// it, so it moves with the text around it.
    pub(super) fn rule(&mut self, r: ItemRef, ctx: &Ctx) -> Vec<Entry> {
        self.consumed.insert(r);
        let ItemKind::Shape(shape) = self.doc.item(r).kind.clone() else {
            return Vec::new();
        };
        let (w, color) = shape.stroke.expect("a stroked rule");
        let rect = shape.rect;
        let right_edge = self.right_edge(ctx, r.page);
        let indent = |d: f64| (d.abs() >= 0.25).then(|| tw(d));
        let (left, right) = (indent(rect.x0 - ctx.left), indent(right_edge - rect.x1));
        let mut props = space::line_props(0.05, false);
        if left.is_some() || right.is_some() {
            props.indent = Some(Indent {
                left,
                right,
                first: None,
            });
        }
        props.bottom_border = border(Some((w, color))).map(|b| Border {
            style: super::dash_style(shape.dash.as_deref(), w),
            ..b
        });
        let at = Placed {
            page: r.page,
            baseline: rect.y1,
            pitch: rect.height(),
            key: None,
            spacing: 0.0,
            object: false,
            rule: true,
            end: Prev::Bottom(r.page, rect.y1),
            bottom: Some((r.page, rect.y1)),
            anchored: false,
            joined: false,
            under: None,
        };
        vec![Entry::Par(
            Paragraph {
                props,
                content: Vec::new(),
            },
            at,
        )]
    }

    /// The backdrops of painted block or box `n`, on any page.
    pub(super) fn backdrops_of(
        &self,
        n: NodeId,
    ) -> impl Iterator<Item = (ItemRef, &'a crate::layout::Shape)> + use<'a, '_> {
        self.doc.nodes[n].children.iter().filter_map(|c| match c {
            Child::Item(r) => match &self.doc.item(*r).kind {
                ItemKind::Shape(s) if s.backdrop.is_some() => Some((*r, s)),
                _ => None,
            },
            _ => None,
        })
    }

    /// The backdrop of painted block or box `n` on `page`.
    pub(super) fn backdrop(&self, n: NodeId, page: u32) -> Option<&'a crate::layout::Shape> {
        self.backdrops_of(n)
            .find_map(|(r, s)| (r.page == page).then_some(s))
    }

    /// Whether a shape under `n` is an underline's, strike's or highlight's,
    /// which `n` is or holds through inline elements and paragraphs, as
    /// Typst splits an underline's content into paragraphs.
    pub(super) fn decorates(&self, n: NodeId) -> bool {
        let mut at = Some(n);
        while let Some(m) = at {
            match self.kind(m) {
                k if k.decorates() => return true,
                k if k.passes_decoration() => at = self.doc.nodes[m].parent,
                _ => return false,
            }
        }
        false
    }

    /// Whether Word can paint `n`'s backdrop as the shading and borders of
    /// its text: `n` holds running text and nothing else that draws.
    pub(super) fn framed(&self, n: NodeId) -> bool {
        if self.in_line(n) && self.tall(n) || self.pill(n) {
            return false;
        }
        let mut text = false;
        for m in self.doc.subtree(n) {
            let kind = self.kind(m);
            if m != n && !matches!(kind.flow(), Flow::Paragraph | Flow::Inline | Flow::Bracket) {
                return false;
            }
            let decoration = self.decorates(m);
            for c in &self.doc.nodes[m].children {
                let Child::Item(r) = c else { continue };
                match &self.doc.item(*r).kind {
                    ItemKind::Text(_) => text = true,
                    ItemKind::Mark(_) => {}
                    ItemKind::Shape(s)
                        if decoration || (m == n && (s.backdrop.is_some() || s.edge)) => {}
                    _ => return false,
                }
            }
        }
        text
    }

    /// Whether `n` is a filled card rounded more than slightly around one
    /// paragraph on one page whose lines do not wrap, or a box around one
    /// line of text, as a badge or pill is,
    /// which Word draws as a rounded rectangle behind its text: a frame would
    /// square its corners, and text that does not wrap is not retyped to
    /// outgrow it.
    pub(super) fn pill(&self, n: NodeId) -> bool {
        let rounded = self.doc.nodes[n].children.iter().any(|c| match c {
            Child::Item(r) => matches!(&self.doc.item(*r).kind,
                ItemKind::Shape(s) if s.backdrop.is_some() && s.fill.is_some()
                    && matches!(s.geometry, Geometry::RoundRect(radius)
                        if radius >= 4.0 || radius > s.rect.width().min(s.rect.height()) / 4.0)),
            _ => false,
        });
        if !rounded {
            return false;
        }
        let pars: Vec<NodeId> = self
            .doc
            .subtree(n)
            .into_iter()
            .filter(|&m| !self.doc.nodes[m].lines.is_empty())
            .collect();
        if pars.is_empty() && self.in_line(n) {
            let baselines: Vec<f64> = self
                .doc
                .subtree(n)
                .into_iter()
                .flat_map(|m| self.doc.nodes[m].children.iter())
                .filter_map(|c| match c {
                    Child::Item(r) => match &self.doc.item(*r).kind {
                        ItemKind::Text(t) => Some(t.origin[1]),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            return baselines
                .first()
                .is_some_and(|b| baselines.iter().all(|x| (x - b).abs() < 0.5));
        }
        let [par] = pars.as_slice() else {
            return false;
        };
        let lines = &self.doc.nodes[*par].lines;
        lines.iter().all(|l| {
            l.page == lines[0].page && !matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated)
        })
    }

    /// Whether `n` sits in a line of text, as the content of a box does.
    pub(super) fn in_line(&self, n: NodeId) -> bool {
        let mut at = Some(n);
        while let Some(m) = at {
            match self.kind(m) {
                NodeKind::NoBreak => return true,
                k if matches!(k.flow(), Flow::Inline | Flow::Bracket) => {}
                _ => return false,
            }
            at = self.doc.nodes[m].parent;
        }
        false
    }

    /// Whether `n`'s backdrop stands more than twice as tall as its text,
    /// which a run's shading, a line high, would not cover.
    fn tall(&self, n: NodeId) -> bool {
        let size = self
            .doc
            .subtree(n)
            .into_iter()
            .flat_map(|m| self.doc.nodes[m].children.iter())
            .filter_map(|c| match c {
                Child::Item(r) => match &self.doc.item(*r).kind {
                    ItemKind::Text(t) => Some(t.size),
                    _ => None,
                },
                _ => None,
            })
            .fold(0.0, f64::max);
        self.doc.nodes[n].children.iter().any(|c| match c {
            Child::Item(r) => matches!(&self.doc.item(*r).kind,
                ItemKind::Shape(s) if s.backdrop.is_some()
                    && s.rect.y1 - s.rect.y0 > 2.0 * size),
            _ => false,
        })
    }

    /// The shapes inside `n`'s inline content that no decoration explains,
    /// which a paragraph holds as anchored drawings.
    /// A fill-in rule set in one of `n`'s lines is the lines' to carry.
    pub(super) fn inline_shapes(&mut self, n: NodeId) -> Vec<Entry> {
        let doc = self.doc;
        let lined: HashSet<ItemRef> = doc.nodes[n]
            .lines
            .iter()
            .flat_map(|l| l.items.iter().copied())
            .collect();
        self.shapes_under(n, &lined)
    }

    fn shapes_under(&mut self, n: NodeId, lined: &HashSet<ItemRef>) -> Vec<Entry> {
        let kids = self.doc.nodes[n].children.clone();
        let mut out = Vec::new();
        for c in kids {
            match c {
                Child::Item(r)
                    if matches!(self.doc.item(r).kind, ItemKind::Shape(_))
                        && !lined.contains(&r) =>
                {
                    out.extend(self.loose_item(r, &Ctx::default()));
                }
                Child::Node(m) if read_into(self.kind(m)) => {
                    out.extend(self.shapes_under(m, lined))
                }
                _ => {}
            }
        }
        out
    }

    /// The images inside `n`'s inline content that sit in no line of it, as
    /// a stack's or a block's inside a box do, anchored to the page where
    /// they sit.
    pub(super) fn inline_images(&mut self, n: NodeId) -> Vec<Entry> {
        let kids = self.doc.nodes[n].children.clone();
        let mut out = Vec::new();
        for c in kids {
            let Child::Node(m) = c else { continue };
            if !read_into(self.kind(m)) {
                continue;
            }
            for d in self.doc.nodes[m].children.clone() {
                let Child::Item(r) = d else { continue };
                let ItemKind::Image {
                    image, rect, alt, ..
                } = self.doc.item(r).kind.clone()
                else {
                    continue;
                };
                self.consumed.insert(r);
                out.push(self.anchored_picture(r.page, image, rect, alt));
            }
            out.extend(self.inline_images(m));
        }
        out
    }

    /// The drawings of `n`'s background that its page alone shows, behind
    /// the text where Typst draws them.
    pub(super) fn backdrops(&mut self, n: NodeId) -> Vec<Entry> {
        let mut out = Vec::new();
        for m in self.doc.subtree(n) {
            for c in self.doc.nodes[m].children.clone() {
                let Child::Item(r) = c else { continue };
                if !self.pages.is_own(r) {
                    continue;
                }
                self.consumed.insert(r);
                let mut entry = match self.doc.item(r).kind.clone() {
                    ItemKind::Shape(shape) => Entry::Drawing(r.page, self.shape(&shape)),
                    ItemKind::Image {
                        image, rect, alt, ..
                    }
                    | ItemKind::Raster {
                        image, rect, alt, ..
                    } => self.anchored_picture(r.page, image, rect, alt),
                    _ => continue,
                };
                if let Entry::Drawing(
                    _,
                    Drawing {
                        placement: Placement::Anchor(a),
                        ..
                    },
                ) = &mut entry
                {
                    a.behind_text = true;
                }
                out.push(entry);
            }
        }
        out
    }

    /// The pictures and textures `n` holds and nothing else, each anchored
    /// where Typst draws it: Word for Mac sets no shape inside a text box
    /// and clips a page-wide picture inside one.
    fn pictures_alone(&mut self, n: NodeId) -> Option<Vec<Drawing>> {
        let mut pictures = Vec::new();
        for m in self.doc.subtree(n) {
            for c in &self.doc.nodes[m].children {
                let Child::Item(r) = c else { continue };
                if self.pages.is_own(*r) {
                    continue;
                }
                match &self.doc.item(*r).kind {
                    ItemKind::Raster {
                        image, rect, alt, ..
                    }
                    | ItemKind::Image {
                        image, rect, alt, ..
                    } => pictures.push((*r, *image, *rect, alt.clone())),
                    ItemKind::Mark(_) => {}
                    _ => return None,
                }
            }
        }
        if pictures.is_empty() {
            return None;
        }
        let behind = matches!(
            self.kind(n),
            NodeKind::Artifact {
                kind: ArtifactKind::Background
            }
        );
        Some(
            pictures
                .into_iter()
                .map(|(r, image, rect, alt)| {
                    self.consumed.insert(r);
                    self.page_picture(image, rect, alt, behind)
                })
                .collect(),
        )
    }

    /// `n`'s content as a page-anchored text box where its ink sits, then
    /// the boxes of the places inside it, since Word nests no text box in
    /// another.
    pub(super) fn text_box(&mut self, n: NodeId, ctx: &Ctx) -> Vec<Drawing> {
        let Some(&(page, rect)) = self.doc.nodes[n].frames.first() else {
            return Vec::new();
        };
        if let Some(pictures) = self.pictures_alone(n) {
            return pictures;
        }
        let first = self
            .doc
            .subtree(n)
            .into_iter()
            .find(|&m| !self.doc.nodes[m].lines.is_empty());
        let setup = self.doc.pages[page as usize].setup;
        let size = self.doc.pages[page as usize].size;
        let (col_left, col_width) = (
            setup.margins.left,
            size[0] - setup.margins.left - setup.margins.right,
        );
        let align = first
            .map(|m| {
                let style = match self.kind(m) {
                    NodeKind::Par { style, .. } | NodeKind::InlineRun { style } => *style,
                    _ => None,
                };
                let outer = self
                    .doc
                    .ancestor(m, |k| matches!(k, NodeKind::Align { .. }))
                    .and_then(|a| match self.kind(a) {
                        NodeKind::Align { h } => Some(*h),
                        _ => None,
                    });
                outer.or(style.map(|s| s.align)).unwrap_or_default()
            })
            .unwrap_or_default();
        let excess = self
            .doc
            .subtree(n)
            .into_iter()
            .flat_map(|m| self.doc.nodes[m].lines.iter())
            .map(|l| self.excess(l))
            .fold(0.0, f64::max);
        let wraps = self
            .doc
            .subtree(n)
            .into_iter()
            .flat_map(|m| self.doc.nodes[m].lines.iter())
            .any(|l| matches!(l.end, LineEnd::Soft | LineEnd::Hyphenated));
        let tight = rect.width() + super::space::SPARE + excess;
        // The room either side of the ink: the column's where the ink sits
        // in the column, else the page's.
        let (lo, hi) = if rect.x0 >= col_left && rect.x1 <= col_left + col_width {
            (col_left, col_left + col_width)
        } else {
            (0.0, size[0])
        };
        let centre = (rect.x0 + rect.x1) / 2.0;
        let (x, width, wrap) = match align {
            // Wrapped lines fill the width Typst wrapped them in, so the ink
            // gives it; a single line takes all the room there is, since a
            // wider face in Word must not wrap it.
            HAlign::Start => (rect.x0, tight, wraps),
            HAlign::End if wraps => (rect.x1 - tight, tight, true),
            HAlign::End => (lo.min(rect.x0), rect.x1 - lo.min(rect.x0), true),
            _ if wraps => (centre - tight / 2.0, tight, true),
            _ => {
                let half = (centre - lo).min(hi - centre).max(tight / 2.0);
                (centre - half, 2.0 * half, true)
            }
        };
        // Word cuts off what a table reaches outside its box, and a table is
        // as wide as its columns, whose ink can leave either side empty.
        let (x, width, wrap) = match self.tables_across(n) {
            Some((x0, x1)) if align == HAlign::Center => {
                let half = (width / 2.0).max(centre - x0).max(x1 - centre);
                (centre - half, 2.0 * half, true)
            }
            Some((x0, x1)) => {
                let left = x.min(x0);
                (left, (x + width).max(x1) - left, true)
            }
            None => (x, width, wrap),
        };
        let inner = Ctx {
            left: x,
            width,
            align: ctx.align,
            page_number: ctx.page_number,
            ..Ctx::default()
        };
        self.boxed += 1;
        let entries = match self.kind(n) {
            NodeKind::Place { .. } | NodeKind::Artifact { .. } => self.children(n, &inner),
            _ => self.node(n, &inner),
        };
        self.boxed -= 1;
        let table_top = entries.iter().find_map(|e| match e {
            Entry::Par(..) | Entry::Toc(..) => Some(None),
            Entry::Table(_, rows) => Some(rows.top.filter(|t| t.0 == page).map(|t| t.1)),
            _ => None,
        });
        let (blocks, inner, _) = space::nested(entries, None, None, 0.0);
        let inner_boxes: Vec<Drawing> = inner.into_iter().map(|(_, d)| d).collect();
        let has_content = blocks.iter().any(|b| match b {
            Block::Paragraph(p) => !p.content.is_empty(),
            _ => true,
        });
        if !has_content {
            return inner_boxes;
        }
        let mut blocks = blocks;
        let mut lifted = Vec::new();
        lift_anchors(&mut blocks, &mut lifted);
        let draws_in_flow = blocks.iter().any(draws_in);
        let mut baselines: Vec<f64> = self
            .doc
            .subtree(n)
            .into_iter()
            .filter(|&m| {
                self.doc.ancestor(m, |k| {
                    matches!(k, NodeKind::Place { .. } | NodeKind::Artifact { .. })
                }) == Some(n)
            })
            .flat_map(|m| self.doc.nodes[m].lines.iter())
            .filter(|l| l.page == page)
            .map(|l| l.baseline)
            .collect();
        baselines.sort_by(f64::total_cmp);
        baselines.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        let (top, height) = match (baselines.first(), baselines.last()) {
            (Some(&a), Some(&b)) => {
                let stride = (baselines.len() >= 2).then(|| (b - a) / (baselines.len() - 1) as f64);
                let pitch = match (stride, first_pitch(&blocks)) {
                    (Some(s), Some(p)) => s.max(p),
                    (s, p) => s.or(p).unwrap_or(1.2 * rect.height().min(14.0).max(6.0)),
                };
                // A picture in the box's flow well above its first line, such
                // as one over a caption, starts the box; ink drawn apart from
                // the flow leaves the text where it is.
                let (above, below) = frame_edges(&blocks);
                let line_top = a - 0.8 * pitch - above;
                let top = if let Some(Some(top)) = table_top {
                    top
                } else if draws_in_flow && rect.y0 < line_top - 0.5 * pitch {
                    rect.y0
                } else {
                    line_top
                };
                (top, (b - top + 0.4 * pitch + below).max(rect.y1 - top))
            }
            _ => (rect.y0, rect.height()),
        };
        let height = height.max(stacked(&blocks) as f64 / 20.0);
        let width = blocks
            .iter()
            .filter_map(|b| match b {
                Block::Table(t) => Some(t.props.indent.unwrap_or(0) + t.props.width.unwrap_or(0)),
                _ => None,
            })
            .fold(width, |w, t| w.max(t as f64 / 20.0));
        self.z += 1;
        let mut out = vec![Drawing {
            placement: Placement::Anchor(Anchor {
                x: emu(x),
                y: emu(top),
                from: AnchorFrom::Page,
                behind_text: matches!(
                    self.kind(n),
                    NodeKind::Artifact {
                        kind: ArtifactKind::Background
                    }
                ),
                z: self.z,
                wrap: Wrap::None,
            }),
            width: emu(width.max(1.0)),
            height: emu(height.max(1.0)),
            content: DrawingContent::TextBox(TextBox {
                // Word centres or right-aligns a paragraph in a box that does
                // not wrap against no width, past the box's side.
                wrap: wrap
                    || blocks.iter().any(|b| {
                        matches!(b, Block::Paragraph(p)
                            if matches!(p.props.align, Some(crate::model::Align::Center | crate::model::Align::End)))
                    }),
                body: Blocks::from_blocks(blocks),
            }),
            descr: None,
        }];
        out.extend(inner_boxes);
        out.extend(lifted);
        out
    }

    /// The left and right edges of the tables that stand in the box of place
    /// `n` itself, with what a block paints behind one.
    fn tables_across(&self, n: NodeId) -> Option<(f64, f64)> {
        self.doc
            .subtree(n)
            .into_iter()
            .filter_map(|m| {
                let NodeKind::Table { columns, .. } = self.kind(m) else {
                    return None;
                };
                let holder = self.doc.ancestor(self.doc.nodes[m].parent?, |k| {
                    matches!(
                        k,
                        NodeKind::Table { .. } | NodeKind::Place { .. } | NodeKind::Artifact { .. }
                    )
                });
                if m != n && holder != Some(n) {
                    return None;
                }
                let (x0, x1) = (*columns.first()?, *columns.last()?);
                Some(match self.shading(m) {
                    Some(s) => (x0.min(s.rect.x0), x1.max(s.rect.x1)),
                    None => (x0, x1),
                })
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }
}

/// The least height Word sets `blocks` in, a wrapped paragraph taken as one
/// line.
fn stacked(blocks: &[Block]) -> Twips {
    let paragraph = |p: &Paragraph| {
        let Some(s) = p.props.spacing else { return 0 };
        let breaks = p
            .content
            .iter()
            .filter_map(|i| match i {
                Inline::Run(r) => Some(&r.content),
                _ => None,
            })
            .flatten()
            .filter(|c| matches!(c, RunContent::Break(BreakKind::Line)))
            .count();
        let line = match s.line {
            Some(Line::Exact(v) | Line::AtLeast(v)) => v,
            _ => 0,
        };
        s.before.unwrap_or(0) + s.after.unwrap_or(0) + line * (breaks as Twips + 1)
    };
    let cell = |c: &Cell| {
        let m = c.props.margins.unwrap_or_default();
        (
            m.top + m.bottom,
            stacked(&c.body.blocks) + paragraph(&c.body.last),
        )
    };
    blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => paragraph(p),
            Block::Table(t) => t
                .rows
                .iter()
                .map(|r| {
                    let (margins, text) = r
                        .cells
                        .iter()
                        .filter(|c| c.props.merge.is_none())
                        .map(cell)
                        .fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1)));
                    margins + text.max(r.props.min_height.unwrap_or(0))
                })
                .sum(),
            Block::Toc(_) => 0,
        })
        .sum()
}

/// The room the frames of the first and last paragraphs of `blocks` take
/// above and below their text, which Word adds to the paragraphs' height.
fn frame_edges(blocks: &[Block]) -> (f64, f64) {
    let edge = |b: Option<&Block>, side: usize| match b {
        Some(Block::Paragraph(p)) => p.props.frame.as_ref().map_or(0.0, |f| f.edge(side)),
        _ => 0.0,
    };
    (edge(blocks.first(), 0), edge(blocks.last(), 2))
}

/// Whether a drawing sits in the flow of `block`.
fn draws_in(block: &Block) -> bool {
    let runs = |p: &Paragraph| {
        p.content.iter().any(|i| {
            matches!(i, Inline::Run(r) if r.content.iter().any(|c| matches!(c, RunContent::Drawing(_))))
        })
    };
    match block {
        Block::Paragraph(p) => runs(p),
        Block::Table(t) => t
            .rows
            .iter()
            .flat_map(|r| r.cells.iter())
            .any(|c| c.body.blocks.iter().any(draws_in) || runs(&c.body.last)),
        Block::Toc(_) => false,
    }
}

/// Takes the drawings anchored to the page out of `blocks` into `out`: Word
/// for Mac draws no drawing anchored inside a text box.
fn lift_anchors(blocks: &mut [Block], out: &mut Vec<Drawing>) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => lift_from(p, out),
            Block::Table(t) => {
                for cell in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                    lift_anchors(&mut cell.body.blocks, out);
                    lift_from(&mut cell.body.last, out);
                }
            }
            Block::Toc(_) => {}
        }
    }
}

fn lift_from(p: &mut Paragraph, out: &mut Vec<Drawing>) {
    for inline in &mut p.content {
        if let Inline::Run(run) = inline {
            run.content.retain(|c| match c {
                RunContent::Drawing(d)
                    if matches!(
                        d.placement,
                        Placement::Anchor(Anchor {
                            from: AnchorFrom::Page,
                            ..
                        })
                    ) =>
                {
                    out.push(d.clone());
                    false
                }
                _ => true,
            });
        }
    }
}

/// DrawingML's opacity, in thousandths of a percent, for one below 1.
fn alpha(opacity: f64) -> Option<u32> {
    (opacity < 1.0).then(|| (opacity.clamp(0.0, 1.0) * 100_000.0).round() as u32)
}

/// A dash pattern in points as DrawingML lengths, thousandths of a percent of
/// the stroke's width `w`. A dash of no length, which Typst caps into a dot,
/// is drawn a width long out of its gap, as a flat-capped line shows nothing
/// of it.
fn dash_of(pattern: &[f64], w: f64) -> Option<Vec<u32>> {
    if pattern.is_empty() || w <= 0.0 {
        return None;
    }
    let mut lengths: Vec<f64> = pattern.to_vec();
    if lengths.len() % 2 == 1 {
        lengths.extend_from_within(..);
    }
    for pair in lengths.chunks_mut(2) {
        if pair[0] < w {
            let grow = w - pair[0];
            pair[0] = w;
            pair[1] = (pair[1] - grow).max(0.0);
        }
    }
    Some(
        lengths
            .iter()
            .map(|l| (l / w * 100_000.0).round().max(0.0) as u32)
            .collect(),
    )
}
