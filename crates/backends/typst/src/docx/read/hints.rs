//! The probes' and the quill's hint records, read from their metadata.

use super::geom::{lang_rtl, rgb};
use super::tables::Extent;
use super::{Backdrop, Bracket, HINT, Key, Reader, Transformed};
use crate::tags::marker;
use quillmark_docx::layout::{
    BracketHint, HAlign, HintLevel, ItemKind, NodeKind, NumberFormat, PageSetup, ParStyle, Parity,
    PointHint, Rgb, SideStrokes, Sides, VAlign,
};
use quillmark_docx::notice::Code;
use typst::foundations::{
    Content, Dict, SequenceElem, Smart, StyleChain, StyledElem, Styles, Value,
};
use typst::introspection::Tag;
use typst::layout::{AlignElem, Alignment, Dir, Frame, FrameItem, HAlignment, Point, VAlignment};
use typst::model::ParbreakElem;
use typst::text::SpaceElem;
use typst::visualize::Stroke;

impl Reader<'_> {
    /// Reads the probe or hint `d`, whose tag sits at `at`.
    pub(super) fn hint(&mut self, d: &Dict, at: Point) {
        let get = |k: &str| d.get(k).ok().cloned().unwrap_or(Value::None);
        let Value::Str(hint) = get("hint") else {
            return;
        };
        let size = length(&get("size"), 0.0).unwrap_or(11.0);
        let close = matches!(get("edge"), Value::Str(s) if s.as_str() == "close");
        let rtl = match get("dir").cast::<Dir>() {
            Ok(d) => d == Dir::RTL,
            Err(_) => matches!(get("lang"), Value::Str(l) if lang_rtl(l.as_str())),
        };
        let paint = self.paint.take();
        match hint.as_str() {
            "paint" => self.paint = Some(d.clone()),
            "page" => {
                self.probe = Some(d.clone());
                self.number_text = None;
            }
            "pnum" => {
                if let Value::Str(s) = get("s") {
                    self.number_text
                        .get_or_insert_with(String::new)
                        .push_str(s.as_str());
                }
            }
            "br" => self.ink(ItemKind::Mark(PointHint::Br)),
            "keep" => self.ink(ItemKind::Mark(PointHint::Keep)),
            "fr" => {
                if self.top().is_some() && !self.hidden() {
                    self.tally.count_on(Code::SpacingDropped, "", self.page);
                    self.ink(ItemKind::Mark(PointHint::Fill));
                }
            }
            "pull" => {
                if let Some(by) = length(&get("by"), 0.0)
                    && self.top().is_some()
                    && !self.hidden()
                {
                    self.ink(ItemKind::Mark(PointHint::Pull(-by)));
                }
            }
            "font" => {
                if let (Value::Str(family), Value::Str(alt)) = (get("family"), get("alt")) {
                    self.ink(ItemKind::Mark(PointHint::Font {
                        family: family.to_string(),
                        alt: alt.to_string(),
                    }));
                }
            }
            "list" | "label" | "role" | "layout" | "chrome" => {
                let kind = Bracket::named(hint.as_str()).expect("a quill bracket");
                if close {
                    self.close_bracket(kind);
                    return;
                }
                let size = self.text_size();
                let text = |v: Value| match v {
                    Value::Str(s) => Some(s.to_string()),
                    _ => None,
                };
                let bracket = match kind {
                    Bracket::List => BracketHint::List {
                        name: text(get("name")).unwrap_or_else(|| "List".into()),
                        levels: match get("levels") {
                            Value::Array(a) => {
                                a.iter().filter_map(|l| hint_level(l, size)).collect()
                            }
                            _ => Vec::new(),
                        },
                    },
                    Bracket::Label => BracketHint::Label {
                        level: match get("level") {
                            Value::Int(n) => n.clamp(1, 9) as u8,
                            _ => 1,
                        },
                    },
                    Bracket::Role => BracketHint::Role {
                        name: text(get("name")).unwrap_or_default(),
                        next: text(get("next")),
                    },
                    Bracket::Layout => BracketHint::Tabbed,
                    _ => BracketHint::Chrome,
                };
                match self.top() {
                    Some(_) => {
                        let node = self.add_node(NodeKind::Hint(bracket));
                        self.push(Key::Bracket(kind), Some(node), false);
                    }
                    None => self.push(Key::Bracket(kind), None, false),
                }
            }
            "task" => {
                if close {
                    self.close_bracket(Bracket::Task);
                    return;
                }
                self.ink(ItemKind::Mark(PointHint::Task {
                    done: matches!(get("done"), Value::Bool(true)),
                    size: self.text_size(),
                    baseline: at.y.to_pt(),
                }));
                self.push(Key::Bracket(Bracket::Task), None, false);
            }
            "unlinked" => self.tally.count(Code::LinkScript, "", 1),
            "break" => {
                let to = match get("to") {
                    Value::Str(s) if s.as_str() == "odd" => Some(Parity::Odd),
                    Value::Str(s) if s.as_str() == "even" => Some(Parity::Even),
                    _ => None,
                };
                let weak = matches!(get("weak"), Value::Bool(true));
                self.ink(ItemKind::Mark(PointHint::Break { weak, to }));
            }
            "par" => {
                let style = ParStyle {
                    align: halign(&get("a"), rtl),
                    size,
                    leading: length(&get("leading"), size).unwrap_or(0.65 * size),
                    spacing: length(&get("spacing"), size).unwrap_or(1.2 * size),
                    top_edge: 0.0,
                    edge_size: 0.0,
                    bottom_edge: 0.0,
                    rtl,
                };
                let par = self.stack.iter().rev().find_map(|o| {
                    o.node
                        .filter(|&n| matches!(self.out.nodes[n].kind, NodeKind::Par { .. }))
                });
                if let Some(n) = par {
                    if let NodeKind::Par {
                        style: s @ None,
                        left,
                        ..
                    } = &mut self.out.nodes[n].kind
                    {
                        *s = Some(style);
                        *left = Some(at.x.to_pt());
                        self.edges.insert(n, (get("top"), get("bottom")));
                    }
                }
            }
            "transform" => {
                if close {
                    self.transforms.pop();
                    return;
                }
                let shift = match (length(&get("dx"), size), length(&get("dy"), size)) {
                    (Some(dx), Some(dy)) => Some((dx, dy)),
                    _ => None,
                };
                self.transforms.push(Transformed {
                    reflow: matches!(get("reflow"), Value::Bool(true)),
                    shift,
                    met: false,
                    flow: None,
                });
            }
            "repeat" => {
                let entry = self.toc_entry();
                if close {
                    self.close_bracket(Bracket::Repeat);
                    self.toc_led = entry.map(|e| (e, None));
                    return;
                }
                let node = match (entry, self.top()) {
                    (Some(_), Some(_)) => Some(self.add_node(NodeKind::TocFill)),
                    (None, Some(_)) => Some(self.add_node(NodeKind::Leader)),
                    _ => None,
                };
                self.push(Key::Bracket(Bracket::Repeat), node, false);
            }
            "smallcaps" => {
                if close {
                    self.close_bracket(Bracket::SmallCaps);
                    return;
                }
                let node = self.top().map(|_| self.add_node(NodeKind::SmallCaps));
                self.push(Key::Bracket(Bracket::SmallCaps), node, false);
            }
            "pad" => {
                let key = Key::Bracket(Bracket::Pad);
                if close {
                    self.close_bracket(Bracket::Pad);
                    return;
                }
                let Some(top) = self.top() else {
                    return self.push(key, None, false);
                };
                if self.cell_pad(top) || self.in_line(top) {
                    return self.push(key, Some(top), false);
                }
                let node = self.add_node(NodeKind::Pad { edges: None });
                self.extents.insert(
                    node,
                    Extent::Pad {
                        left: rel(&get("left"), size).unwrap_or_default(),
                        right: rel(&get("right"), size).unwrap_or_default(),
                    },
                );
                self.push(key, Some(node), false);
            }
            "block" | "align" | "columns" | "box" => {
                let bracket = Bracket::named(hint.as_str()).expect("a probe bracket");
                let key = Key::Bracket(bracket);
                if close {
                    self.close_bracket(bracket);
                    return;
                }
                let kind = match hint.as_str() {
                    "block" => {
                        let spacing = length(&get("spacing"), size).unwrap_or(1.2 * size);
                        NodeKind::Block {
                            sticky: matches!(get("sticky"), Value::Bool(true)),
                            breakable: !matches!(get("breakable"), Value::Bool(false)),
                            above: length(&get("above"), size).unwrap_or(spacing),
                            below: length(&get("below"), size).unwrap_or(spacing),
                            style: ParStyle {
                                align: get("body")
                                    .cast::<Content>()
                                    .ok()
                                    .and_then(|b| shared_align(&b))
                                    .and_then(|a| h_align(a, rtl))
                                    .or_else(|| {
                                        self.top().and_then(|n| self.shared_aligns.get(&n).copied())
                                    })
                                    .unwrap_or_else(|| halign(&get("a"), rtl)),
                                size,
                                leading: length(&get("leading"), size).unwrap_or(0.65 * size),
                                spacing,
                                top_edge: 0.0,
                                edge_size: 0.0,
                                bottom_edge: 0.0,
                                rtl,
                            },
                            extent: length(&get("height"), size).map(|h| {
                                let top = at.y.to_pt();
                                (self.page, top, top + h)
                            }),
                            edges: None,
                        }
                    }
                    "align" => NodeKind::Align {
                        h: halign(&get("a"), rtl),
                    },
                    "columns" => NodeKind::Columns {
                        count: match get("count") {
                            Value::Int(n) => n.max(1) as u32,
                            _ => 1,
                        },
                        gutter: length(&get("gutter"), size).unwrap_or(0.0),
                    },
                    _ => NodeKind::NoBreak,
                };
                match self.top() {
                    Some(_) => {
                        let block = matches!(kind, NodeKind::Block { .. });
                        let boxed = block || kind == NodeKind::NoBreak;
                        let columns = matches!(kind, NodeKind::Columns { .. });
                        let node = self.add_node(kind);
                        if columns {
                            self.extents.insert(
                                node,
                                Extent::Columns {
                                    gutter: rel(&get("gutter"), size).unwrap_or_default(),
                                },
                            );
                        }
                        let paint = |k: &str| match (&paint, block) {
                            (Some(p), true) => p.get(k).ok().cloned().unwrap_or(Value::None),
                            _ => get(k),
                        };
                        if block {
                            self.edges.insert(node, (get("top"), get("bottom")));
                            let inset = inset(&paint("inset"), size);
                            self.extents.insert(
                                node,
                                Extent::Block {
                                    width: rel(&get("width"), size),
                                    inset: (inset.left, inset.right),
                                    align: halign(&get("a"), rtl),
                                },
                            );
                        } else if boxed {
                            self.boxes.insert(node, self.depth);
                        }
                        let sides = if block {
                            strokes(&paint("stroke"), size)
                        } else {
                            None
                        };
                        let filled = !matches!(paint("fill"), Value::None);
                        let stroked = match sides {
                            Some(s) => s.iter().any(Option::is_some),
                            None => !matches!(paint("stroke"), Value::None | Value::Dict(_)),
                        };
                        if boxed && (filled || stroked) {
                            self.backdrops.insert(
                                node,
                                Backdrop {
                                    inset: beyond(
                                        inset(&paint("inset"), size),
                                        inset(&paint("outset"), size),
                                    ),
                                    filled,
                                    sides,
                                    seen: None,
                                },
                            );
                        }
                        self.push(key, Some(node), false);
                    }
                    None => self.push(key, None, false),
                }
            }
            _ => self.tally.raise(Code::HintUnknown, hint.as_str()),
        }
    }
}

