//! An equation as Office Math, read from the math IR Typst lays it out from.
//!
//! The IR is resolved again here, outside the compile, under the library's
//! base styles and the equation's own show-set rules: what Typst would lay
//! out, before a quill's show rules on math elements apply. An item with no
//! Office Math form, such as a box or other content set inside math, makes
//! the whole equation `None`, and the reader carries it as a picture.

use quillmark_docx::math::{ColumnAlign, FracKind, Math};
use typst::World;
use typst::foundations::NativeElement;
use typst::foundations::{Packed, ShowSet, StyleChain};
use typst::introspection::{Counter, Introspector, Locator};
use typst::layout::FixedAlignment;
use typst::math::ir::{FencedBody, MathComponent, MathItem, MathKind, Position, resolve_equation};
use typst::math::{EquationElem, LeftRightAlternator};
use typst::routines::Arenas;
use typst::syntax::Span;
use unicode_math_class::MathClass;

/// `eq`'s body as Office Math, and the number it prints where it is a
/// numbered display equation.
pub(super) fn office_math(
    eq: &Packed<EquationElem>,
    world: &dyn World,
    flow: &dyn Introspector,
) -> Option<(Vec<Math>, Option<String>)> {
    let base = StyleChain::new(&world.library().styles);
    let shown = eq.show_set(base);
    let styles = base.chain(&shown);
    let loc = eq.location()?;
    let arenas = Arenas::default();
    super::with_engine(world, flow, |engine| {
        let item = resolve_equation(eq, engine, Locator::synthesize(loc), &arenas, styles).ok()?;
        let body = row(&item)?;
        let number = match eq.numbering.get_ref(StyleChain::default()) {
            Some(numbering) if eq.block.get(StyleChain::default()) => Some(
                Counter::of(EquationElem::ELEM)
                    .display_at(engine, loc, styles, numbering, Span::detached())
                    .ok()?
                    .plain_text()
                    .to_string(),
            ),
            _ => None,
        };
        Some((body, number))
    })
}

/// The letters and digits `row` sets, each as often as it sets it.
pub(super) fn letters(row: &[Math]) -> Vec<char> {
    let mut out = Vec::new();
    collect_letters(row, &mut out);
    out
}

fn collect_letters(row: &[Math], out: &mut Vec<char>) {
    let text = |s: &str, out: &mut Vec<char>| out.extend(s.chars().filter(|c| c.is_alphanumeric()));
    for m in row {
        match m {
            Math::Run(s) | Math::Text(s) => text(s, out),
            Math::Frac { num, den, .. } => {
                collect_letters(num, out);
                collect_letters(den, out);
            }
            Math::Scripts { base, sub, sup }
            | Math::Limits {
                base,
                under: sub,
                over: sup,
            } => {
                collect_letters(base, out);
                sub.iter().chain(sup).for_each(|r| collect_letters(r, out));
            }
            Math::PreScripts { base, sub, sup } => {
                collect_letters(base, out);
                collect_letters(sub, out);
                collect_letters(sup, out);
            }
            Math::Func { name, body } => {
                collect_letters(name, out);
                collect_letters(body, out);
            }
            Math::Nary {
                chr,
                sub,
                sup,
                body,
                ..
            } => {
                text(chr, out);
                sub.iter().chain(sup).for_each(|r| collect_letters(r, out));
                collect_letters(body, out);
            }
            Math::Radical { index, body } => {
                index.iter().for_each(|r| collect_letters(r, out));
                collect_letters(body, out);
            }
            Math::Delim { open, close, body } => {
                text(open, out);
                text(close, out);
                collect_letters(body, out);
            }
            Math::Accent { chr, base } | Math::GroupChr { chr, base, .. } => {
                text(chr, out);
                collect_letters(base, out);
            }
            Math::Bar { base, .. } | Math::Strike { base, .. } => collect_letters(base, out),
            Math::Matrix { rows, .. } => {
                rows.iter().flatten().for_each(|c| collect_letters(c, out))
            }
            Math::Lines(lines) => lines.iter().for_each(|l| collect_letters(l, out)),
            Math::Aligned(lines) => lines.iter().flatten().for_each(|l| collect_letters(l, out)),
        }
    }
}

