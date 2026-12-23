//! The layout node an element's start tag opens.

use super::Reader;
use super::geom::rgb;
use crate::layout::{HAlign, Marker, NodeKind, NumberFormat, Rgb, SideStrokes, Sides, VAlign};
use crate::notice::Code;
use typst::comemo::Track;
use typst::foundations::{Content, Context, Smart, StyleChain};
use typst::layout::{
    Alignment, GridElem, HAlignment, Length, PlaceElem, PlacementScope, Sides as TSides, VAlignment,
};
use typst::model::{
    Destination, EmphElem, EnumElem, FigureCaption, FigureElem, HeadingElem, LinkElem, LinkTarget,
    ListElem, ListMarker, Numbering, OutlineElem, OutlineEntry, ParElem, QuoteElem, StrongElem,
    TableElem, TitleElem,
};
use typst::pdf::{PdfMarkerTag, PdfMarkerTagKind};
use typst::text::{
    HighlightElem, RawElem, SpaceElem, StrikeElem, SubElem, SuperElem, TextElem, UnderlineElem,
};
use typst::visualize::Paint;

impl Reader<'_> {
    /// How many lists of the kind `pred` accepts enclose the walk.
    pub(super) fn depth(&self, pred: impl Fn(&Marker) -> bool) -> usize {
        self.stack
            .iter()
            .filter_map(|o| o.node)
            .filter(|&n| matches!(&self.out.nodes[n].kind, NodeKind::List { marker, .. } if pred(marker)))
            .count()
    }

    /// A list's marker from its own fields at its nesting depth.
    pub(super) fn list_kind(&mut self, elem: &Content) -> Option<NodeKind> {
        let styles = StyleChain::default();
        let end = |a: Alignment| matches!(a.x(), Some(HAlignment::Right | HAlignment::End));
        if let Some(list) = elem.to_packed::<ListElem>() {
            let depth = self.depth(|m| matches!(m, Marker::Bullet(_)));
            let marker = match list.marker.get_ref(styles) {
                ListMarker::Content(v) if !v.is_empty() => Some(&v[depth % v.len()]),
                _ => None,
            };
            let glyph = marker.map(|m| m.plain_text()).unwrap_or_default();
            let glyph = if marker.is_some_and(blank) {
                String::new()
            } else if glyph.trim().is_empty() {
                self.tally.raise(Code::BulletReplaced, "");
                "\u{2022}".to_string()
            } else {
                glyph.trim().to_string()
            };
            return Some(NodeKind::List {
                marker: Marker::Bullet(glyph),
                label_end: end(list.marker_align.get(styles)),
            });
        }
        let list = elem.to_packed::<EnumElem>()?;
        let depth = self.depth(|m| !matches!(m, Marker::Bullet(_)));
        let start = match list.start.get(styles) {
            typst::foundations::Smart::Custom(n) => n,
            typst::foundations::Smart::Auto => 1,
        };
        let numbers: Vec<Option<u64>> = list
            .children
            .iter()
            .map(|item| item.number.get(styles).custom())
            .collect();
        let start = numbers.first().copied().flatten().unwrap_or(start);
        let counted = numbers
            .iter()
            .zip(start..)
            .all(|(n, at)| n.is_none_or(|n| n == at));
        let marker = match list.numbering.get_ref(styles) {
            Numbering::Pattern(p) if counted && !list.reversed.get(styles) => {
                let format = |sys: &dyn Fn() -> Option<&'static str>| match sys() {
                    Some("1") => Some(NumberFormat::Decimal),
                    Some("a") => Some(NumberFormat::LowerLetter),
                    Some("A") => Some(NumberFormat::UpperLetter),
                    Some("i") => Some(NumberFormat::LowerRoman),
                    Some("I") => Some(NumberFormat::UpperRoman),
                    _ => None,
                };
                let piece = |k: usize| {
                    let (prefix, sys) = &p.pieces[k.min(p.pieces.len() - 1)];
                    Some((prefix.to_string(), format(&|| sys.shorthand())?))
                };
                let counters: Option<Vec<(String, NumberFormat)>> = if list.full.get(styles) {
                    (0..=depth).map(piece).collect()
                } else {
                    piece(depth).map(|(_, f)| {
                        let prefix = p.pieces.first().map(|(s, _)| s.to_string());
                        vec![(prefix.unwrap_or_default(), f)]
                    })
                };
                match counters {
                    Some(counters) if !p.pieces.is_empty() => Marker::Numbered {
                        counters,
                        suffix: p.suffix.to_string(),
                        start,
                    },
                    _ => Marker::Printed,
                }
            }
            Numbering::Func(f)
                if counted && !list.reversed.get(styles) && !list.full.get(styles) =>
            {
                let printed: Vec<String> = super::with_engine(self.world, self.flow, |engine| {
                    SAMPLED
                        .into_iter()
                        .map(|k| {
                            f.call(engine, Context::default().track(), [start + k])
                                .map(|v| v.display().plain_text().to_string())
                                .unwrap_or_default()
                        })
                        .collect()
                });
                counted_pattern(&printed, start).map_or(Marker::Printed, |(prefix, f, suffix)| {
                    Marker::Numbered {
                        counters: vec![(prefix, f)],
                        suffix,
                        start,
                    }
                })
            }
            _ => Marker::Printed,
        };
        // Word counts `z, aa, bb` where Typst counts `z, aa, ab`.
        let lettered = matches!(&marker, Marker::Numbered { counters, .. }
            if matches!(counters.last(), Some((_, NumberFormat::LowerLetter | NumberFormat::UpperLetter))));
        let marker = if lettered && start + numbers.len() as u64 > 28 {
            Marker::Printed
        } else {
            marker
        };
        if marker == Marker::Printed {
            self.tally.raise(Code::NumbersPrinted, "");
        }
        Some(NodeKind::List {
            marker,
            label_end: end(list.number_align.get(styles)),
        })
    }
}