/// The page probe's record in `frame`.
pub(super) fn page_probe(frame: &Frame) -> Option<Dict> {
    frame.items().find_map(|(_, item)| match item {
        FrameItem::Group(g) => page_probe(&g.frame),
        FrameItem::Tag(Tag::Start(elem, _)) => marker(elem, HINT)
            .filter(|d| matches!(d.get("hint"), Ok(Value::Str(h)) if h.as_str() == "page")),
        _ => None,
    })
}

/// One level of a `list` hint; an `em` indent resolves at `size`.
pub(super) fn hint_level(v: &Value, size: f64) -> Option<HintLevel> {
    let Value::Dict(d) = v else { return None };
    let get = |k: &str| d.get(k).ok().cloned().unwrap_or(Value::None);
    let text = |k: &str| match get(k) {
        Value::Str(s) => s.to_string(),
        _ => String::new(),
    };
    let format = match get("format") {
        Value::Str(s) => match s.as_str() {
            "lower-letter" => NumberFormat::LowerLetter,
            "upper-letter" => NumberFormat::UpperLetter,
            "lower-roman" => NumberFormat::LowerRoman,
            "upper-roman" => NumberFormat::UpperRoman,
            _ => NumberFormat::Decimal,
        },
        _ => NumberFormat::Decimal,
    };
    Some(HintLevel {
        format,
        prefix: text("prefix"),
        suffix: text("suffix"),
        underline: matches!(get("underline"), Value::Bool(true)),
        visible: !matches!(get("visible"), Value::Bool(false)),
        indent: length(&get("indent"), size),
    })
}

