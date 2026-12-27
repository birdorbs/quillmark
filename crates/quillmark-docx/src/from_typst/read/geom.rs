//! What a frame item measures: its box, its text's direction, spacing and
//! line ends.

use crate::layout::{ItemKind, ItemRef, LayoutDoc, Line, NodeKind, Rect, Rgb};
use std::collections::HashMap;
use typst::layout::{Abs, Dir, Frame, FrameItem, GroupItem, Point, Transform};
use typst::text::Lang;
use typst::visualize::{ImageKind, Paint};

/// A group the IR cannot carry item by item: a rotation, a skew or an
/// unequal scale, or a clip that cuts its ink.
pub(super) fn needs_raster(group: &GroupItem, ts: Transform) -> bool {
    let t = ts.pre_concat(group.transform);
    if t.kx.get().abs() > 1e-6
        || t.ky.get().abs() > 1e-6
        || t.sx.get() < 0.0
        || t.sy.get() < 0.0
        || (t.sx.get().abs() - t.sy.get().abs()).abs() > 1e-6
    {
        return true;
    }
    let Some(clip) = &group.clip else {
        return false;
    };
    let c = clip.bbox(None);
    let d = 0.5_f64.max(0.25 * max_text_size(&group.frame));
    frame_box(&group.frame, Transform::identity()).is_some_and(|r| {
        r.x0 < c.min.x.to_pt() - d
            || r.y0 < c.min.y.to_pt() - d
            || r.x1 > c.max.x.to_pt() + d
            || r.y1 > c.max.y.to_pt() + d
    })
}

/// What `item`, drawn under `ts`, is called where it becomes a picture.
pub(super) fn drawn_kind(item: &FrameItem, ts: Transform) -> &'static str {
    let painted = |paint: &Paint| match paint {
        Paint::Solid(_) => None,
        Paint::Gradient(_) => Some("gradient"),
        Paint::Tiling(_) => Some("pattern"),
    };
    match item {
        FrameItem::Group(group) => {
            let t = ts.pre_concat(group.transform);
            let [sx, sy, kx, ky] = [t.sx, t.sy, t.kx, t.ky].map(|v| v.get());
            let same = |a: f64, b: f64| (a - b).abs() <= 1e-6;
            if sx * sy - kx * ky < 0.0 {
                "mirrored group"
            } else if !same(sx, sy) || !same(kx, -ky) {
                "skewed group"
            } else if !same(kx, 0.0) || sx < 0.0 {
                "rotated group"
            } else {
                "clipped group"
            }
        }
        FrameItem::Shape(shape, _) => shape
            .fill
            .as_ref()
            .and_then(painted)
            .or_else(|| shape.stroke.as_ref().and_then(|s| painted(&s.paint)))
            .unwrap_or("curve"),
        FrameItem::Image(image, ..) => match image.kind() {
            ImageKind::Raster(_) => "image",
            _ => "vector image",
        },
        _ => "group",
    }
}

/// The extra advance `text` sets after each glyph, in points, where it is
/// unambiguous: more than half of the glyphs before the last, and at least
/// two, carry the same nonzero advance over the face's own. Kerning varies
/// by pair and justification widens only spaces, so neither reads as
/// tracking. The last glyph is left out: Typst sets none after a tracked
/// span ends.
pub(super) fn tracking(text: &typst::text::TextItem) -> Option<f64> {
    let deltas: Vec<i64> = text.glyphs[..text.glyphs.len().saturating_sub(1)]
        .iter()
        .map(|g| {
            let own = text.font.x_advance(g.id).unwrap_or(g.x_advance);
            ((g.x_advance - own).at(text.size).to_pt() * 100.0).round() as i64
        })
        .collect();
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for &d in &deltas {
        *counts.entry(d).or_default() += 1;
    }
    let (&delta, &n) = counts.iter().max_by_key(|&(d, n)| (*n, -d.abs()))?;
    (delta != 0 && n >= 2 && 2 * n > deltas.len()).then(|| delta as f64 / 100.0)
}

/// The largest text size in `frame`, since glyphs rise past a box's text
/// edges and a clip at that edge cuts nothing a reader would miss.
pub(super) fn max_text_size(frame: &Frame) -> f64 {
    frame
        .items()
        .map(|(_, item)| match item {
            FrameItem::Text(t) => t.size.to_pt(),
            FrameItem::Group(g) => max_text_size(&g.frame),
            _ => 0.0,
        })
        .fold(0.0, f64::max)
}