fn row(item: &MathItem) -> Option<Vec<Math>> {
    let mut out = Vec::new();
    items(item.as_slice(), &mut out)?;
    Some(merged(out))
}

/// `out` with adjacent runs joined.
fn merged(row: Vec<Math>) -> Vec<Math> {
    let mut out: Vec<Math> = Vec::with_capacity(row.len());
    for m in row {
        match (out.last_mut(), m) {
            (Some(Math::Run(a)), Math::Run(b)) | (Some(Math::Text(a)), Math::Text(b)) => {
                a.push_str(&b)
            }
            (_, m) => out.push(m),
        }
    }
    out
}

fn items(list: &[MathItem], out: &mut Vec<Math>) -> Option<()> {
    let mut i = 0;
    while i < list.len() {
        if let Some((chr, sub, sup, beside)) = nary(&list[i])? {
            let body = match argument(&list[i + 1..]) {
                Some(n) => {
                    i += 1 + n;
                    row(&list[i])?
                }
                None => Vec::new(),
            };
            out.push(Math::Nary {
                chr,
                sub,
                sup,
                beside,
                body,
            });
        } else if let Some(n) = operator_name(&list[i])
            .then(|| argument(&list[i + 1..]))
            .flatten()
        {
            let mut name = Vec::new();
            item(&list[i], &mut name)?;
            i += 1 + n;
            let body = row(&list[i])?;
            out.push(Math::Func {
                name: merged(name),
                body,
            });
        } else if matches!(list[i], MathItem::Space)
            && (matches!(out.last(), Some(Math::Text(_))) || list.get(i + 1).is_some_and(text_item))
        {
            out.push(Math::Text(" ".into()));
        } else {
            item(&list[i], out)?;
        }
        i += 1;
    }
    Some(())
}

/// Where in `rest` the item a function name or large operator applies to
/// is: the first that is not space.
fn argument(rest: &[MathItem]) -> Option<usize> {
    rest.iter().position(|m| {
        !matches!(
            m,
            MathItem::Space | MathItem::Spacing(..) | MathItem::Tag(_)
        )
    })
}

/// Whether `m` is ordinary text, which Word sets with no space around it.
fn text_item(m: &MathItem) -> bool {
    matches!(
        m,
        MathItem::Component(MathComponent {
            kind: MathKind::Text(_),
            props,
            ..
        }) if props.class() != MathClass::Large
    )
}

/// Whether `m` is a function name such as `sin` or `lim`, with or without
/// limits, which Word spaces from its argument only as a function.
fn operator_name(m: &MathItem) -> bool {
    let MathItem::Component(c) = m else {
        return false;
    };
    match &c.kind {
        MathKind::Text(_) => c.props.class() == MathClass::Large,
        MathKind::Scripts(s) => {
            s.top_left.is_none()
                && s.bottom_left.is_none()
                && s.top_right.is_none()
                && s.bottom_right.is_none()
                && operator_name(&s.base)
        }
        _ => false,
    }
}

type Nary = (String, Option<Vec<Math>>, Option<Vec<Math>>, bool);

/// The parts of a large operator with scripts or limits that Word sets as an
/// n-ary operator over what follows: `Some(None)` where `m` is not one.
fn nary(m: &MathItem) -> Option<Option<Nary>> {
    let MathItem::Component(MathComponent {
        kind: MathKind::Scripts(s),
        ..
    }) = m
    else {
        return Some(None);
    };
    let Some(chr) = large_op(&s.base) else {
        return Some(None);
    };
    if s.top_left.is_some() || s.bottom_left.is_some() {
        return Some(None);
    }
    let limits = s.top.is_some() || s.bottom.is_some();
    let scripts = s.top_right.is_some() || s.bottom_right.is_some();
    if limits && scripts {
        return Some(None);
    }
    let (sub, sup) = if limits {
        (&s.bottom, &s.top)
    } else {
        (&s.bottom_right, &s.top_right)
    };
    let sub = opt(sub)?;
    let sup = opt(sup)?;
    Some(Some((chr, sub, sup, !limits)))
}