/// The alignment whose horizontal part set rules give all of `body`, spaces
/// left out, or `None` where they give none. Typst aligns content that forms
/// no paragraph, such as a cell's text, by the styles all of it shares,
/// which a probe outside `body` cannot see. The rules are folded over two
/// outer alignments: a horizontal part they set wins over both.
pub(super) fn shared_align(body: &Content) -> Option<Alignment> {
    let mut styles = Styles::new();
    let mut at = body;
    loop {
        if let Some(s) = at.to_packed::<StyledElem>() {
            let mut inner = s.styles.clone();
            inner.apply(styles);
            styles = inner;
            at = &s.child;
        } else if let Some(seq) = at.to_packed::<SequenceElem>() {
            let mut rest = seq
                .children
                .iter()
                .filter(|c| !c.is::<SpaceElem>() && !c.is::<ParbreakElem>());
            match (rest.next(), rest.next()) {
                (Some(only), None) => at = only,
                _ => break,
            }
        } else {
            break;
        }
    }
    let under = |x: HAlignment| {
        let mut outer = Styles::new();
        outer.set(AlignElem::alignment, x + VAlignment::Top);
        StyleChain::new(&outer)
            .chain(&styles)
            .get(AlignElem::alignment)
    };
    let a = under(HAlignment::Left);
    (a.x() == under(HAlignment::Right).x()).then_some(a)
}