pub(super) fn frame_box(frame: &Frame, ts: Transform) -> Option<Rect> {
    frame
        .items()
        .filter_map(|(pos, item)| ink_box(item, *pos, ts))
        .reduce(|a, b| a.union(&b))
}

/// The box `item` inks at `pos` under `ts`, clipped where a group clips.
pub(super) fn ink_box(item: &FrameItem, pos: Point, ts: Transform) -> Option<Rect> {
    match item {
        FrameItem::Text(text) => {
            let face = text.font.ttf();
            let em = |v: i16| Abs::pt(v as f64 / face.units_per_em() as f64 * text.size.to_pt());
            let mut x = Abs::zero();
            let mut out: Option<Rect> = None;
            for g in &text.glyphs {
                let at = x + g.x_offset.at(text.size);
                if let Some(b) = face.glyph_bounding_box(ttf_parser::GlyphId(g.id)) {
                    let lo = Point::new(at + em(b.x_min), -em(b.y_max) - g.y_offset.at(text.size));
                    let hi = Point::new(at + em(b.x_max), -em(b.y_min) - g.y_offset.at(text.size));
                    let r = transformed(pos, lo, hi, ts);
                    out = Some(out.map_or(r, |o| o.union(&r)));
                }
                x += g.x_advance.at(text.size);
            }
            out
        }
        FrameItem::Shape(shape, _) => {
            let bb = shape.geometry.bbox(shape.stroke.as_ref());
            Some(transformed(pos, bb.min, bb.max, ts))
        }
        FrameItem::Image(_, size, _) => Some(transformed(pos, Point::zero(), size.to_point(), ts)),
        FrameItem::Group(group) => {
            let inner = ts
                .pre_concat(Transform::translate(pos.x, pos.y))
                .pre_concat(group.transform);
            let r = frame_box(&group.frame, inner)?;
            match &group.clip {
                Some(clip) => {
                    let c = clip.bbox(None);
                    let c = transformed(Point::zero(), c.min, c.max, inner);
                    let r = Rect {
                        x0: r.x0.max(c.x0),
                        y0: r.y0.max(c.y0),
                        x1: r.x1.min(c.x1),
                        y1: r.y1.min(c.y1),
                    };
                    (r.x1 > r.x0 && r.y1 > r.y0).then_some(r)
                }
                None => Some(r),
            }
        }
        _ => None,
    }
}

pub(super) fn rgb(paint: &Paint) -> Rgb {
    match paint {
        Paint::Solid(c) => {
            let c = c.to_rgb();
            let [r, g, b] =
                [c.red, c.green, c.blue].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
            Rgb(r, g, b)
        }
        _ => Rgb(0, 0, 0),
    }
}

pub(super) fn opacity(paint: &Paint) -> f64 {
    match paint {
        Paint::Solid(c) => c.alpha().map_or(1.0, f64::from),
        _ => 1.0,
    }
}

/// `paint` composited over `under`, or `under` when the paint is not solid.
pub(super) fn over(paint: &Paint, under: Rgb) -> Rgb {
    let Paint::Solid(_) = paint else {
        return under;
    };
    let a = opacity(paint);
    let c = rgb(paint);
    let ch = |f: u8, u: u8| ((f as f64) * a + (u as f64) * (1.0 - a)).round() as u8;
    Rgb(ch(c.0, under.0), ch(c.1, under.1), ch(c.2, under.2))
}

pub(super) fn transformed(pos: Point, lo: Point, hi: Point, ts: Transform) -> Rect {
    let corners = [
        Point::new(lo.x, lo.y),
        Point::new(hi.x, lo.y),
        Point::new(lo.x, hi.y),
        Point::new(hi.x, hi.y),
    ];
    let mut r = Rect {
        x0: f64::MAX,
        y0: f64::MAX,
        x1: f64::MIN,
        y1: f64::MIN,
    };
    for c in corners {
        let p = (pos + c).transform(ts);
        r.x0 = r.x0.min(p.x.to_pt());
        r.y0 = r.y0.min(p.y.to_pt());
        r.x1 = r.x1.max(p.x.to_pt());
        r.y1 = r.y1.max(p.y.to_pt());
    }
    r
}