/// The numbers past a list's start whose labels a numbering function is
/// read at: the first three, and the first two of two digits from 1.
const SAMPLED: [u64; 5] = [0, 1, 2, 9, 10];

/// The prefix, number format and suffix that print `printed`, the labels
/// of [`SAMPLED`] numbers from `start` on, where one pattern Word can count
/// prints them all.
fn counted_pattern(printed: &[String], start: u64) -> Option<(String, NumberFormat, String)> {
    let formats = [
        NumberFormat::Decimal,
        NumberFormat::LowerLetter,
        NumberFormat::UpperLetter,
        NumberFormat::LowerRoman,
        NumberFormat::UpperRoman,
    ];
    let show = |f: NumberFormat, n: u64| -> String {
        let pattern = match f {
            NumberFormat::Decimal => "1",
            NumberFormat::LowerLetter => "a",
            NumberFormat::UpperLetter => "A",
            NumberFormat::LowerRoman => "i",
            NumberFormat::UpperRoman => "I",
        };
        <typst::model::NumberingPattern as std::str::FromStr>::from_str(pattern)
            .ok()
            .and_then(|p| p.apply(None, &[n]).ok())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let first = printed.first()?;
    formats.into_iter().find_map(|f| {
        let n = show(f, start);
        let at = first.find(&n)?;
        let (prefix, suffix) = (&first[..at], &first[at + n.len()..]);
        printed
            .iter()
            .zip(SAMPLED)
            .all(|(p, k)| *p == format!("{prefix}{}{suffix}", show(f, start + k)))
            .then(|| (prefix.to_string(), f, suffix.to_string()))
    })
}

/// Whether a marker prints nothing: no content, or text of spaces alone.
fn blank(marker: &Content) -> bool {
    marker.is_empty()
        || marker.is::<SpaceElem>()
        || marker
            .to_packed::<TextElem>()
            .is_some_and(|t| t.text.trim().is_empty())
}

pub(super) fn node_kind(elem: &Content) -> Option<NodeKind> {
    let styles = StyleChain::default();
    if let Some(par) = elem.to_packed::<ParElem>() {
        let ind = |v: Length| v.abs.to_pt();
        return Some(NodeKind::Par {
            justify: par.justify.get(styles),
            first_line: ind(par.first_line_indent.get(styles).amount()),
            hanging: ind(par.hanging_indent.get(styles)),
            style: None,
            left: None,
        });
    }
    if let Some(h) = elem.to_packed::<HeadingElem>() {
        let level = match h.level.get(styles) {
            typst::foundations::Smart::Custom(l) => l.get(),
            typst::foundations::Smart::Auto => h.depth.get(styles).get() + h.offset.get(styles),
        };
        return Some(NodeKind::Heading {
            level: level.min(9) as u8,
            outlined: h.outlined.get(styles),
            numbered: h.numbering.get_ref(styles).is_some(),
            title: h.body.plain_text().to_string(),
        });
    }
    if let Some(m) = elem.to_packed::<PdfMarkerTag>() {
        return match m.kind {
            PdfMarkerTagKind::ListItemLabel => Some(NodeKind::ListLabel),
            PdfMarkerTagKind::ListItemBody
            | PdfMarkerTagKind::TermsItemBody
            | PdfMarkerTagKind::BibEntry => Some(NodeKind::ListBody),
            PdfMarkerTagKind::Bibliography(true) => Some(NodeKind::List {
                marker: Marker::Printed,
                label_end: false,
            }),
            _ => None,
        };
    }
    if let Some(link) = elem.to_packed::<LinkElem>() {
        return match &link.dest {
            LinkTarget::Dest(Destination::Url(url)) => Some(NodeKind::Link {
                url: url.as_str().to_string(),
            }),
            _ => None,
        };
    }
    if let Some(place) = elem.to_packed::<PlaceElem>() {
        let valign = match place.alignment.get(styles) {
            typst::foundations::Smart::Custom(a) => match a.y() {
                Some(VAlignment::Top) => Some(VAlign::Top),
                Some(VAlignment::Horizon) => Some(VAlign::Horizon),
                Some(VAlignment::Bottom) => Some(VAlign::Bottom),
                None => None,
            },
            typst::foundations::Smart::Auto => None,
        };
        return Some(NodeKind::Place {
            float: place.float.get(styles),
            valign,
            page_wide: place.scope.get(styles) == PlacementScope::Parent,
        });
    }
    let kind = if elem.is::<StrongElem>() {
        NodeKind::Strong
    } else if elem.is::<EmphElem>() {
        NodeKind::Emph
    } else if let Some(u) = elem.to_packed::<UnderlineElem>() {
        NodeKind::Underline(underline_style(&u.stroke.get_cloned(styles)))
    } else if elem.is::<StrikeElem>() {
        NodeKind::Strike
    } else if let Some(h) = elem.to_packed::<HighlightElem>() {
        NodeKind::Highlight {
            fill: h
                .fill
                .get_ref(styles)
                .as_ref()
                .map_or(Rgb(255, 255, 0), rgb),
        }
    } else if elem.is::<SubElem>() {
        NodeKind::Sub
    } else if elem.is::<SuperElem>() {
        NodeKind::Super
    } else if elem.is::<TableElem>() || elem.is::<GridElem>() {
        NodeKind::Table {
            columns: Vec::new(),
            content_sized: Vec::new(),
            rows: Vec::new(),
            fixed_rows: Vec::new(),
            header_rows: 0,
            grid: elem.is::<GridElem>(),
        }
    } else if let Some(o) = elem.to_packed::<OutlineElem>() {
        NodeKind::Toc {
            depth: o.depth.get(styles).map(|d| d.get().min(9) as u8),
        }
    } else if let Some(e) = elem.to_packed::<OutlineEntry>() {
        NodeKind::TocEntry {
            level: e.level.get().min(9) as u8,
        }
    } else if elem
        .to_packed::<QuoteElem>()
        .is_some_and(|q| q.block.get(styles))
    {
        NodeKind::Quote
    } else if let Some(raw) = elem.to_packed::<RawElem>().filter(|r| r.block.get(styles)) {
        NodeKind::Raw {
            align: match raw.align.get(styles) {
                HAlignment::Center => HAlign::Center,
                HAlignment::End | HAlignment::Right => HAlign::End,
                HAlignment::Start | HAlignment::Left => HAlign::Start,
            },
        }
    } else if elem.is::<FigureElem>() {
        NodeKind::Figure
    } else if elem.is::<FigureCaption>() {
        NodeKind::Caption
    } else if elem.is::<TitleElem>() {
        NodeKind::Title
    } else {
        return None;
    };
    Some(kind)
}

pub(super) fn smart_index(v: typst::foundations::Smart<usize>) -> u32 {
    match v {
        typst::foundations::Smart::Custom(i) => i as u32,
        typst::foundations::Smart::Auto => 0,
    }
}

/// A cell's fill, inset and strokes from its resolved fields; an `em`
/// resolves at `size`.
pub(super) fn cell_style(
    inset: Smart<TSides<Option<typst::layout::Rel<Length>>>>,
    fill: &Smart<Option<Paint>>,
    stroke: &TSides<Option<Option<std::sync::Arc<typst::visualize::Stroke>>>>,
    size: f64,
) -> (Option<Rgb>, Sides, SideStrokes) {
    let len = |l: Length| l.abs.to_pt() + l.em.get() * size;
    let inset = match inset {
        Smart::Custom(i) => {
            let side = |v: Option<typst::layout::Rel<Length>>| v.map_or(0.0, |r| len(r.abs));
            Sides {
                top: side(i.top),
                right: side(i.right),
                bottom: side(i.bottom),
                left: side(i.left),
            }
        }
        Smart::Auto => Sides::default(),
    };
    let fill = match fill {
        Smart::Custom(Some(p)) => Some(rgb(p)),
        _ => None,
    };
    let side = |v: &Option<Option<std::sync::Arc<typst::visualize::Stroke>>>| match v {
        Some(Some(s)) => {
            let width = match s.thickness {
                Smart::Custom(l) => len(l),
                Smart::Auto => 1.0,
            };
            let color = match &s.paint {
                Smart::Custom(p) => rgb(p),
                Smart::Auto => Rgb(0, 0, 0),
            };
            let style = line_style(&s.dash);
            Some((width, color, style))
        }
        _ => None,
    };
    let borders = [
        side(&stroke.top),
        side(&stroke.right),
        side(&stroke.bottom),
        side(&stroke.left),
    ];
    (fill, inset, borders)
}

fn underline_style(stroke: &Smart<typst::visualize::Stroke>) -> crate::layout::LineStyle {
    use crate::layout::LineStyle;
    let Smart::Custom(stroke) = stroke else {
        return LineStyle::Single;
    };
    line_style(&stroke.dash)
}

/// How a stroke with `dash` is drawn: dotted where its first dash is a dot.
pub(super) fn line_style<T: typst::utils::Numeric>(
    dash: &Smart<Option<typst::visualize::DashPattern<T>>>,
) -> crate::layout::LineStyle {
    use crate::layout::LineStyle;
    use typst::visualize::DashLength;
    match dash {
        Smart::Custom(Some(pattern)) => match pattern.array.first() {
            Some(DashLength::LineWidth) => LineStyle::Dotted,
            Some(DashLength::Length(l)) if l.is_zero() => LineStyle::Dotted,
            Some(_) => LineStyle::Dashed,
            None => LineStyle::Single,
        },
        _ => LineStyle::Single,
    }
}