/// The alignment `v` names, as start or end of text running right to left
/// when `rtl`.
pub(super) fn halign(v: &Value, rtl: bool) -> HAlign {
    v.clone()
        .cast::<Alignment>()
        .ok()
        .and_then(|a| h_align(a, rtl))
        .unwrap_or_default()
}

/// The horizontal part of `a`, as start or end of text running right to
/// left when `rtl`; `None` when `a` is only vertical.
pub(super) fn h_align(a: Alignment, rtl: bool) -> Option<HAlign> {
    Some(match a.x()? {
        HAlignment::Center => HAlign::Center,
        HAlignment::End => HAlign::End,
        HAlignment::Right if !rtl => HAlign::End,
        HAlignment::Left if rtl => HAlign::End,
        _ => HAlign::Start,
    })
}

pub(super) fn v_align(a: Alignment) -> Option<VAlign> {
    Some(match a.y()? {
        VAlignment::Top => VAlign::Top,
        VAlignment::Horizon => VAlign::Horizon,
        VAlignment::Bottom => VAlign::Bottom,
    })
}

/// A relative length as its ratio and its length in points, an `em`
/// resolved against `size`.
pub(super) fn rel(v: &Value, size: f64) -> Option<(f64, f64)> {
    match v {
        Value::Ratio(r) => Some((r.get(), 0.0)),
        Value::Relative(r) => Some((r.rel.get(), r.abs.abs.to_pt() + r.abs.em.get() * size)),
        v => length(v, size).map(|l| (0.0, l)),
    }
}

/// An absolute length in points, an `em` resolved against `size`.
pub(super) fn length(v: &Value, size: f64) -> Option<f64> {
    match v {
        Value::Length(l) => Some(l.abs.to_pt() + l.em.get() * size),
        Value::Relative(r) if r.rel.is_zero() => Some(r.abs.abs.to_pt() + r.abs.em.get() * size),
        _ => None,
    }
}

