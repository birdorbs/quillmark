//! The walk over a page's frames: what each tag opens and each item inks.

use super::counter::{Count, count};
use super::geom::{
    EMBEDDINGS, drawn_kind, ink_box, justified, needs_raster, opacity, rgb, shaped_rtl, tracking,
    transformed, unshaped_advance,
};
use super::hints::{h_align, length, rel, shared_align, v_align};
use super::kinds::{cell_style, node_kind, smart_index};
use super::spread::{Piece, first_line};
use super::tables::{Extent, Tracks, rules};
use super::{HINT, Key, Open, Reader};
use crate::from_typst::tags::{marker, relocated};
use crate::layout::{
    ArtifactKind, Child, Counted, Equation, EquationNumber, FontFace, Geometry, Gradient, HAlign,
    ImageFormat, ItemKind, ItemRef, LineStyle, NodeId, NodeKind, Opacity, PathOp, PointHint, Rect,
    Rgb, Shape, SideStrokes, Sides, TextRun,
};
use crate::notice::Code;
use typst::foundations::{Content, Packed, Smart, StyleChain, Value};
use typst::introspection::{Introspector, Location, Tag};
use typst::layout::{
    Abs, Frame, FrameItem, GridCell, GridElem, GroupItem, HideElem, OuterHAlignment, PlaceElem,
    Point, Sides as TSides, Size, SpecificAlignment, Transform,
};
use typst::math::EquationElem;
use typst::model::{
    Destination, FootnoteBody, FootnoteElem, FootnoteEntry, LinkMarker, ParLineMarker, TableCell,
    TableElem,
};
use typst::pdf::{ArtifactElem, PdfMarkerTag, PdfMarkerTagKind, TableCellKind};
use typst::text::{RawLine, StandardAxes, TextItem};
use typst::visualize::{ExchangeFormat, ImageKind, Paint, RasterFormat};

/// The `Cell` node of a table or grid cell, whose elements share these
/// fields, and the alignment set rules in its body give all its content.
macro_rules! cell_kind {
    ($cell:expr, $header:expr, $size:expr, $rtl:expr) => {{
        let shared = shared_align(&$cell.body).and_then(|a| h_align(a, $rtl));
        let (fill, inset, borders) = cell_style(
            $cell.inset.get(StyleChain::default()),
            $cell.fill.get_ref(StyleChain::default()),
            &$cell.stroke.get_cloned(StyleChain::default()),
            $size,
        );
        let kind = NodeKind::Cell {
            col: smart_index($cell.x.get(StyleChain::default())),
            row: smart_index($cell.y.get(StyleChain::default())),
            colspan: $cell.colspan.get(StyleChain::default()).get() as u32,
            rowspan: $cell.rowspan.get(StyleChain::default()).get() as u32,
            header: $header,
            breakable: $cell.breakable.get(StyleChain::default()).unwrap_or(true),
            fill,
            inset,
            borders,
            align: shared.or(match $cell.align.get(StyleChain::default()) {
                typst::foundations::Smart::Custom(a) => h_align(a, $rtl),
                typst::foundations::Smart::Auto => None,
            }),
            valign: match $cell.align.get(StyleChain::default()) {
                typst::foundations::Smart::Custom(a) => v_align(a),
                typst::foundations::Smart::Auto => None,
            },
        };
        (kind, shared)
    }};
}

const LARGE_RASTER_PIXELS: f64 = 1_000_000.0;

/// The density a picture of a gradient alone is drawn at.
const SMOOTH_DPI: f64 = 96.0;

/// The thickness of `curve` where it is a level bar no thicker than a
/// rule, as Typst fills the stroke of a box on one side alone.
fn bar(curve: &typst::visualize::Curve) -> Option<f64> {
    use typst::visualize::CurveItem;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for item in &curve.0 {
        match item {
            CurveItem::Move(p) | CurveItem::Line(p) => {
                xs.push(p.x.to_pt());
                ys.push(p.y.to_pt());
            }
            CurveItem::Close => {}
            CurveItem::Cubic(..) => return None,
        }
    }
    if xs.len() != 4 {
        return None;
    }
    let span = |v: &[f64]| {
        let (lo, hi) = v
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        (
            lo,
            hi,
            v.iter()
                .all(|x| (x - lo).abs() < 1e-6 || (x - hi).abs() < 1e-6),
        )
    };
    let ((x0, x1, xa), (y0, y1, ya)) = (span(&xs), span(&ys));
    let (w, h) = (x1 - x0, y1 - y0);
    (xa && ya && h > 0.0 && h <= 3.0 && w >= 4.0 * h).then_some(h)
}

/// Whether `curve` is a rectangle whose corners are rounded by no more than
/// a quarter of its shorter side, which is a Word rounded rectangle rather
/// than a path.
fn slightly_rounded(curve: &typst::visualize::Curve) -> bool {
    rounding(curve).is_some_and(|(radius, side)| radius <= side / 4.0)
}