/// The character of `m` where it is one glyph Word knows as an n-ary
/// operator.
fn large_op(m: &MathItem) -> Option<String> {
    let MathItem::Component(MathComponent {
        kind: MathKind::Glyph(g),
        props,
        ..
    }) = m
    else {
        return None;
    };
    let mut chars = g.text.chars();
    let c = chars.next()?;
    let known = "∑∏∐∫∬∭∮∯∰∱∲∳⋀⋁⋂⋃⨀⨁⨂⨄⨆⨌";
    (chars.next().is_none() && props.class() == MathClass::Large && known.contains(c))
        .then(|| c.to_string())
}

fn item(m: &MathItem, out: &mut Vec<Math>) -> Option<()> {
    match m {
        MathItem::Tag(_) | MathItem::Space => {}
        MathItem::Spacing(length, font, _) => {
            let size = font.to_pt();
            let width = length.abs.to_pt() + length.em.get() * size;
            if size > 0.0 && width > 0.0 {
                let ems = width / size;
                let space = if ems >= 0.75 {
                    "\u{2003}".repeat(ems.round() as usize)
                } else if ems >= 0.25 {
                    "\u{2004}".into()
                } else {
                    "\u{2009}".into()
                };
                out.push(Math::Run(space));
            }
        }
        MathItem::Component(c) => component(c, out)?,
    }
    Some(())
}