/// The stroke a block or rect probe records on each side, top, right,
/// bottom and left, where it sets one: unset sides draw none.
fn strokes(v: &Value, size: f64) -> Option<SideStrokes> {
    if matches!(v, Value::None | Value::Auto) {
        return None;
    }
    let sides = v
        .clone()
        .cast::<typst::layout::Sides<Option<Option<Stroke>>>>()
        .ok()?;
    let all = [&sides.top, &sides.right, &sides.bottom, &sides.left];
    if all
        .iter()
        .any(|s| matches!(s, Some(Some(s)) if matches!(s.dash, Smart::Custom(Some(_)))))
    {
        return None;
    }
    let side = |s: Option<Option<Stroke>>| {
        let s = s.flatten()?;
        let w = s
            .thickness
            .custom()
            .map_or(1.0, |l| l.abs.to_pt() + l.em.get() * size);
        let c = s.paint.custom().map_or(Rgb(0, 0, 0), |p| rgb(&p));
        Some((w, c))
    };
    Some([
        side(sides.top),
        side(sides.right),
        side(sides.bottom),
        side(sides.left),
    ])
}

/// How far a painted box's edge stands from its content: its `inset` and
/// the `outset` that grows its paint past its layout.
fn beyond(inset: Sides, outset: Sides) -> Sides {
    Sides {
        top: inset.top + outset.top,
        right: inset.right + outset.right,
        bottom: inset.bottom + outset.bottom,
        left: inset.left + outset.left,
    }
}

/// A block's inset, an `em` resolved against `size` and a ratio left out.
fn inset(v: &Value, size: f64) -> Sides {
    let side = |k: &str| {
        match v {
            Value::Dict(d) => d.get(k).ok().and_then(|v| length(v, size)),
            v => length(v, size),
        }
        .unwrap_or(0.0)
    };
    Sides {
        top: side("top"),
        right: side("right"),
        bottom: side("bottom"),
        left: side("left"),
    }
}

/// A page margin side: `auto` is Typst's 2.5/21 of the shorter side, a ratio
/// is of the page's extent along that side's axis.
pub(super) fn margin_side(v: &Value, extent: f64, short: f64, size: f64) -> Option<f64> {
    match v {
        Value::Auto => Some(2.5 / 21.0 * short),
        Value::Ratio(r) => Some(r.get() * extent),
        Value::Relative(r) => {
            Some(r.rel.get() * extent + r.abs.abs.to_pt() + r.abs.em.get() * size)
        }
        v => length(v, size),
    }
}

pub(super) fn page_setup(d: &Dict, size: [f64; 2]) -> Option<PageSetup> {
    let get = |k: &str| d.get(k).ok().cloned().unwrap_or(Value::None);
    let text = length(&get("size"), 0.0).unwrap_or(11.0);
    let short = size[0].min(size[1]);
    let margin = get("margin");
    let side = |keys: &[&str], extent: f64| -> Option<f64> {
        match &margin {
            Value::Dict(m) => {
                let v = keys
                    .iter()
                    .find_map(|k| m.get(k).ok())
                    .cloned()
                    .unwrap_or(Value::Auto);
                margin_side(&v, extent, short, text)
            }
            v => margin_side(v, extent, short, text),
        }
    };
    let margins = Sides {
        top: side(&["top", "y", "rest"], size[1])?,
        bottom: side(&["bottom", "y", "rest"], size[1])?,
        left: side(&["left", "inside", "x", "rest"], size[0])?,
        right: side(&["right", "outside", "x", "rest"], size[0])?,
    };
    let columns = match get("columns") {
        Value::Int(n) => n.max(1) as u32,
        _ => 1,
    };
    let body = size[0] - margins.left - margins.right;
    Some(PageSetup {
        margins,
        columns,
        gutter: margin_side(&get("gutter"), body, short, text)?,
        flipped: matches!(get("flipped"), Value::Bool(true)),
        header_ascent: margin_side(&get("ascent"), margins.top, short, text)?,
        footer_descent: margin_side(&get("descent"), margins.bottom, short, text)?,
        lines_restart: matches!(get("lines"), Value::Str(s) if s.as_str() == "page"),
    })
}
