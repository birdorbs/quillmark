/// Per-page fingerprints of the ink alone: each item drawn, under the
/// transform and clips it is drawn with, in paint order. A group that draws
/// nothing adds nothing, so two compiles that differ only in inkless
/// structure, as the Word export's probes do, hash alike. Transforms are
/// composed down the group tree, and a deeper tree sums the same offsets in
/// another order, so each is compared at 1/10000 pt. A link into the
/// document counts by the page and point it lands on: a show rule that
/// creates its target gives the target another location in each compile.
pub fn ink_hashes(document: &typst_layout::PagedDocument) -> Vec<u128> {
    use std::hash::{Hash, Hasher};
    use typst::layout::{FrameItem, Transform};
    use typst::model::Destination;

    fn quantized(ts: Transform) -> [i64; 6] {
        let q = |v: f64| (v * 10_000.0).round() as i64;
        [
            q(ts.sx.get()),
            q(ts.ky.get()),
            q(ts.kx.get()),
            q(ts.sy.get()),
            q(ts.tx.to_pt()),
            q(ts.ty.to_pt()),
        ]
    }

    fn walk<H: Hasher>(
        frame: &typst::layout::Frame,
        ts: Transform,
        clips: &mut Vec<(Transform, typst::visualize::Curve)>,
        state: &mut H,
        flow: &typst_layout::PagedIntrospector,
    ) {
        for (pos, item) in frame.items() {
            let at = ts.pre_concat(Transform::translate(pos.x, pos.y));
            let ink = |state: &mut H, clips: &[(Transform, typst::visualize::Curve)]| {
                quantized(at).hash(state);
                for (ts, clip) in clips {
                    quantized(*ts).hash(state);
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
                    walk(&g.frame, inner, clips, state, flow);
                    if clipped {
                        clips.pop();
                    }
                }
                FrameItem::Text(text) => {
                    ink(state, clips);
                    hash_text_ink(text, state);
                }
                FrameItem::Shape(shape, _span) => {
                    ink(state, clips);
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
                                flow,
                            );
                        }
                        _ => shape.hash(state),
                    }
                }
                FrameItem::Image(image, size, _span) => {
                    ink(state, clips);
                    image.hash(state);
                    size.hash(state);
                }
                FrameItem::Link(dest, size) => {
                    ink(state, clips);
                    match dest {
                        Destination::Location(loc) => flow
                            .position(*loc)
                            .map(|p| {
                                (
                                    p.page,
                                    quantized(Transform::translate(p.point.x, p.point.y)),
                                )
                            })
                            .hash(state),
                        dest => dest.hash(state),
                    }
                    size.hash(state);
                }
            }
        }
    }

    struct Ink<'a>(&'a typst_layout::Page, &'a typst_layout::PagedIntrospector);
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
                self.1,
            );
        }
    }

    document
        .pages()
        .iter()
        .map(|page| typst::utils::hash128(&Ink(page, document.introspector())))
        .collect()
}

/// A text item's pixels: its glyphs without their spans, which are source
/// locations.
pub fn hash_text_ink<H: std::hash::Hasher>(text: &typst::text::TextItem, state: &mut H) {
    use std::hash::Hash;
    text.font.hash(state);
    text.size.hash(state);
    text.fill.hash(state);
    text.stroke.hash(state);
    text.lang.hash(state);
    text.region.hash(state);
    text.text.hash(state);
    for g in &text.glyphs {
        g.id.hash(state);
        g.x_advance.hash(state);
        g.x_offset.hash(state);
        g.y_advance.hash(state);
        g.y_offset.hash(state);
        g.range.hash(state);
        // g.span deliberately omitted: source location, not pixels.
    }
}