/// The embedding marks the engine adds around text set in the other
/// direction. A Word run carries its direction itself.
pub(super) const EMBEDDINGS: [char; 3] = ['\u{202A}', '\u{202B}', '\u{202C}'];

/// Whether the engine shaped `text` right to left: its glyphs run back
/// through the text, or its one glyph is a right-to-left letter.
pub(super) fn shaped_rtl(text: &typst::text::TextItem) -> bool {
    match (text.glyphs.first(), text.glyphs.last()) {
        (Some(a), Some(b)) if text.glyphs.len() > 1 => a.range.start > b.range.start,
        _ => text.text.chars().any(|c| {
            matches!(c as u32,
                0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC | 0x10800..=0x10FFF
                    | 0x1E800..=0x1EFFF)
        }),
    }
}

pub(super) fn lang_rtl(lang: &str) -> bool {
    let tag = lang.split('-').next().unwrap_or(lang);
    tag.parse::<Lang>().is_ok_and(|l| l.dir() == Dir::RTL)
}

/// Whether Typst's line breaker could have ended `line` where `next` starts.
/// A link breaks between any two characters, and an inline object on either
/// side offers a break; otherwise a word joined to the next word, or closing
/// punctuation to a word, is no break opportunity, so the lines were laid out
/// apart, as a stack's children are.
pub(super) fn could_wrap(doc: &LayoutDoc, line: &Line, next: &Line) -> bool {
    let text = |r: Option<&ItemRef>| match r.map(|r| (r, &doc.item(*r).kind)) {
        Some((r, ItemKind::Text(t))) => Some((*r, t.text.as_str())),
        _ => None,
    };
    let inked = |r: &&ItemRef| !matches!(doc.item(**r).kind, ItemKind::Mark(_));
    let (Some((r, end)), Some((_, start))) = (
        text(line.items.iter().rfind(inked)),
        text(next.items.iter().find(inked)),
    ) else {
        return true;
    };
    if doc
        .ancestor(doc.item(r).node, |k| matches!(k, NodeKind::Link { .. }))
        .is_some()
    {
        return true;
    }
    let word = |c: char| {
        c.is_alphanumeric()
            && ((c as u32) < 0x0E00
                || (0x10A0..0x1100).contains(&(c as u32))
                || (0x1E00..0x2000).contains(&(c as u32)))
    };
    let (Some(last), Some(first)) = (end.chars().next_back(), start.chars().next()) else {
        return true;
    };
    let holds_after = word(last) || matches!(last, '.' | ',' | ':' | ';' | ')' | ']');
    !(holds_after && word(first))
}

/// Whether every space of `text`, of three or more, is set wider or
/// narrower than the face's own advance and `tracking`, in points, make it.
/// Justification moves each space of a line, and kerning only the ones in
/// a kerned pair.
pub(super) fn justified(text: &typst::text::TextItem, tracking: f64) -> bool {
    let mut spaces = text
        .glyphs
        .iter()
        .filter(|g| text.text.get(g.range()) == Some(" "))
        .map(|g| {
            text.font.x_advance(g.id).is_some_and(|own| {
                ((g.x_advance - own).at(text.size).to_pt() - tracking).abs() > 0.02
            })
        });
    spaces.clone().count() >= 3 && spaces.all(|moved| moved)
}

/// The advance Word gives the text `glyph` stands for: each character's own
/// glyph, where shaping joined several into a ligature or a font feature, as
/// proportional figures are, put another in its place. Word joins
/// right-to-left letters as Typst does, so each keeps its joined form.
pub(super) fn unshaped_advance(
    text: &typst::text::TextItem,
    glyph: &typst::text::Glyph,
) -> typst::layout::Em {
    let own = text.font.x_advance(glyph.id).unwrap_or(glyph.x_advance);
    let Some(chars) = text.text.get(glyph.range()) else {
        return own;
    };
    if chars.chars().count() < 2 && shaped_rtl(text) {
        return own;
    }
    chars
        .chars()
        .map(|c| {
            text.font
                .ttf()
                .glyph_index(c)
                .and_then(|id| text.font.x_advance(id.0))
        })
        .try_fold(typst::layout::Em::zero(), |sum, advance| {
            Some(sum + advance?)
        })
        .map_or(own, |split| split.max(own))
}