fn component(c: &MathComponent, out: &mut Vec<Math>) -> Option<()> {
    let m = match &c.kind {
        MathKind::Group(g) => return items(&g.items, out),
        MathKind::Glyph(g) => Math::Run(g.text.to_string()),
        MathKind::Number(n) => Math::Run(n.text.to_string()),
        MathKind::Text(t) if c.props.class() == MathClass::Large => Math::Run(t.text.to_string()),
        MathKind::Text(t) => Math::Text(t.text.to_string()),
        MathKind::Primes(p) => Math::Run(match p.count {
            1 => "′".into(),
            2 => "″".into(),
            3 => "‴".into(),
            4 => "⁗".into(),
            n => "′".repeat(n),
        }),
        MathKind::Fraction(f) => Math::Frac {
            num: row(&f.numerator)?,
            den: row(&f.denominator)?,
            kind: if f.line {
                FracKind::Bar
            } else {
                FracKind::NoBar
            },
        },
        MathKind::SkewedFraction(f) => Math::Frac {
            num: row(&f.numerator)?,
            den: row(&f.denominator)?,
            kind: FracKind::Skewed,
        },
        MathKind::Radical(r) => Math::Radical {
            index: opt(&r.index)?,
            body: row(&r.radicand)?,
        },
        MathKind::Fenced(f) => {
            let FencedBody::Owned(body) = &f.body else {
                return None;
            };
            let delim = |d: &Option<MathItem>| match d {
                Some(d) => glyph(d),
                None => Some(String::new()),
            };
            Math::Delim {
                open: delim(&f.open)?,
                close: delim(&f.close)?,
                body: row(body)?,
            }
        }
        MathKind::Scripts(s) => {
            let mut base = row(&s.base)?;
            let (under, over) = (opt(&s.bottom)?, opt(&s.top)?);
            if under.is_some() || over.is_some() {
                base = vec![Math::Limits { base, under, over }];
            }
            let (sub, sup) = (opt(&s.bottom_right)?, opt(&s.top_right)?);
            if sub.is_some() || sup.is_some() {
                base = vec![Math::Scripts { base, sub, sup }];
            }
            let (sub, sup) = (opt(&s.bottom_left)?, opt(&s.top_left)?);
            if sub.is_some() || sup.is_some() {
                base = vec![Math::PreScripts {
                    base,
                    sub: sub.unwrap_or_default(),
                    sup: sup.unwrap_or_default(),
                }];
            }
            out.extend(base);
            return Some(());
        }
        MathKind::Accent(a) => {
            let chr = glyph(&a.accent)?;
            let base = row(&a.base)?;
            let over = a.position == Position::Above;
            let combining = chr
                .chars()
                .all(|c| matches!(c, '\u{300}'..='\u{36F}' | '\u{20D0}'..='\u{20FF}'));
            if over && combining {
                Math::Accent { chr, base }
            } else {
                Math::GroupChr { chr, over, base }
            }
        }
        MathKind::Line(l) => Math::Bar {
            over: l.position == Position::Above,
            base: row(&l.base)?,
        },
        MathKind::Cancel(x) => Math::Strike {
            base: row(&x.base)?,
            up: x.cross || !x.invert_first_line,
            down: x.cross || x.invert_first_line,
        },
        MathKind::Multiline(m) if m.rows.is_empty() => return Some(()),
        MathKind::Multiline(m) => {
            let width = m.rows.iter().map(|r| r.len()).max().unwrap_or(0);
            let rows = m
                .rows
                .iter()
                .map(|r| r.iter().map(row).collect::<Option<Vec<_>>>())
                .collect::<Option<Vec<_>>>()?;
            if width <= 1 {
                Math::Lines(
                    rows.into_iter()
                        .map(|r| r.into_iter().flatten().collect())
                        .collect(),
                )
            } else if width == 2 {
                Math::Aligned(
                    padded(rows, 2)
                        .into_iter()
                        .map(|mut r| {
                            let after = r.pop().unwrap_or_default();
                            [r.pop().unwrap_or_default(), after]
                        })
                        .collect(),
                )
            } else {
                let columns = (0..width).map(aligned).collect();
                Math::Matrix {
                    rows: padded(rows, width),
                    columns,
                }
            }
        }
        MathKind::Table(t) => {
            let rows = t
                .cells
                .iter()
                .map(|r| {
                    r.iter()
                        .flat_map(|cell| cell.iter())
                        .map(row)
                        .collect::<Option<Vec<_>>>()
                })
                .collect::<Option<Vec<_>>>()?;
            let first = t.cells.first();
            let width = rows.iter().map(Vec::len).max().unwrap_or(0);
            let columns = first
                .map(|r| {
                    r.iter()
                        .flat_map(|cell| {
                            let n = cell.len();
                            (0..n).map(move |i| (i, n))
                        })
                        .map(|(i, n)| match t.align {
                            _ if n > 1 && t.alternator == LeftRightAlternator::Right => aligned(i),
                            _ if n > 1 && t.alternator == LeftRightAlternator::Left => {
                                aligned(i + 1)
                            }
                            FixedAlignment::Start => ColumnAlign::Left,
                            FixedAlignment::End => ColumnAlign::Right,
                            FixedAlignment::Center => ColumnAlign::Center,
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let mut columns = columns;
            columns.resize(width, ColumnAlign::Center);
            Math::Matrix {
                rows: padded(rows, width),
                columns,
            }
        }
        MathKind::Box(_) | MathKind::Mathml(_) | MathKind::External(_) => return None,
    };
    out.push(m);
    Some(())
}

/// The alignment of a multiline equation's `i`th column: Typst sets them
/// right and left by turns.
fn aligned(i: usize) -> ColumnAlign {
    if i.is_multiple_of(2) {
        ColumnAlign::Right
    } else {
        ColumnAlign::Left
    }
}

fn padded(mut rows: Vec<Vec<Vec<Math>>>, width: usize) -> Vec<Vec<Vec<Math>>> {
    for r in &mut rows {
        r.resize(width, Vec::new());
    }
    rows
}

/// The text of `m` where it is one glyph, as a delimiter or accent is.
fn glyph(m: &MathItem) -> Option<String> {
    match m {
        MathItem::Component(MathComponent {
            kind: MathKind::Glyph(g),
            ..
        }) => Some(g.text.to_string()),
        _ => None,
    }
}

/// `m` as a row where it sets anything, `Some(None)` where it is absent or
/// empty, and `None` where it has no Office Math form. Word draws an empty
/// script or limit as a placeholder box, where Typst draws nothing.
fn opt(m: &Option<MathItem>) -> Option<Option<Vec<Math>>> {
    match m {
        Some(m) => row(m).map(|r| (!r.is_empty()).then_some(r)),
        None => Some(None),
    }
}
