/// How far apart, in points, two compiles may set one piece of ink across the
/// page and still draw it alike. Typst spaces the last letter before a forced
/// break of letter-spaced text only where text follows the break with nothing
/// between, so the probe there takes one letter's spacing off the line.
const ACROSS: f64 = 2.0;

/// How far apart, in points, two compiles' sums of the same heights may come:
/// a deeper group tree adds them in another order.
const DOWN: f64 = 0.001;

/// A page's ink: a hash of what is drawn, and each distance across and down
/// the page in the order drawn.
pub(super) struct PageInk {
    drawn: u128,
    at: Offsets,
}

#[derive(Default)]
struct Offsets {
    across: Vec<f64>,
    down: Vec<f64>,
}

impl PageInk {
    /// Whether `other` draws the same ink on the same lines, each piece within
    /// [`ACROSS`] of its place here.
    pub(super) fn matches(&self, other: &PageInk) -> bool {
        let near = |a: &[f64], b: &[f64], by: f64| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by)
        };
        self.drawn == other.drawn
            && near(&self.at.across, &other.at.across, ACROSS)
            && near(&self.at.down, &other.at.down, DOWN)
    }
}

/// Per-page fingerprints of the ink alone, equal where two compiles set each
/// piece within 1/10000 pt.
pub fn ink_hashes(document: &typst_layout::PagedDocument) -> Vec<u128> {
    page_inks(document)
        .iter()
        .map(|p| {
            let at = p.at.across.iter().chain(&p.at.down);
            let at: Vec<i64> = at.map(|&v| quantized(v)).collect();
            typst::utils::hash128(&(p.drawn, at))
        })
        .collect()
}

fn quantized(v: f64) -> i64 {
    (v * 10_000.0).round() as i64
}