/// The corner radius and shorter side of `curve`, where it is a rectangle
/// with rounded corners.
fn rounding(curve: &typst::visualize::Curve) -> Option<(f64, f64)> {
    use typst::visualize::CurveItem;
    let mut points = Vec::new();
    let mut radius = 0.0_f64;
    let mut last = None;
    for item in &curve.0 {
        match item {
            CurveItem::Move(p) | CurveItem::Line(p) => {
                points.push(*p);
                last = Some(*p);
            }
            CurveItem::Cubic(_, _, p) => {
                let Some(from) = last else { return None };
                let (dx, dy) = ((p.x - from.x).to_pt().abs(), (p.y - from.y).to_pt().abs());
                if (dx - dy).abs() > 0.01 * dx.max(dy) + 0.01 {
                    return None;
                }
                radius = radius.max(dx);
                points.push(*p);
                last = Some(*p);
            }
            CurveItem::Close => {}
        }
    }
    let first = points.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in &points {
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    let on_edge = |p: &Point| {
        let near = |a: Abs, b: Abs| (a - b).to_pt().abs() < 0.01;
        near(p.x, x0) || near(p.x, x1) || near(p.y, y0) || near(p.y, y1)
    };
    let side = (x1 - x0).to_pt().min((y1 - y0).to_pt());
    (points.len() >= 4 && points.iter().all(on_edge) && radius > 0.0).then_some((radius, side))
}

/// The radius of `group`'s rounded clip as a share of its shorter side,
/// where all it paints is one image that fills the clip.
fn rounded_clip(group: &GroupItem) -> Option<f64> {
    fn images(frame: &Frame) -> Option<usize> {
        frame.items().try_fold(0, |n, (_, item)| match item {
            FrameItem::Image(..) => Some(n + 1),
            FrameItem::Group(g) => Some(n + images(&g.frame)?),
            FrameItem::Tag(_) | FrameItem::Link(..) => Some(n),
            _ => None,
        })
    }
    let clip = group.clip.as_ref()?;
    let (radius, side) = rounding(clip)?;
    if side <= 0.0 || images(&group.frame)? != 1 {
        return None;
    }
    let ink = super::geom::frame_box(&group.frame, Transform::identity())?;
    let c = clip.bbox(None);
    let near = |a: f64, b: Abs| (a - b.to_pt()).abs() < 0.5;
    (near(ink.x0, c.min.x)
        && near(ink.y0, c.min.y)
        && near(ink.x1, c.max.x)
        && near(ink.y1, c.max.y))
    .then(|| (radius / side).min(0.5))
}

/// Whether `item` gains from an SVG copy: it is drawn from vectors, holds no
/// image, whose SVG typst-svg nests with its text left live, and is drawn in
/// solid paints alone, since LibreOffice paints a gradient typst-svg writes as
/// one flat colour.
fn svg_worthy(item: &FrameItem) -> bool {
    let solid = |p: &Paint| matches!(p, Paint::Solid(_));
    match item {
        FrameItem::Group(group) => group.frame.items().all(|(_, i)| svg_worthy(i)),
        FrameItem::Shape(shape, _) => {
            shape.fill.iter().all(solid) && shape.stroke.iter().all(|s| solid(&s.paint))
        }
        FrameItem::Text(text) => solid(&text.fill) && text.stroke.iter().all(|s| solid(&s.paint)),
        FrameItem::Image(..) => false,
        _ => true,
    }
}

/// The steps a gradient is sampled at, so Word, which blends its stops in
/// sRGB, follows the colour space Typst blends in.
const GRADIENT_STEPS: usize = 10;

/// A linear gradient relative to its shape's own box, unturned, as stops
/// sampled evenly along it.
fn linear(gradient: &typst::visualize::Gradient, ts: Transform, rect: Rect) -> Option<Gradient> {
    use typst::visualize::{Gradient as G, RatioOrAngle, RelativeTo};
    let G::Linear(lin) = gradient else {
        return None;
    };
    let unturned = ts.kx.is_zero() && ts.ky.is_zero() && ts.sx.get() > 0.0 && ts.sy.get() > 0.0;
    if !unturned
        || gradient.unwrap_relative(false) != RelativeTo::Self_
        || rect.width() <= 0.0
        || rect.height() <= 0.0
    {
        return None;
    }
    let stops = (0..=GRADIENT_STEPS)
        .map(|i| {
            let t = i as f64 / GRADIENT_STEPS as f64;
            let c = gradient.sample(RatioOrAngle::Ratio(typst::layout::Ratio::new(t)));
            let paint = Paint::Solid(c);
            (t, rgb(&paint), opacity(&paint))
        })
        .collect();
    Some(Gradient {
        stops,
        angle: G::correct_aspect_ratio(
            lin.angle,
            typst::layout::Ratio::new(rect.width() / rect.height()),
        )
        .to_deg(),
    })
}

/// Whether an image of `size` set at `pos` under `ts` fills `rect` unturned.
fn whole(size: Size, pos: Point, ts: Transform, rect: Rect) -> bool {
    let unturned = ts.kx.is_zero() && ts.ky.is_zero() && ts.sx.get() > 0.0 && ts.sy.get() > 0.0;
    let r = transformed(pos, Point::zero(), size.to_point(), ts);
    let near = |a: f64, b: f64| (a - b).abs() < 0.5;
    unturned
        && near(r.x0, rect.x0)
        && near(r.y0, rect.y0)
        && near(r.x1, rect.x1)
        && near(r.y1, rect.y1)
}

/// `svg` with its text drawn as outlines in the faces Typst resolved, and
/// stretched to the box it is drawn in, as Typst stretches it.
fn outlined(svg: &typst::visualize::SvgImage) -> Vec<u8> {
    let tree = svg.tree();
    let written = tree.to_string(&usvg::WriteOptions::default());
    let root = written.split('>').next().unwrap_or_default();
    let view = if root.contains("viewBox") {
        String::new()
    } else {
        let size = tree.size();
        format!("viewBox=\"0 0 {} {}\" ", size.width(), size.height())
    };
    let attrs = format!("<svg {view}preserveAspectRatio=\"none\" ");
    written.replacen("<svg ", &attrs, 1).into_bytes()
}

/// The SVG copy of `group` where it clips one SVG image to its own box, as
/// an image that covers its box is: the image's SVG viewing only the part
/// the box shows.
fn cropped(group: &GroupItem) -> Option<Vec<u8>> {
    let clip = group.clip.as_ref()?;
    let size = group.frame.size();
    let bounds = clip.bbox(None);
    let near = |a: Abs, b: Abs| (a - b).to_pt().abs() < 0.5;
    if !near(bounds.min.x, Abs::zero())
        || !near(bounds.min.y, Abs::zero())
        || !near(bounds.max.x, size.x)
        || !near(bounds.max.y, size.y)
        || !group.transform.is_identity()
    {
        return None;
    }
    let mut items = group.frame.items();
    let (Some((at, FrameItem::Image(image, shown, _))), None) = (items.next(), items.next()) else {
        return None;
    };
    let ImageKind::Svg(svg) = image.kind() else {
        return None;
    };
    let mut written = String::from_utf8(outlined(svg)).ok()?;
    let root = written.split('>').next()?;
    let (view, width, height) = (
        value(root, "viewBox")?,
        value(root, "width")?,
        value(root, "height")?,
    );
    let numbers: Vec<f64> = written[view.clone()]
        .split([' ', ','])
        .filter(|v| !v.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [vx, vy, vw, vh] = numbers[..] else {
        return None;
    };
    let (sw, sh) = (shown.x.to_pt(), shown.y.to_pt());
    if sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let (cw, ch) = (size.x.to_pt() / sw * vw, size.y.to_pt() / sh * vh);
    let crop = format!(
        "{} {} {cw} {ch}",
        vx - at.x.to_pt() / sw * vw,
        vy - at.y.to_pt() / sh * vh,
    );
    let mut spans = [
        (view, crop),
        (width, cw.to_string()),
        (height, ch.to_string()),
    ];
    spans.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, text) in spans {
        written.replace_range(span, &text);
    }
    Some(written.into_bytes())
}

/// Where the value of the attribute `name` sits in the tag `root`.
fn value(root: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let start = root.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(start..start + root[start..].find('"')?)
}

/// `svg` with each `#rrggbbaa` fill and stroke split into its colour and an
/// opacity, which LibreOffice and Word read where they paint the eight-digit
/// form black.
fn opaque_colours(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = rest.find("=\"#") {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let name = head.rsplit(' ').next().unwrap_or_default();
        let hex = tail
            .get(3..11)
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        match hex {
            Some(hex) if matches!(name, "fill" | "stroke") && tail[11..].starts_with('"') => {
                let alpha = u8::from_str_radix(&hex[6..], 16).unwrap_or(255);
                let alpha = f64::from(alpha) / 255.0;
                out.push_str(&format!(
                    "=\"#{}\" {name}-opacity=\"{alpha:.3}\"",
                    &hex[..6]
                ));
                rest = &tail[12..];
            }
            _ => {
                out.push_str("=\"#");
                rest = &tail[3..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// An SVG copy past this size is left out, its picture kept as the PNG alone.
const MAX_SVG_BYTES: usize = 4 << 20;

/// The letters and digits `frame` paints, each as often as it paints it.
fn painted_letters(frame: &Frame, out: &mut Vec<char>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Text(t) => out.extend(t.text.chars().filter(|c| c.is_alphanumeric())),
            FrameItem::Group(g) => painted_letters(&g.frame, out),
            _ => {}
        }
    }
}

/// The largest size of the text `frame` sets, which in an equation is the
/// size of all but its scripts.
fn text_size(frame: &Frame) -> Option<f64> {
    frame
        .items()
        .filter_map(|(_, item)| match item {
            FrameItem::Text(t) => Some(t.size.to_pt()),
            FrameItem::Group(g) => text_size(&g.frame).map(|s| s * g.transform.sy.get().abs()),
            _ => None,
        })
        .reduce(f64::max)
}

impl Reader<'_> {
    /// Where `text` prints the page counter, in its text as the run keeps
    /// it, by the expressions its glyphs' spans name.
    fn counted(&mut self, text: &TextItem) -> Counted {
        let mut out = Counted::default();
        for g in &text.glyphs {
            let span = g.span.0;
            if span.is_detached() {
                continue;
            }
            let world = self.world;
            let Some(c) = *self
                .counts
                .entry(span)
                .or_insert_with(|| count(world, span))
            else {
                continue;
            };
            let slot = match c {
                Count::Page => &mut out.page,
                Count::Total => &mut out.total,
            };
            let r = g.range();
            *slot = Some(slot.map_or((r.start, r.end), |(a, b)| (a.min(r.start), b.max(r.end))));
        }
        let kept = |i: usize| -> usize {
            text.text[..i]
                .chars()
                .filter(|c| !EMBEDDINGS.contains(c))
                .map(char::len_utf8)
                .sum()
        };
        let keep = |r: Option<(usize, usize)>| r.map(|(a, b)| (kept(a), kept(b)));
        Counted {
            page: keep(out.page),
            total: keep(out.total),
        }
    }

    /// A picture of `item`'s ink in place: whether one was made, or `None`
    /// when no ink of it shows on the page.
    pub(super) fn raster(&mut self, item: &FrameItem, pos: Point, ts: Transform) -> Option<bool> {
        let alt = match item {
            FrameItem::Image(image, ..) => image.alt().map(str::to_string),
            _ => None,
        };
        let made = self.picture(item, pos, ts, alt, None)?;
        if let Some(ItemKind::Raster { .. }) = &made {
            self.tally.count(Code::Rasterized, drawn_kind(item, ts), 1);
        }
        Some(made.map(|kind| self.ink(kind)).is_some())
    }

    /// An unturned, unstroked rectangle filled with a tiling as one copy of
    /// the tiling's cell, which Word repeats across the rectangle.
    fn tiled(
        &mut self,
        shape: &typst::visualize::Shape,
        rect: Rect,
        ts: Transform,
    ) -> Option<ItemKind> {
        let Some(Paint::Tiling(tiling)) = &shape.fill else {
            return None;
        };
        let unturned = ts.kx.is_zero() && ts.ky.is_zero() && ts.sx.get() > 0.0 && ts.sy.get() > 0.0;
        if !unturned
            || shape.stroke.is_some()
            || !matches!(shape.geometry, typst::visualize::Geometry::Rect(_))
            || tiling.unwrap_relative(false) != typst::visualize::RelativeTo::Self_
            || self.top().is_none()
            || self.hidden()
        {
            return None;
        }
        let cell = tiling.size() + tiling.spacing();
        if cell.x.to_pt() <= 0.0 || cell.y.to_pt() <= 0.0 {
            return None;
        }
        let mut frame = Frame::hard(cell);
        frame.push_frame(Point::zero(), tiling.frame().clone());
        let page = typst_layout::Page {
            frame,
            bleed: TSides::default(),
            fill: Smart::Custom(None),
            numbering: None,
            supplement: Content::empty(),
            number: 1,
        };
        let side = f64::from(self.max_raster_side);
        let longer = cell.x.to_pt().max(cell.y.to_pt()) * ts.sx.get().max(ts.sy.get());
        let scale = (300.0_f64 / 72.0 * ts.sx.get().max(ts.sy.get())).min(side / longer);
        let png =
            crate::from_typst::render::png(&page, scale as f32, png::Compression::Balanced).ok()?;
        let tile = [cell.x.to_pt() * ts.sx.get(), cell.y.to_pt() * ts.sy.get()];
        let image = self.image_tiled(ImageFormat::Png, &png, None, Some(tile));
        Some(ItemKind::Raster {
            image,
            rect,
            alt: None,
            flow: self.flow_box(rect, ts),
        })
    }

    /// A picture of `item`'s ink on the page, at 300 dpi or at the density
    /// that keeps its longer side within a PNG render's, and across `span`
    /// when one is given: `None` when no ink of it shows on the page, and
    /// `Some(None)` when it could not be drawn.
    pub(super) fn picture(
        &mut self,
        item: &FrameItem,
        pos: Point,
        ts: Transform,
        alt: Option<String>,
        span: Option<(f64, f64)>,
    ) -> Option<Option<ItemKind>> {
        if self.top().is_none() || self.hidden() {
            return None;
        }
        let [w, h] = self.out.pages[self.page as usize].size;
        let rect = ink_box(item, pos, ts).map(|r| {
            let (x0, x1) = span.map_or((r.x0, r.x1), |(a, b)| (a.min(r.x0), b.max(r.x1)));
            Rect {
                x0: x0.max(0.0),
                y0: r.y0.max(0.0),
                x1: x1.min(w),
                y1: r.y1.min(h),
            }
        })?;
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return None;
        }
        let mut inner = Frame::soft(Size::zero());
        inner.push(pos, item.clone());
        let mut group = GroupItem::new(inner);
        group.transform = Transform::translate(Abs::pt(-rect.x0), Abs::pt(-rect.y0)).pre_concat(ts);
        let mut frame = Frame::hard(Size::new(Abs::pt(rect.width()), Abs::pt(rect.height())));
        frame.push(Point::zero(), FrameItem::Group(group));
        let page = typst_layout::Page {
            frame,
            bleed: TSides::default(),
            fill: Smart::Custom(None),
            numbering: None,
            supplement: Content::empty(),
            number: 1,
        };
        let side = f64::from(self.max_raster_side);
        // A shape painted with a gradient alone holds no edge a lower
        // density blurs.
        let smooth = matches!(item, FrameItem::Shape(shape, _)
            if shape.stroke.is_none() && matches!(shape.fill, Some(Paint::Gradient(_))));
        let dpi = if smooth { SMOOTH_DPI } else { 300.0 };
        let scale = (dpi / 72.0).min(side / rect.width().max(rect.height()));
        // A raster the size of a page spends most of its time in the encoder,
        // so it trades file size for a faster level; a small one, which a
        // document can hold thousands of, keeps the smaller file.
        let pixels = rect.width() * rect.height() * scale * scale;
        let compression = if pixels > LARGE_RASTER_PIXELS {
            png::Compression::Fast
        } else {
            png::Compression::Balanced
        };
        let Ok(png) = crate::from_typst::render::png(&page, scale as f32, compression) else {
            return Some(None);
        };
        let svg = match item {
            FrameItem::Image(image, size, _) => match image.kind() {
                ImageKind::Svg(svg) if whole(*size, pos, ts, rect) => Some(outlined(svg)),
                _ => None,
            },
            FrameItem::Group(group)
                if whole(
                    group.frame.size(),
                    pos,
                    ts.pre_concat(group.transform),
                    rect,
                ) =>
            {
                cropped(group)
            }
            _ => svg_worthy(item)
                .then(|| opaque_colours(&crate::from_typst::render::svg(&page)).into_bytes()),
        }
        .filter(|svg| svg.len() <= MAX_SVG_BYTES);
        let image = self.image(ImageFormat::Png, &png, svg);
        Some(Some(ItemKind::Raster {
            image,
            rect,
            alt,
            flow: self.flow_box(rect, ts),
        }))
    }

    /// Carries the equation `eq` as Office Math, or as one picture of
    /// everything painted between its start tag at `at` and its end tag, as
    /// wide as its advance when it is inline. Its ink is what follows the
    /// start tag in `rest` up to the end tag, or where Typst sets the end tag
    /// in another frame, the ink [`super::spread`] found for it. A display
    /// equation's item is held for the block that shows it. An equation
    /// with no Office Math form whose ink holds equations of its own is left
    /// to those, and one whose ink spans lines or pages is left to be read as
    /// text.
    pub(super) fn equation(
        &mut self,
        eq: &Packed<EquationElem>,
        at: Point,
        rest: &[(Point, FrameItem)],
        ts: Transform,
    ) {
        if self.in_raster > 0 || self.top().is_none() || self.hidden() {
            return;
        }
        let Some(loc) = eq.location() else { return };
        let block = eq.block.get(StyleChain::default());
        let end = rest
            .iter()
            .position(|(_, item)| matches!(item, FrameItem::Tag(Tag::End(l, ..)) if *l == loc));
        let (ink, line, whole, page, ts, span) = match end {
            Some(end) => {
                let mut inner = Frame::soft(Size::zero());
                for (pos, item) in &rest[..end] {
                    inner.push(*pos, item.clone());
                }
                let span = (!block).then(|| {
                    (
                        at.transform(ts).x.to_pt(),
                        rest[end].0.transform(ts).x.to_pt(),
                    )
                });
                let group = FrameItem::Group(GroupItem::new(inner));
                (group.clone(), group, true, self.page, ts, span)
            }
            None => {
                let pieces = self.spread.remove(&loc).unwrap_or_default();
                let Some(page) = pieces.first().map(|p| p.page) else {
                    return;
                };
                if !block && page != self.page {
                    self.tally.count(Code::EquationText, "", 1);
                    return;
                }
                let first = match block {
                    true => pieces.iter().take_while(|p| p.page == page).count(),
                    false => first_line(&pieces),
                };
                let whole = block && first == pieces.len();
                let line = placed(&pieces[..first]);
                let ink = placed(&pieces);
                (ink, line, whole, page, Transform::identity(), None)
            }
        };
        if let Some(kind) = self.office_math(eq, &ink, &line, ts, span) {
            return self.carry(loc, block, page, kind);
        }
        if let Some(end) = end {
            let mut inner = Vec::new();
            shown_equations(&rest[..end], &mut inner);
            if !inner.is_empty()
                && inner
                    .iter()
                    .all(|e| super::math::office_math(e, self.world, self.flow).is_some())
            {
                self.shown_as.push(loc);
                return;
            }
        }
        if !whole {
            self.tally.count(Code::EquationText, "", 1);
            return;
        }
        let source = eq.span().id().and_then(|id| {
            let source = self.world.source(id).ok()?;
            let range = source.find(eq.span())?.range();
            Some(source.text()[range].trim_matches('$').trim().to_string())
        });
        let alt = eq
            .alt
            .get_cloned(StyleChain::default())
            .map(|a| a.to_string())
            .or(source)
            .unwrap_or_else(|| eq.body.plain_text().to_string());
        let made = self.picture(&line, Point::zero(), ts, Some(alt), span);
        if let Some(Some(ItemKind::Raster { .. })) = &made {
            self.tally.count(Code::Rasterized, "equation", 1);
        }
        match made {
            Some(Some(kind)) => self.carry(loc, block, page, kind),
            Some(None) => self.tally.count(Code::PictureFailed, "equation", 1),
            None => {}
        }
    }

    /// Carries the equation at `loc` as `kind`, on `page`: inked where it is
    /// inline, held where it is a display equation. Nothing else is read
    /// until its end tag.
    fn carry(&mut self, loc: Location, block: bool, page: u32, kind: ItemKind) {
        match block {
            true => self.held = Some((page, kind)),
            false => self.ink(kind),
        }
        self.in_raster += 1;
        self.equations.push(loc);
    }

    /// The equation `eq` as Office Math, its letters checked against those
    /// `ink` paints and its box that of `line`, across `span` where it is
    /// inline: `None` where it has no Office Math form or no ink of it shows
    /// on the page.
    fn office_math(
        &mut self,
        eq: &Packed<EquationElem>,
        ink: &FrameItem,
        line: &FrameItem,
        ts: Transform,
        span: Option<(f64, f64)>,
    ) -> Option<ItemKind> {
        let (body, number) = super::math::office_math(eq, self.world, self.flow)?;
        let (FrameItem::Group(all), FrameItem::Group(g)) = (ink, line) else {
            return None;
        };
        let mut painted = Vec::new();
        painted_letters(&all.frame, &mut painted);
        let mut read = super::math::letters(&body);
        read.extend(
            number
                .iter()
                .flat_map(|n| n.chars())
                .filter(|c| c.is_alphanumeric()),
        );
        painted.sort_unstable();
        read.sort_unstable();
        if painted != read {
            return None;
        }
        let r = ink_box(line, Point::zero(), ts)?;
        let (x0, x1) = span.map_or((r.x0, r.x1), |(a, b)| (a.min(r.x0), b.max(r.x1)));
        let rect = Rect { x0, x1, ..r };
        let size = text_size(&g.frame)? * ts.sy.get().abs();
        let start = matches!(
            eq.number_align.get(StyleChain::default()),
            SpecificAlignment::H(OuterHAlignment::Start | OuterHAlignment::Left)
                | SpecificAlignment::Both(OuterHAlignment::Start | OuterHAlignment::Left, _)
        );
        Some(ItemKind::Math(Equation {
            body,
            rect,
            size,
            number: number.map(|text| EquationNumber { text, start }),
            display: eq.block.get(StyleChain::default()),
        }))
    }

    /// Places the held picture of a display equation in the innermost open
    /// node. The walk is inside that picture then, so the raster guard of
    /// [`Self::ink_under`] does not apply.
    pub(super) fn place_held(&mut self) {
        if let (Some((page, kind)), Some(node)) = (self.held.take(), self.top()) {
            self.add_item(page, node, kind);
            if let Some(&eq) = self.equations.last() {
                self.within.insert(eq, node);
            }
            for eq in std::mem::take(&mut self.shown_as) {
                self.within.insert(eq, node);
            }
        }
    }

    pub(super) fn walk(&mut self, frame: &Frame, ts: Transform) {
        self.depth += 1;
        let items = frame.items().as_slice();
        for (i, (pos, item)) in items.iter().enumerate() {
            let rail = self.rail.take();
            match item {
                FrameItem::Group(group) => {
                    self.meet_transform(group, *pos, ts);
                    let raster = self.in_raster == 0
                        && needs_raster(group, ts)
                        && match self.raster(item, *pos, ts) {
                            Some(false) => {
                                self.tally
                                    .count(Code::PictureFailed, drawn_kind(item, ts), 1);
                                false
                            }
                            _ => true,
                        };
                    if raster {
                        self.in_raster += 1;
                    }
                    let outer_corner = self.corner;
                    if let Some(c) = rounded_clip(group) {
                        self.corner = Some(c);
                    }
                    let ts = ts
                        .pre_concat(Transform::translate(pos.x, pos.y))
                        .pre_concat(group.transform);
                    let separator = group.parent.is_none()
                        && matches!(items.get(i + 1), Some((_, FrameItem::Group(next)))
                            if next.parent.is_some_and(|p| self.flow.elements().get_by_loc(&p.location)
                                .is_some_and(|e| e.is::<FootnoteElem>())));
                    let inner_notes = self.before_notes || separator;
                    let outer_notes = std::mem::replace(&mut self.before_notes, inner_notes);
                    let barrier = group
                        .parent
                        .map(|p| p.location)
                        .filter(|&l| relocated(self.flow, l));
                    match barrier {
                        Some(loc) => {
                            if !self.by_loc.contains_key(&loc) {
                                self.float_ahead(loc);
                            }
                            let node = self.by_loc.get(&loc).copied().unwrap_or(0);
                            let outer = std::mem::replace(
                                &mut self.stack,
                                vec![Open {
                                    key: Key::Elem(loc),
                                    node: Some(node),
                                    hidden: false,
                                }],
                            );
                            let aside = self.set_aside();
                            self.walk(&group.frame, ts);
                            self.restore(aside);
                            self.stack = outer;
                        }
                        None => match group.parent.map(|p| p.location) {
                            Some(loc) => self.logical_child(loc, &group.frame, ts),
                            None => self.walk(&group.frame, ts),
                        },
                    }
                    self.before_notes = outer_notes;
                    self.corner = outer_corner;
                    if raster {
                        self.in_raster -= 1;
                    }
                }
                FrameItem::Tag(Tag::Start(elem, _)) => {
                    if let Some(eq) = elem.to_packed::<EquationElem>() {
                        self.equation(eq, *pos, &items[i + 1..], ts);
                    }
                    let inside = self
                        .equations
                        .last()
                        .is_some_and(|&eq| elem.location() != Some(eq));
                    let grid = elem.is::<GridElem>()
                        || elem.is::<GridCell>()
                        || elem.is::<TableElem>()
                        || elem.is::<TableCell>();
                    if inside && grid {
                        self.place_held();
                        continue;
                    }
                    let target = elem
                        .is::<LinkMarker>()
                        .then(|| self.internal_link(elem, &items[i + 1..]))
                        .flatten();
                    let open = self.stack.len();
                    if let (Some(loc), Some(top)) = (elem.location(), self.top()) {
                        self.within.entry(loc).or_insert(top);
                    }
                    self.start(elem, pos.transform(ts));
                    if let (Some(target), Some(loc)) = (target, elem.location()) {
                        self.reference(target, loc);
                    }
                    if self.held.is_some() && self.stack.len() > open {
                        self.place_held();
                    }
                }
                FrameItem::Tag(Tag::End(loc, ..)) => {
                    if self.note_ink.is_some_and(|(l, _)| l == *loc) {
                        self.note_ink = None;
                    }
                    if self.equations.last() == Some(loc) {
                        self.place_held();
                        self.equations.pop();
                        self.in_raster -= 1;
                    }
                    if let Some(i) = self.saved.iter().rposition(|(l, ..)| l == loc) {
                        let (_, stack, aside) = self.saved.remove(i);
                        self.stack = stack;
                        self.restore(aside);
                        self.saved.truncate(i);
                    } else {
                        self.close(*loc);
                    }
                }
                FrameItem::Text(text) => {
                    if self.top().is_none() {
                        if let Some((_, r)) = self.note_ink.take() {
                            let at = pos.transform(ts);
                            let item = &mut self.out.pages[r.page as usize].items[r.index as usize];
                            if let ItemKind::Mark(PointHint::FootnoteRef { origin, .. }) =
                                &mut item.kind
                            {
                                *origin = [at.x.to_pt(), at.y.to_pt()];
                            }
                        }
                    }
                    if self.top().is_none() || self.hidden() {
                        continue;
                    }
                    if !self.edges.is_empty() {
                        self.resolve_edges(text);
                    }
                    if self.in_raster > 0 {
                        continue;
                    }
                    let info = text.font.info();
                    let axis = |tag| {
                        text.font
                            .variations()
                            .0
                            .iter()
                            .find(|(t, _)| *t == tag)
                            .map(|(_, v)| v.0 as f64)
                    };
                    let weight =
                        axis(StandardAxes::WGHT).unwrap_or(info.variant.weight.to_number() as f64);
                    let bold = weight >= 600.0;
                    let italic = axis(StandardAxes::ITAL).map_or_else(
                        || {
                            axis(StandardAxes::SLNT).map_or(
                                !matches!(info.variant.style, typst::text::FontStyle::Normal),
                                |s| s != 0.0,
                            )
                        },
                        |i| i >= 0.5,
                    );
                    let family = info.family.clone();
                    let monospace = info.flags.contains(typst::text::FontFlags::MONOSPACE);
                    let next = self.out.fonts.len();
                    let font = *self
                        .fonts
                        .entry((family.clone(), bold, italic))
                        .or_insert(next);
                    if font == next {
                        self.out.fonts.push(FontFace {
                            family,
                            bold,
                            italic,
                            weights: Vec::new(),
                            monospace,
                            small_caps: text.font.ttf().tables().gsub.is_some_and(|g| {
                                g.features
                                    .into_iter()
                                    .any(|f| f.tag == ttf_parser::Tag::from_bytes(b"smcp"))
                            }),
                            data: (text.font.index() == 0)
                                .then(|| text.font.data().as_slice().to_vec()),
                        });
                    }
                    let weights = &mut self.out.fonts[font].weights;
                    let weight = weight.round() as u16;
                    if !weights.contains(&weight) {
                        weights.push(weight);
                    }
                    let scale = ts.sy.get().abs();
                    let size = text.size.to_pt() * scale;
                    let width: f64 = text
                        .glyphs
                        .iter()
                        .map(|g| g.x_advance.at(text.size).to_pt())
                        .sum::<f64>()
                        * scale;
                    let tracking = tracking(text);
                    let natural: f64 = (text
                        .glyphs
                        .iter()
                        .map(|g| unshaped_advance(text, g).at(text.size).to_pt())
                        .sum::<f64>()
                        + tracking.unwrap_or(0.0) * text.glyphs.len().saturating_sub(1) as f64)
                        * scale;
                    let origin = pos.transform(ts);
                    let run = ItemKind::Text(TextRun {
                        origin: [origin.x.to_pt(), origin.y.to_pt()],
                        text: text.text.as_str().replace(EMBEDDINGS, ""),
                        font,
                        size,
                        fill: rgb(&text.fill),
                        width,
                        natural,
                        tracking: tracking.map(|t| t * scale),
                        justified: justified(text, tracking.unwrap_or(0.0)),
                        lang: Some(match &text.region {
                            Some(region) => format!("{}-{}", text.lang.as_str(), region.as_str()),
                            None => text.lang.as_str().to_string(),
                        }),
                        rtl: shaped_rtl(text),
                        ink_top: ink_box(item, *pos, ts).map(|r| origin.y.to_pt() - r.y0),
                        counted: self.counted(text),
                    });
                    match self.toc_page() {
                        Some(page) => self.ink_under(page, run),
                        None => self.ink(run),
                    }
                }
                FrameItem::Shape(shape, _) => {
                    if self.top().is_none() || self.hidden() || self.in_raster > 0 {
                        continue;
                    }
                    let flat = |p: &Paint| matches!(p, Paint::Solid(_));
                    let paint = shape
                        .fill
                        .as_ref()
                        .or(shape.stroke.as_ref().map(|s| &s.paint));
                    let bb = shape.geometry.bbox(shape.stroke.as_ref());
                    let rect = transformed(*pos, bb.min, bb.max, ts);
                    // Where Word cannot border the text, a stroke segment is a bar
                    // of its paint, or the outline of a box its segment runs round.
                    let edge = |rect: Rect, width: f64| {
                        let bar = rect.width().min(rect.height()) <= 2.0 * width + 0.5;
                        let c = paint.map(rgb);
                        ItemKind::Shape(Shape {
                            rect,
                            geometry: Geometry::Rect,
                            fill: if bar { c } else { None },
                            stroke: if bar { None } else { c.map(|c| (width, c)) },
                            opacity: Opacity {
                                fill: paint.map_or(1.0, opacity),
                                stroke: paint.map_or(1.0, opacity),
                            },
                            backdrop: None,
                            sides: None,
                            edge: true,
                            dash: None,
                            gradient: None,
                        })
                    };
                    let own = shape
                        .stroke
                        .as_ref()
                        .map(|s| (s.thickness.to_pt(), rgb(&s.paint)));
                    if let Some((node, width)) = rail
                        && Some(node) == self.top()
                        && paint.is_some_and(flat)
                    {
                        self.rail = rail;
                        if let Some(stroke) = own {
                            self.true_sides(stroke);
                            if self.round_outline(stroke) {
                                continue;
                            }
                        }
                        self.ink(edge(rect, own.map_or(width, |s| s.0)));
                        continue;
                    }
                    let (backdrop, filled, sides) = match shape.geometry {
                        typst::visualize::Geometry::Line(_) => None,
                        _ => self.backdrop(),
                    }
                    .map_or((None, false, None), |(i, f, s)| (Some(i), f, s));
                    let sides = sides
                        .filter(|_| !matches!(shape.geometry, typst::visualize::Geometry::Rect(_)));
                    if let (Some(_), Some(s)) = (backdrop, sides) {
                        let width = s.iter().flatten().map(|(w, ..)| *w).fold(0.0, f64::max);
                        self.rail = self.top().map(|n| (n, width));
                        let segment = sides.is_some_and(|sides| {
                            sides
                                .iter()
                                .flatten()
                                .any(|(_, c, _)| paint.map(rgb) == Some(*c))
                        });
                        if !filled
                            && segment
                            && matches!(shape.geometry, typst::visualize::Geometry::Curve(_))
                            && paint.is_some_and(flat)
                        {
                            self.ink(ItemKind::Shape(Shape {
                                rect,
                                geometry: Geometry::Rect,
                                fill: None,
                                stroke: None,
                                opacity: Opacity::default(),
                                backdrop,
                                sides,
                                edge: false,
                                dash: None,
                                gradient: None,
                            }));
                            self.ink(edge(rect, own.map_or(width, |s| s.0)));
                            if let Some(stroke) = own {
                                self.true_sides(stroke);
                            }
                            continue;
                        }
                    }
                    let decoration = self
                        .stack
                        .iter()
                        .rev()
                        .filter_map(|o| o.node)
                        .map(|n| &self.out.nodes[n].kind)
                        .take_while(|k| k.passes_decoration())
                        .any(NodeKind::decorates);
                    let path = match &shape.geometry {
                        typst::visualize::Geometry::Curve(curve)
                            if backdrop.is_none() && !decoration && !slightly_rounded(curve) =>
                        {
                            Some(
                                path_of(curve, shape, *pos, ts, rect)
                                    .filter(|_| !self.in_running_box()),
                            )
                        }
                        _ => None,
                    };
                    let ruled = match &shape.geometry {
                        typst::visualize::Geometry::Curve(c) if shape.stroke.is_none() => {
                            bar(c).zip(shape.fill.as_ref().filter(|p| flat(p)))
                        }
                        _ => None,
                    }
                    .filter(|_| backdrop.is_none() && !decoration && ts.ky.get() == 0.0);
                    let path = path.filter(|_| ruled.is_none());
                    let gradient = match &shape.fill {
                        Some(Paint::Gradient(g)) if backdrop.is_none() => linear(g, ts, rect),
                        _ => None,
                    };
                    if (path.as_ref().is_some_and(Option::is_none) && ruled.is_none())
                        || shape.fill.as_ref().is_some_and(|p| !flat(p)) && gradient.is_none()
                        || shape.stroke.as_ref().is_some_and(|s| !flat(&s.paint))
                    {
                        if let Some(tiled) = self.tiled(shape, rect, ts) {
                            self.ink(tiled);
                            continue;
                        }
                        self.raster(item, *pos, ts);
                        continue;
                    }
                    let rounded = match &shape.geometry {
                        typst::visualize::Geometry::Curve(c) if path.is_none() => {
                            rounding(c).map(|(radius, _)| radius * ts.sx.get().abs())
                        }
                        _ => None,
                    };
                    let geometry = match &shape.geometry {
                        _ if path.is_some() => Geometry::Path(path.flatten().unwrap_or_default()),
                        _ if let Some(radius) = rounded => Geometry::RoundRect(radius),
                        _ if ruled.is_some() => Geometry::Line {
                            rising: false,
                            horizontal: true,
                        },
                        typst::visualize::Geometry::Line(to) => Geometry::Line {
                            rising: (to.x.to_pt() > 0.0) != (to.y.to_pt() > 0.0)
                                && to.y.to_pt() != 0.0,
                            horizontal: to.y.to_pt() == 0.0 && ts.ky.get() == 0.0,
                        },
                        _ => Geometry::Rect,
                    };
                    self.ink(ItemKind::Shape(Shape {
                        rect,
                        geometry,
                        fill: match &gradient {
                            _ if ruled.is_some() => None,
                            Some(g) => g.stops.get(g.stops.len() / 2).map(|s| s.1),
                            None => shape.fill.as_ref().map(rgb),
                        },
                        stroke: match ruled {
                            Some((h, p)) => Some((h, rgb(p))),
                            None => shape
                                .stroke
                                .as_ref()
                                .map(|s| (s.thickness.to_pt(), rgb(&s.paint))),
                        },
                        opacity: Opacity {
                            fill: shape.fill.as_ref().map_or(1.0, opacity),
                            stroke: shape.stroke.as_ref().map_or(1.0, |s| opacity(&s.paint)),
                        },
                        backdrop,
                        dash: shape.stroke.as_ref().and_then(|s| {
                            let d = s.dash.as_ref()?;
                            Some(d.array.iter().map(|l| l.to_pt()).collect())
                        }),
                        sides,
                        edge: false,
                        gradient,
                    }));
                }
                FrameItem::Image(image, size, _) => {
                    if self.top().is_none() || self.hidden() {
                        continue;
                    }
                    if self.in_raster > 0 {
                        continue;
                    }
                    let format = match image.kind() {
                        ImageKind::Raster(raster) => match raster.format() {
                            RasterFormat::Exchange(ExchangeFormat::Png) => {
                                Some((ImageFormat::Png, raster))
                            }
                            RasterFormat::Exchange(ExchangeFormat::Jpg) => {
                                Some((ImageFormat::Jpeg, raster))
                            }
                            RasterFormat::Exchange(ExchangeFormat::Gif) => {
                                Some((ImageFormat::Gif, raster))
                            }
                            _ => None,
                        },
                        _ => None,
                    };
                    let Some((format, raster)) = format else {
                        self.raster(item, *pos, ts);
                        continue;
                    };
                    let id = self.image(format, raster.data(), None);
                    let rect = transformed(*pos, Point::zero(), size.to_point(), ts);
                    let flow = self.flow_box(rect, ts);
                    self.ink(ItemKind::Image {
                        image: id,
                        rect,
                        alt: image.alt().map(str::to_string),
                        flow,
                    });
                }
                _ => {}
            }
        }
        self.depth -= 1;
    }

    /// Records the box the flow gives the content of the innermost scale or
    /// rotation that does not reflow, when `group` at `pos` is the first
    /// group in it that draws more than a shift: its frame laid out unmoved,
    /// where the group draws it in another box. A mirror draws it in place.
    fn meet_transform(&mut self, group: &GroupItem, pos: Point, ts: Transform) {
        let Some(t) = self.transforms.last_mut() else {
            return;
        };
        let g = group.transform;
        let shifts =
            g.sx.get() == 1.0 && g.sy.get() == 1.0 && g.kx.get() == 0.0 && g.ky.get() == 0.0;
        if t.reflow || t.shift.is_some() || t.met || shifts {
            return;
        }
        t.met = true;
        let size = group.frame.size().to_point();
        let laid = transformed(pos, Point::zero(), size, ts);
        let drawn = transformed(
            Point::zero(),
            Point::zero(),
            size,
            ts.pre_concat(Transform::translate(pos.x, pos.y))
                .pre_concat(g),
        );
        t.flow = apart(laid, drawn).then_some(laid);
    }

    /// The box the flow gives a picture Typst draws in `rect` under `ts`,
    /// where that is not `rect`: a move's draws it shifted, and a scale's or
    /// rotation's that does not reflow in the box its group was laid out in.
    fn flow_box(&self, rect: Rect, ts: Transform) -> Option<Rect> {
        let t = self.transforms.last()?;
        let flow = match t.shift {
            Some((dx, dy)) => {
                let (dx, dy) = (dx * ts.sx.get(), dy * ts.sy.get());
                Rect {
                    x0: rect.x0 - dx,
                    y0: rect.y0 - dy,
                    x1: rect.x1 - dx,
                    y1: rect.y1 - dy,
                }
            }
            None => t.flow?,
        };
        apart(flow, rect).then_some(flow)
    }

    /// Walks a fragment of the element at `loc` that Typst laid out apart
    /// from its tags, as it does a table cell broken across pages: under
    /// that element's node, with what the previous fragment left open
    /// reopened, and what this one leaves open kept for the next.
    pub(super) fn logical_child(&mut self, loc: Location, frame: &Frame, ts: Transform) {
        let repeated = self
            .flow
            .elements()
            .get_by_loc(&loc)
            .and_then(|e| {
                e.to_packed::<TableCell>()
                    .map(|c| c.is_repeated.get(StyleChain::default()))
            })
            .unwrap_or(false);
        let node = match self.by_loc.get(&loc) {
            _ if repeated => None,
            Some(&n) => Some(n),
            None => return self.walk(frame, ts),
        };
        let at = self.stack.len();
        self.push(Key::Elem(loc), node, false);
        if let Some(rest) = self.unfinished.remove(&loc) {
            self.stack.extend(rest);
        }
        self.walk(frame, ts);
        if self.stack.get(at).is_some_and(|o| o.key == Key::Elem(loc)) {
            let rest = self.stack.split_off(at + 1);
            if !rest.is_empty() {
                self.unfinished.insert(loc, rest);
            }
            self.stack.truncate(at);
        }
    }

    /// Adds the node of a float at `loc` whose frame the walk reaches before
    /// its tags, as Typst lays a top float out ahead of the column or page
    /// that holds them.
    fn float_ahead(&mut self, loc: Location) {
        let Some(elem) = self.flow.elements().get_by_loc(&loc) else {
            return;
        };
        if !elem
            .to_packed::<PlaceElem>()
            .is_some_and(|p| p.float.get(StyleChain::default()))
        {
            return;
        }
        let Some(kind) = node_kind(&elem) else { return };
        let node = self.add_node_under(0, kind);
        self.by_loc.insert(loc, node);
    }

    /// The element a link whose start tag is `elem` leads to, which the
    /// first link item before its end tag in `rest` names, unless it is a
    /// footnote, which Word links itself. A link to a bare position is
    /// counted under `docx::link_internal`.
    fn internal_link(&mut self, elem: &Content, rest: &[(Point, FrameItem)]) -> Option<Location> {
        if self.top().is_none() || self.in_raster > 0 || self.hidden() {
            return None;
        }
        match elem.location().and_then(|loc| first_link(rest, loc)) {
            Some(Destination::Location(target)) => (!self
                .flow
                .elements()
                .get_by_loc(&target)
                .is_some_and(|e| e.is::<FootnoteElem>() || e.is::<FootnoteEntry>()))
            .then_some(target),
            Some(Destination::Position(_)) => {
                self.tally.count(Code::LinkInternal, "", 1);
                None
            }
            Some(Destination::Url(_)) | None => None,
        }
    }

    /// Opens the reference whose link marker is at `loc`, leading to the
    /// element at `target`.
    fn reference(&mut self, target: Location, loc: Location) {
        let next = self.refs.len() + 1;
        let (place, uses) = self.refs.entry(target).or_insert((next, 0));
        *uses += 1;
        let bookmark = super::bookmark_name(*place);
        let node = self.add_node(NodeKind::Ref { bookmark });
        self.push(Key::Elem(loc), Some(node), false);
    }

    /// The footnote a `footnote(<label>)` repeats, through any chain of
    /// repeats.
    pub(super) fn declaration(&self, f: &Packed<FootnoteElem>) -> Option<Location> {
        let mut f = f.clone();
        for _ in 0..64 {
            let FootnoteBody::Reference(label) = f.body else {
                return f.location();
            };
            f = self
                .flow
                .query_label(label)
                .ok()?
                .to_packed::<FootnoteElem>()?
                .clone();
        }
        None
    }

    pub(super) fn add_cell(
        &mut self,
        kind: NodeKind,
        shared: Option<HAlign>,
        loc: Location,
        at: Point,
    ) {
        let node = self.add_node(kind);
        if let Some(a) = shared {
            self.shared_aligns.insert(node, a);
        }
        self.origins.insert(node, (self.page, at));
        self.by_loc.insert(loc, node);
        self.push(Key::Elem(loc), Some(node), false);
    }

    pub(super) fn start(&mut self, elem: &Content, at: Point) {
        if let Some(d) = marker(elem, HINT) {
            if !self.hidden() {
                self.hint(&d, at);
            }
            return;
        }
        if elem.is::<ParLineMarker>() {
            if let Some(n) = self.top().filter(|_| !self.hidden()) {
                self.out.nodes[n].numbered = true;
            }
            return;
        }
        let Some(loc) = elem.location() else { return };
        self.flush_cut();
        if elem.is::<PlaceElem>() {
            if let Some(&node) = self.by_loc.get(&loc) {
                if let Some(around) = self.top().filter(|&t| t != 0) {
                    self.ahead.insert(around, node);
                }
                self.push(Key::Elem(loc), Some(node), false);
                return;
            }
        }
        if let Some(artifact) = elem
            .to_packed::<ArtifactElem>()
            .filter(|_| crate::from_typst::tags::barrier_artifact(elem))
        {
            let kind = match artifact.kind.get(StyleChain::default()) {
                typst::pdf::ArtifactKind::Header => ArtifactKind::Header,
                typst::pdf::ArtifactKind::Footer => ArtifactKind::Footer,
                typst::pdf::ArtifactKind::Watermark | typst::pdf::ArtifactKind::Background => {
                    ArtifactKind::Background
                }
                typst::pdf::ArtifactKind::PageNumber => ArtifactKind::PageNumber,
                typst::pdf::ArtifactKind::LineNumber => ArtifactKind::LineNumber,
                _ if self.before_notes => ArtifactKind::FootnoteSeparator,
                _ => ArtifactKind::Other,
            };
            if kind == ArtifactKind::PageNumber && self.top().is_some() {
                let node = self.add_node(NodeKind::PageNumber);
                self.push(Key::Elem(loc), Some(node), false);
                return;
            }
            let node = self.add_node_under(0, NodeKind::Artifact { kind });
            let outer = std::mem::take(&mut self.stack);
            let aside = self.set_aside();
            self.saved.push((loc, outer, aside));
            self.push(Key::Elem(loc), Some(node), false);
            return;
        }
        if elem.is::<HideElem>() {
            let node = self.top();
            self.push(Key::Elem(loc), node, true);
            return;
        }
        if let Some(f) = elem.to_packed::<FootnoteElem>() {
            let declared = self.declaration(f).unwrap_or(loc);
            let note = match self.by_loc.get(&declared) {
                Some(&n) => n,
                None => {
                    let n = self.add_node_under(0, NodeKind::Footnote);
                    self.by_loc.insert(declared, n);
                    n
                }
            };
            if !self.hidden() {
                let before = self.out.pages[self.page as usize].items.len();
                self.ink(ItemKind::Mark(PointHint::FootnoteRef {
                    note,
                    origin: [at.x.to_pt(), at.y.to_pt()],
                }));
                let items = self.out.pages[self.page as usize].items.len();
                self.note_ink = (items > before).then(|| {
                    let r = ItemRef {
                        page: self.page,
                        index: before as u32,
                    };
                    (loc, r)
                });
            }
            self.push(Key::Elem(loc), None, false);
            return;
        }
        if let Some(cell) = elem.to_packed::<TableCell>() {
            if cell.is_repeated.get(StyleChain::default()) {
                self.push(Key::Elem(loc), None, false);
                return;
            }
            let header = matches!(
                cell.kind.get(StyleChain::default()),
                typst::foundations::Smart::Custom(TableCellKind::Header(..))
            );
            let (kind, shared) = cell_kind!(cell, header, self.text_size(), self.text_rtl());
            self.add_cell(kind, shared, loc, at);
            return;
        }
        if let Some(cell) = elem.to_packed::<GridCell>() {
            if self.in_list() {
                return;
            }
            let (kind, shared) = cell_kind!(cell, false, self.text_size(), self.text_rtl());
            self.add_cell(kind, shared, loc, at);
            return;
        }
        if let Some(m) = elem.to_packed::<PdfMarkerTag>() {
            if matches!(m.kind, PdfMarkerTagKind::Label)
                && self.top().is_some_and(|n| {
                    self.out
                        .ancestor(n, |k| matches!(k, NodeKind::Footnote))
                        .is_some()
                })
            {
                let node = self.add_node(NodeKind::ListLabel);
                self.push(Key::Elem(loc), Some(node), false);
                return;
            }
        }
        if elem.is::<RawLine>() {
            let in_raw = self
                .stack
                .iter()
                .filter_map(|o| o.node)
                .any(|n| matches!(self.out.nodes[n].kind, NodeKind::Raw { .. }));
            if in_raw && self.top().is_some() {
                let node = self.add_node(NodeKind::RawLine);
                self.push(Key::Elem(loc), Some(node), false);
            }
            return;
        }
        if elem.to_packed::<PdfMarkerTag>().is_some_and(|m| {
            matches!(
                m.kind,
                PdfMarkerTagKind::ListItemLabel | PdfMarkerTagKind::BibEntry
            )
        }) && !self.in_list()
        {
            return;
        }
        let list = self.list_kind(elem);
        let Some(kind) = list.or_else(|| node_kind(elem)) else {
            return;
        };
        if kind.forms_paragraph() && self.in_box() {
            return;
        }
        if self.top().is_none() {
            self.push(Key::Elem(loc), None, false);
            return;
        }
        let node = self.add_node(kind);
        let s = StyleChain::default();
        if let Some(place) = elem.to_packed::<PlaceElem>() {
            let dx = Value::Relative(place.dx.get(s));
            let dx = rel(&dx, self.text_size()).unwrap_or_default();
            self.extents.insert(node, Extent::Place { dx });
        }
        let tracks = elem
            .to_packed::<TableElem>()
            .map(|t| {
                (
                    t.columns.get_ref(s).0.to_vec(),
                    t.column_gutter.get_ref(s).0.to_vec(),
                    t.rows.get_ref(s).0.to_vec(),
                )
            })
            .or_else(|| {
                elem.to_packed::<GridElem>().map(|g| {
                    (
                        g.columns.get_ref(s).0.to_vec(),
                        g.column_gutter.get_ref(s).0.to_vec(),
                        g.rows.get_ref(s).0.to_vec(),
                    )
                })
            });
        if let Some((columns, gutters, rows)) = tracks {
            let size = self.text_size();
            let (hlines, vlines, overridden) =
                rules(elem, self.world, self.flow).unwrap_or_default();
            self.sizings.insert(
                node,
                Tracks {
                    columns,
                    gutters,
                    rows,
                    size,
                    hlines,
                    vlines,
                    overridden,
                },
            );
        }
        self.by_loc.insert(loc, node);
        self.push(Key::Elem(loc), Some(node), false);
    }

    /// Whether the walk is in a box and inside the frame it lays its
    /// content out in, where a paragraph is lines of the paragraph around
    /// the box. An alignment between them is part of that paragraph's
    /// layout when inline content precedes the box; a box that follows a
    /// block keeps its paragraph and the alignment with it. A paragraph the
    /// box leads starts at the box's own depth.
    fn in_box(&self) -> bool {
        let mut at = self.top();
        while let Some(n) = at {
            if let Some(&d) = self.boxes.get(&n) {
                return self.depth > d && (at == self.top() || self.follows_inline(n));
            }
            if !matches!(self.out.nodes[n].kind, NodeKind::Align { .. }) {
                return false;
            }
            at = self.out.nodes[n].parent;
        }
        false
    }

    /// Whether inline content other than spaces comes right before `n`
    /// among its siblings.
    fn follows_inline(&self, n: NodeId) -> bool {
        let Some(p) = self.out.nodes[n].parent else {
            return false;
        };
        let siblings = &self.out.nodes[p].children;
        let at = siblings
            .iter()
            .position(|c| *c == Child::Node(n))
            .unwrap_or_default();
        siblings[..at]
            .iter()
            .rev()
            .find(|c| {
                !matches!(c, Child::Item(r)
                    if matches!(&self.out.item(*r).kind, ItemKind::Text(t) if t.text.trim().is_empty()))
            })
            .is_some_and(|c| match *c {
                Child::Item(_) => true,
                Child::Node(m) => self.out.nodes[m].kind.is_inline(),
            })
    }

    /// Gives the sides of the backdrop the walk has just read that `stroke`,
    /// one of its segments, draws that segment's width and colour, since a
    /// set rule the probe cannot see may have folded into them: the sides
    /// the probe gives its colour, else every side when the probe gives
    /// them all one stroke.
    fn true_sides(&mut self, stroke: (f64, Rgb)) {
        let page = self.page as usize;
        let Some(sides) =
            self.out.pages[page]
                .items
                .iter_mut()
                .rev()
                .find_map(|i| match &mut i.kind {
                    ItemKind::Shape(s) if s.backdrop.is_some() => s.sides.as_mut(),
                    _ => None,
                })
        else {
            return;
        };
        let matched = sides.iter().flatten().any(|(_, c, _)| *c == stroke.1);
        let first = sides.iter().flatten().next().copied();
        let uniform = sides.iter().flatten().all(|s| Some(*s) == first);
        for side in sides.iter_mut().flatten() {
            if side.1 == stroke.1 || (!matched && uniform) {
                *side = (stroke.0, stroke.1, side.2);
            }
        }
    }

    /// Whether `stroke` outlines the rounded backdrop drawn last, the same on
    /// every side, which then carries it as its own stroke.
    fn round_outline(&mut self, stroke: (f64, Rgb)) -> bool {
        let page = self.page as usize;
        let Some(shape) =
            self.out.pages[page]
                .items
                .iter_mut()
                .rev()
                .find_map(|i| match &mut i.kind {
                    ItemKind::Shape(s) if s.backdrop.is_some() => Some(s),
                    _ => None,
                })
        else {
            return false;
        };
        let all = shape.sides.is_none_or(|sides| {
            sides
                .iter()
                .all(|s| *s == Some((stroke.0, stroke.1, LineStyle::Single)))
        });
        if !matches!(shape.geometry, Geometry::RoundRect(_)) || !all {
            return false;
        }
        shape.stroke = Some(stroke);
        true
    }

    /// Whether the walk is inside a box, whose picture Word sets in its
    /// line.
    fn in_running_box(&self) -> bool {
        self.stack
            .iter()
            .filter_map(|o| o.node)
            .any(|n| self.out.nodes[n].kind == NodeKind::NoBreak)
    }

    /// Whether the walk is directly in a list, through any blocks, as a
    /// numbered bibliography's untagged grid leaves its cells.
    fn in_list(&self) -> bool {
        self.stack
            .iter()
            .rev()
            .filter_map(|o| o.node)
            .map(|n| &self.out.nodes[n].kind)
            .find(|k| !matches!(k, NodeKind::Block { .. } | NodeKind::Align { .. }))
            .is_some_and(|k| matches!(k, NodeKind::List { .. }))
    }

    /// The painted block or box the walk is directly in, for the first
    /// shape of each page it reaches: its inset, whether its probe records a
    /// fill, and the stroke the probe records on each side.
    fn backdrop(&mut self) -> Option<(Sides, bool, Option<SideStrokes>)> {
        let page = self.page;
        let b = self.backdrops.get_mut(&self.top()?)?;
        (b.seen.replace(page) != Some(page)).then_some((b.inset, b.filled, b.sides))
    }

    /// The text size the innermost block or paragraph probe recorded, else
    /// the page's.
    pub(super) fn text_size(&self) -> f64 {
        self.stack
            .iter()
            .rev()
            .filter_map(|o| o.node)
            .find_map(|n| match &self.out.nodes[n].kind {
                NodeKind::Block { style, .. } => Some(style.size),
                NodeKind::Par { style: Some(s), .. } => Some(s.size),
                _ => None,
            })
            .unwrap_or(self.page_text)
    }

    /// Whether the text around runs right to left, by the innermost open
    /// par or block.
    pub(super) fn text_rtl(&self) -> bool {
        self.stack
            .iter()
            .rev()
            .filter_map(|o| o.node)
            .find_map(|n| match &self.out.nodes[n].kind {
                NodeKind::Block { style, .. } => Some(style.rtl),
                NodeKind::Par { style: Some(s), .. } => Some(s.rtl),
                _ => None,
            })
            .unwrap_or(false)
    }

    /// The text edges of the open par and block nodes still waiting for a
    /// face, from `text`'s.
    pub(super) fn resolve_edges(&mut self, text: &typst::text::TextItem) {
        let open: Vec<NodeId> = self.stack.iter().filter_map(|o| o.node).collect();
        for n in open {
            let Some((top, bottom)) = self.edges.remove(&n) else {
                continue;
            };
            let m = text.font.metrics();
            let size = text.size.to_pt();
            let edge = |v: &Value, above: bool| -> f64 {
                let em = |e: typst::layout::Em| e.get() * size;
                match v {
                    Value::Str(s) => match s.as_str() {
                        "ascender" | "bounds" if above => em(m.ascender),
                        "cap-height" => em(m.cap_height),
                        "x-height" => em(m.x_height),
                        "descender" | "bounds" => -em(m.descender),
                        _ => 0.0,
                    },
                    v => length(v, size).unwrap_or(0.0),
                }
            };
            let (t, b) = (edge(&top, true), edge(&bottom, false));
            let metric = [&top, &bottom].iter().all(|v| matches!(v, Value::Str(_)));
            match &mut self.out.nodes[n].kind {
                NodeKind::Par { style: Some(s), .. } | NodeKind::Block { style: s, .. } => {
                    s.top_edge = t;
                    s.bottom_edge = b;
                    s.edge_size = if metric { size } else { 0.0 };
                }
                _ => {}
            }
        }
    }
}

/// The destination of the first link item in `items`, groups included,
/// before the end tag of `loc`.
fn first_link(items: &[(Point, FrameItem)], loc: Location) -> Option<Destination> {
    fn scan(
        items: &[(Point, FrameItem)],
        loc: Location,
    ) -> std::ops::ControlFlow<Option<Destination>> {
        use std::ops::ControlFlow::{Break, Continue};
        for (_, item) in items {
            match item {
                FrameItem::Link(dest, _) => return Break(Some(dest.clone())),
                FrameItem::Tag(Tag::End(l, ..)) if *l == loc => return Break(None),
                FrameItem::Group(g) => scan(g.frame.items().as_slice(), loc)?,
                _ => {}
            }
        }
        Continue(())
    }
    match scan(items, loc) {
        std::ops::ControlFlow::Break(d) => d,
        std::ops::ControlFlow::Continue(()) => None,
    }
}

/// `curve`'s path in points from `rect`'s top-left corner, where Word can
/// draw it as Typst does: no rotation or skew, a fill by the non-zero rule,
/// and a solid stroke.
fn path_of(
    curve: &typst::visualize::Curve,
    shape: &typst::visualize::Shape,
    pos: Point,
    ts: Transform,
    rect: Rect,
) -> Option<Vec<PathOp>> {
    use typst::visualize::{CurveItem, FillRule};
    if ts.kx.get() != 0.0
        || ts.ky.get() != 0.0
        || (shape.fill.is_some() && shape.fill_rule != FillRule::NonZero)
        || shape.stroke.as_ref().is_some_and(|s| s.dash.is_some())
    {
        return None;
    }
    let at = |p: Point| {
        let q = (pos + p).transform(ts);
        [q.x.to_pt() - rect.x0, q.y.to_pt() - rect.y0]
    };
    let ops: Vec<PathOp> = curve
        .0
        .iter()
        .map(|item| match *item {
            CurveItem::Move(p) => PathOp::Move(at(p)),
            CurveItem::Line(p) => PathOp::Line(at(p)),
            CurveItem::Cubic(a, b, c) => PathOp::Cubic(at(a), at(b), at(c)),
            CurveItem::Close => PathOp::Close,
        })
        .collect();
    (!ops.is_empty()).then_some(ops)
}

/// `pieces` as one group, each where its frame sets it on the page.
fn placed(pieces: &[Piece]) -> FrameItem {
    let mut frame = Frame::soft(Size::zero());
    for p in pieces {
        let mut inner = Frame::soft(Size::zero());
        inner.push(p.pos, p.item.clone());
        let mut group = GroupItem::new(inner);
        group.transform = p.ts;
        frame.push(Point::zero(), FrameItem::Group(group));
    }
    FrameItem::Group(GroupItem::new(frame))
}

/// Whether two boxes differ by more than half a point on a side.
fn apart(a: Rect, b: Rect) -> bool {
    (a.x0 - b.x0).abs() > 0.5
        || (a.y0 - b.y0).abs() > 0.5
        || (a.x1 - b.x1).abs() > 0.5
        || (a.y1 - b.y1).abs() > 0.5
}

/// The equations `items` start, as a show rule that sets an equation's
/// lines as equations of their own does. Where each has an Office Math
/// form, those carry an equation that has none of its own.
fn shown_equations(items: &[(Point, FrameItem)], out: &mut Vec<Packed<EquationElem>>) {
    for (_, item) in items {
        match item {
            FrameItem::Tag(Tag::Start(elem, _)) => {
                if let Some(eq) = elem.to_packed::<EquationElem>() {
                    out.push(eq.clone());
                }
            }
            FrameItem::Group(g) => shown_equations(g.frame.items().as_slice(), out),
            _ => {}
        }
    }
}