/// Per-page ink: each item drawn, under the transform and clips it is drawn
/// with, in paint order. A group that draws nothing adds nothing, so two
/// compiles that differ only in inkless structure match. A link into the
/// document counts by the page and point it lands on: a show rule that
/// creates its target gives the target another location in each compile.
pub(super) fn page_inks(document: &typst_layout::PagedDocument) -> Vec<PageInk> {
    use std::hash::{Hash, Hasher};
    use typst::layout::{FrameItem, Transform};
    use typst::model::Destination;
    use typst::visualize::Geometry;

    fn placed<H: Hasher>(ts: Transform, state: &mut H, offsets: &mut Offsets) {
        let rest = [ts.sx.get(), ts.ky.get(), ts.kx.get(), ts.sy.get()];
        rest.map(quantized).hash(state);
        offsets.across.push(ts.tx.to_pt());
        offsets.down.push(ts.ty.to_pt());
    }

    fn walk<H: Hasher>(
        frame: &typst::layout::Frame,
        ts: Transform,
        clips: &mut Vec<(Transform, typst::visualize::Curve)>,
        state: &mut H,
        offsets: &mut Offsets,
        flow: &typst_layout::PagedIntrospector,
    ) {
        for (pos, item) in frame.items() {
            let at = ts.pre_concat(Transform::translate(pos.x, pos.y));
            let ink = |state: &mut H,
                       offsets: &mut Offsets,
                       clips: &[(Transform, typst::visualize::Curve)]| {
                placed(at, state, offsets);
                for (ts, clip) in clips {
                    placed(*ts, state, offsets);
                    clip.hash(state);
                }
            };
            match item {
                FrameItem::Tag(_) => {}
                FrameItem::Group(g) => {
                    let inner = at.pre_concat(g.transform);
                    let clipped = g
                        .clip
                        .as_ref()
                        .map(|c| clips.push((inner, c.clone())))
                        .is_some();
                    walk(&g.frame, inner, clips, state, offsets, flow);
                    if clipped {
                        clips.pop();
                    }
                }
                FrameItem::Text(text) => {
                    ink(state, offsets, clips);
                    offsets.across.extend(hash_text_but_its_end(text, state));
                }
                FrameItem::Shape(shape, _span) => {
                    ink(state, offsets, clips);
                    match &shape.fill {
                        Some(typst::visualize::Paint::Tiling(tiling)) => {
                            shape.geometry.hash(state);
                            shape.fill_rule.hash(state);
                            shape.stroke.hash(state);
                            tiling.size().hash(state);
                            tiling.spacing().hash(state);
                            tiling.relative().hash(state);
                            walk(
                                tiling.frame(),
                                Transform::identity(),
                                &mut Vec::new(),
                                state,
                                offsets,
                                flow,
                            );
                        }
                        _ => {
                            match &shape.geometry {
                                Geometry::Line(to) => {
                                    offsets.across.push(to.x.to_pt());
                                    offsets.down.push(to.y.to_pt());
                                }
                                Geometry::Rect(size) => {
                                    offsets.across.push(size.x.to_pt());
                                    offsets.down.push(size.y.to_pt());
                                }
                                curve => curve.hash(state),
                            }
                            shape.fill.hash(state);
                            shape.fill_rule.hash(state);
                            shape.stroke.hash(state);
                        }
                    }
                }
                FrameItem::Image(image, size, _span) => {
                    ink(state, offsets, clips);
                    image.hash(state);
                    size.hash(state);
                }
                FrameItem::Link(dest, size) => {
                    ink(state, offsets, clips);
                    match dest {
                        Destination::Location(loc) => {
                            let to = flow.position(*loc);
                            offsets
                                .across
                                .extend(to.as_ref().map(|p| p.point.x.to_pt()));
                            offsets.down.extend(to.as_ref().map(|p| p.point.y.to_pt()));
                            to.map(|p| p.page).hash(state);
                        }
                        dest => dest.hash(state),
                    }
                    offsets.across.push(size.x.to_pt());
                    offsets.down.push(size.y.to_pt());
                }
            }
        }
    }

    struct Ink<'a>(
        &'a typst_layout::Page,
        &'a typst_layout::PagedIntrospector,
        std::cell::RefCell<Offsets>,
    );
    impl Hash for Ink<'_> {
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.0.fill.hash(state);
            self.0.numbering.hash(state);
            self.0.number.hash(state);
            self.0.frame.size().hash(state);
            walk(
                &self.0.frame,
                Transform::identity(),
                &mut Vec::new(),
                state,
                &mut self.2.borrow_mut(),
                self.1,
            );
        }
    }

    document
        .pages()
        .iter()
        .map(|page| {
            let ink = Ink(page, document.introspector(), Default::default());
            PageInk {
                drawn: typst::utils::hash128(&ink),
                at: ink.2.into_inner(),
            }
        })
        .collect()
}

/// A text item's pixels: its glyphs without their spans, which are source
/// locations.
pub fn hash_text_ink<H: std::hash::Hasher>(text: &typst::text::TextItem, state: &mut H) {
    use std::hash::Hash;
    let end = hash_text_but_its_end(text, state);
    end.map(f64::to_bits).hash(state);
}

/// Hashes `text` as [`hash_text_ink`] does but for its last glyph's advance,
/// which it returns in points: nothing in the text stands past it.
fn hash_text_but_its_end<H: std::hash::Hasher>(
    text: &typst::text::TextItem,
    state: &mut H,
) -> Option<f64> {
    use std::hash::Hash;
    text.font.hash(state);
    text.size.hash(state);
    text.fill.hash(state);
    text.stroke.hash(state);
    text.lang.hash(state);
    text.region.hash(state);
    text.text.hash(state);
    for (i, g) in text.glyphs.iter().enumerate() {
        g.id.hash(state);
        if i + 1 < text.glyphs.len() {
            g.x_advance.hash(state);
        }
        g.x_offset.hash(state);
        g.y_advance.hash(state);
        g.y_offset.hash(state);
        g.range.hash(state);
        // g.span deliberately omitted: source location, not pixels.
    }
    text.glyphs
        .last()
        .map(|g| g.x_advance.at(text.size).to_pt())
}
