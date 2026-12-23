use std::collections::{BTreeSet, HashMap, HashSet};

use crate::layout::{
    ArtifactKind, BracketHint, Child, Counted, Geometry, HAlign, ItemKind, ItemRef, LayoutDoc,
    NodeId, NodeKind, Opacity, Page, Parity, PointHint, Rect, Rgb, Shape, TextRun, VAlign,
};
use crate::model::{
    Block, Blocks, HeaderRefs, Inline, NumFormat, Paragraph, Run, RunContent, RunProps,
    SectionStart, Twips,
};

use super::{Ctx, Lower, space, spacer, tw};

/// Gives each reference of `refs` that an earlier section made (`had`, for
/// the default and the first page) an empty part of `parts` when it has
/// none, since a Word section with no reference of a type shows the one
/// before it.
pub(super) fn fill_inherited(refs: &mut HeaderRefs, had: &mut [bool; 2], parts: &mut Vec<Blocks>) {
    for (slot, had) in [&mut refs.default, &mut refs.first].into_iter().zip(had) {
        if slot.is_none() && *had {
            parts.push(Blocks::from_paragraphs(vec![spacer(20)]));
            *slot = Some(parts.len() - 1);
        }
        *had |= slot.is_some();
    }
}

/// A printed page number as Word prints it: literal text around Word's
/// format of the page's count.
pub(super) struct Printed {
    pub(super) before: String,
    pub(super) format: NumFormat,
    pub(super) digits: String,
    pub(super) after: String,
}

/// The formats Word counts a page in as Typst does.
pub(super) const FORMATS: [NumFormat; 5] = [
    NumFormat::Decimal,
    NumFormat::LowerRoman,
    NumFormat::UpperRoman,
    NumFormat::LowerLetter,
    NumFormat::UpperLetter,
];

/// How `page` prints its number, when that is literal text around one of
/// Word's formats of its count; the count's last occurrence is the number.
pub(super) fn printed_number(page: &Page) -> Option<Printed> {
    let text = page.number_text.as_deref()?.trim();
    let n = page.number;
    FORMATS
        .into_iter()
        .filter_map(|format| {
            let digits = word_number(n, format)?;
            let joins: fn(char) -> bool = if format == NumFormat::Decimal {
                |c| c.is_ascii_digit()
            } else {
                char::is_alphabetic
            };
            let i = token_at(text, &digits, joins)?;
            Some(Printed {
                before: text[..i].to_string(),
                after: text[i + digits.len()..].to_string(),
                format,
                digits,
            })
        })
        .max_by_key(|p| text.len() - p.after.len())
}

/// `n` in one of Word's number formats, where Word counts it the way Typst
/// does.
pub(super) fn word_number(n: u64, format: NumFormat) -> Option<String> {
    let letter = |base: u8| {
        (1..=26)
            .contains(&n)
            .then(|| char::from(base + n as u8 - 1).to_string())
    };
    match format {
        NumFormat::Decimal => Some(n.to_string()),
        NumFormat::LowerRoman => roman(n).map(|r| r.to_lowercase()),
        NumFormat::UpperRoman => roman(n),
        NumFormat::LowerLetter => letter(b'a'),
        NumFormat::UpperLetter => letter(b'A'),
        NumFormat::Chicago => {
            let symbols = ["*", "\u{2020}", "\u{2021}", "\u{a7}"];
            symbols
                .get(n.checked_sub(1)? as usize)
                .map(|s| s.to_string())
        }
        _ => None,
    }
}

pub(super) fn roman(mut n: u64) -> Option<String> {
    if !(1..4000).contains(&n) {
        return None;
    }
    let mut out = String::new();
    for (v, s) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    Some(out)
}

/// Each place `token` stands in `text` with no `joins` character on either
/// side, first to last.
pub(super) fn tokens<'t>(
    text: &'t str,
    token: &'t str,
    joins: fn(char) -> bool,
) -> impl Iterator<Item = usize> + 't {
    text.match_indices(token).map(|(i, _)| i).filter(move |&i| {
        let before = text[..i].chars().next_back();
        let after = text[i + token.len()..].chars().next();
        !before.is_some_and(joins) && !after.is_some_and(joins)
    })
}

/// The last place `token` stands in `text` with no `joins` character on
/// either side.
pub(super) fn token_at(text: &str, token: &str, joins: fn(char) -> bool) -> Option<usize> {
    tokens(text, token, joins).last()
}

/// Where the first whole decimal number in `text` stands.
fn first_decimal(text: &str) -> Option<(usize, usize)> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let len = text[start..]
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len() - start);
    let joined = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    (!joined(text[..start].chars().next_back()) && !joined(text[start + len..].chars().next()))
        .then_some((start, start + len))
}

pub(super) fn is_roman(s: &str, upper: bool) -> bool {
    let set = if upper { "IVXLCDM" } else { "ivxlcdm" };
    !s.is_empty() && s.chars().all(|c| set.contains(c))
}

#[cfg(test)]
mod properties {
    use proptest::prelude::*;

    use std::collections::HashSet;

    use super::{number_at, printed_number};
    use crate::layout::{Page, PageSetup, Sides};
    use crate::model::NumFormat;

    fn page(number: u64, text: &str) -> Page {
        Page {
            size: [612.0, 792.0],
            setup: PageSetup {
                margins: Sides {
                    top: 72.0,
                    right: 72.0,
                    bottom: 72.0,
                    left: 72.0,
                },
                columns: 1,
                gutter: 0.0,
                flipped: false,
                header_ascent: 0.0,
                footer_descent: 0.0,
                lines_restart: false,
            },
            number,
            number_text: Some(text.into()),
            fill: crate::layout::Rgb(255, 255, 255),
            items: Vec::new(),
        }
    }

    /// The literal text before, the format and the literal text after.
    fn split(number: u64, text: &str) -> Option<(String, NumFormat, String)> {
        printed_number(&page(number, text)).map(|p| (p.before, p.format, p.after))
    }

    fn roman(mut n: u32) -> String {
        let table = [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ];
        let mut out = String::new();
        for (v, s) in table {
            while n >= v {
                out.push_str(s);
                n -= v;
            }
        }
        out
    }

    proptest! {
        #[test]
        fn a_roman_page_number_has_a_roman_format(n in 1u32..4000) {
            let r = roman(n);
            prop_assert_eq!(split(n as u64, &r), Some((String::new(), NumFormat::LowerRoman, String::new())));
            prop_assert_eq!(
                split(n as u64, &r.to_uppercase()),
                Some((String::new(), NumFormat::UpperRoman, String::new()))
            );
        }

        #[test]
        fn a_decimal_page_number_is_decimal(n in 0u64..100000) {
            prop_assert_eq!(split(n, &n.to_string()), Some((String::new(), NumFormat::Decimal, String::new())));
        }

        #[test]
        fn a_prefixed_page_number_keeps_its_prefix_as_text(n in 1u64..1000, chapter in 1u64..30) {
            prop_assert_eq!(
                split(n, &format!("{chapter}-{n}")),
                Some((format!("{chapter}-"), NumFormat::Decimal, String::new()))
            );
            prop_assert_eq!(
                split(n, &format!("A-{n}")),
                Some(("A-".to_string(), NumFormat::Decimal, String::new()))
            );
        }

        #[test]
        fn a_page_number_is_found_where_its_pattern_holds_it_even_beside_the_total(
            total in 2u64..1000,
            seed in 0u64..1000,
        ) {
            let n = seed % total + 1;
            let numbered = HashSet::from([("Page ".to_string(), format!(" of {total}"))]);
            let text = format!("Page {n} of {total}");
            prop_assert_eq!(
                number_at(&text, &n.to_string(), &numbered),
                Some((5, 5 + n.to_string().len()))
            );
            prop_assert_eq!(number_at(&format!("Form {n}"), &n.to_string(), &numbered), None);
        }

        #[test]
        fn a_number_that_is_not_its_count_is_not_split(n in 1u64..1000) {
            prop_assert_eq!(split(n, &(n + 1).to_string()), None);
        }
    }
}

/// What a section holds once for all its pages: size, margins, columns and
/// orientation.
type SetupKey = (Twips, Twips, [Twips; 4], u32, bool);

/// What a page's header or footer shows, its page number as the literal text
/// and format it is printed in, and each footnote it marks, since a mark
/// there is its number frozen as text.
type Signature = Vec<(i64, String)>;

/// The pages as Word sections see them, read once before the walk: the runs
/// of pages each section holds and how each starts, and each page's chrome
/// and printed number.
pub(super) struct Pages<'a> {
    doc: &'a LayoutDoc,
    /// Per page, the text its number displays as, trimmed, when not empty.
    number: Vec<Option<&'a str>>,
    printed: Vec<Option<Printed>>,
    /// The places a `chrome` hint holds.
    places: Vec<NodeId>,
    /// Per page, its header and its footer chrome.
    chrome: Vec<[Vec<NodeId>; 2]>,
    /// The drawings of a background that it draws on one page alone and
    /// within the margins, which the body carries: Word gives a page the
    /// header of the section its first line is in, so a section starting
    /// where Word's page does not would show them on the wrong page.
    own: HashSet<ItemRef>,
    signatures: Vec<[Signature; 2]>,
    /// The text around a page number that chrome prints on more than one
    /// number, which makes a chrome run holding the number a page number.
    numbered: HashSet<(String, String)>,
    /// How many pages' chrome holds the page's number where no field is
    /// written for it.
    pub(super) frozen: usize,
    pub(super) groups: Vec<Vec<usize>>,
    pub(super) starts: Vec<SectionStart>,
}

impl<'a> Pages<'a> {
    pub(super) fn new(doc: &'a LayoutDoc) -> Self {
        let places = chrome_places(doc);
        let chrome: Vec<[Vec<NodeId>; 2]> = (0..doc.pages.len())
            .map(|p| [false, true].map(|footer| chrome_on(doc, &places, p, footer)))
            .collect();
        let own = page_own(doc, &chrome);
        let mut pages = Pages {
            doc,
            number: doc
                .pages
                .iter()
                .map(|p| {
                    p.number_text
                        .as_deref()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                })
                .collect(),
            printed: doc.pages.iter().map(printed_number).collect(),
            places: places.into_iter().map(|c| c.1).collect(),
            chrome,
            own,
            signatures: Vec::new(),
            numbered: HashSet::new(),
            frozen: 0,
            groups: Vec::new(),
            starts: Vec::new(),
        };
        pages.numbered = pages.numbered_runs();
        pages.frozen = pages.frozen_pages();
        pages.signatures = (0..doc.pages.len())
            .map(|p| {
                let mut s = [0, 1].map(|f| pages.signature(&pages.chrome[p][f], p));
                if let Some(fill) = pages.tint(p) {
                    s[0].insert(0, (i64::MIN, format!("tint{fill:?}")));
                }
                s
            })
            .collect();
        pages.groups = pages.section_pages();
        pages.starts = (0..pages.groups.len())
            .map(|s| pages.section_start(s))
            .collect();
        pages
    }

    /// The header (`footer` false) or footer chrome on `page`: its artifacts
    /// and the places a `chrome` hint sends there.
    pub(super) fn chrome_of(&self, page: usize, footer: bool) -> &[NodeId] {
        &self.chrome[page][footer as usize]
    }

    /// The paper colour `page` is filled with, unless white.
    pub(super) fn tint(&self, page: usize) -> Option<Rgb> {
        let fill = self.doc.pages.get(page)?.fill;
        (fill != Rgb(255, 255, 255)).then_some(fill)
    }

    fn signature_of(&self, page: usize, footer: bool) -> &Signature {
        &self.signatures[page][footer as usize]
    }

    /// How `page` prints its number, when Word can print it.
    pub(super) fn printed(&self, page: usize) -> Option<&Printed> {
        self.printed[page].as_ref()
    }

    /// Whether the body carries `r`, a drawing of a background on its page
    /// alone.
    pub(super) fn is_own(&self, r: ItemRef) -> bool {
        self.own.contains(&r)
    }

    /// The node that tags `r`'s run as the page number, when the quill tags
    /// it.
    fn tag_of(&self, r: ItemRef) -> Option<NodeId> {
        let node = self.doc.item(r).node;
        self.doc
            .ancestor(node, |k| matches!(k, NodeKind::PageNumber))
    }

    pub(super) fn is_chrome_place(&self, n: NodeId) -> bool {
        self.places.contains(&n)
    }

    /// What `nodes`' chrome shows on `page`, with that run's x left out.
    fn signature(&self, nodes: &[NodeId], page: usize) -> Signature {
        let shown = self.printed(page).map_or_else(
            || "#".into(),
            |p| format!("{}#{:?}{}", p.before, p.format, p.after),
        );
        let mut out = Vec::new();
        for &n in nodes {
            for m in self.doc.subtree(n) {
                for c in &self.doc.nodes[m].children {
                    if let Child::Item(r) = c
                        && !self.is_own(*r)
                    {
                        match &self.doc.item(*r).kind {
                            ItemKind::Text(t)
                                if self.number_in(t, page, self.tag_of(*r)).is_some() =>
                            {
                                let (a, b, own) =
                                    self.number_in(t, page, self.tag_of(*r)).expect("a number");
                                let shown = match own {
                                    Some(format) => format!("#{format:?}"),
                                    None => shown.clone(),
                                };
                                out.push((
                                    (t.origin[1] * 10.0).round() as i64,
                                    format!("{}{shown}{}", &t.text[..a], &t.text[b..]),
                                ))
                            }
                            ItemKind::Text(t) => out.push((
                                (t.origin[1] * 10.0).round() as i64,
                                format!("{}@{}", t.text, (t.origin[0] * 10.0).round()),
                            )),
                            ItemKind::Image { rect, image, .. }
                            | ItemKind::Raster { rect, image, .. } => out.push((
                                (rect.y0 * 10.0).round() as i64,
                                format!("img{image}@{}", (rect.x0 * 10.0).round()),
                            )),
                            ItemKind::Math(eq) => out.push((
                                (eq.rect.y0 * 10.0).round() as i64,
                                format!("{:?}@{}", eq.body, (eq.rect.x0 * 10.0).round()),
                            )),
                            ItemKind::Shape(s) => out.push((
                                (s.rect.y0 * 10.0).round() as i64,
                                format!(
                                    "{:?}{:?}{:?}{:?}@{},{},{}",
                                    s.geometry,
                                    s.fill,
                                    s.stroke,
                                    s.opacity,
                                    (s.rect.x0 * 10.0).round(),
                                    (s.rect.x1 * 10.0).round(),
                                    (s.rect.y1 * 10.0).round(),
                                ),
                            )),
                            ItemKind::Mark(PointHint::FootnoteRef { note, .. }) => {
                                out.push((0, format!("note{note}")))
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        out
    }

    fn setup_key(&self, i: usize) -> SetupKey {
        let p = &self.doc.pages[i];
        let m = p.setup.margins;
        (
            tw(p.size[0]),
            tw(p.size[1]),
            [tw(m.top), tw(m.right), tw(m.bottom), tw(m.left)],
            p.setup.columns,
            p.setup.flipped,
        )
    }

    /// How section `s` starts: on the next odd or even page when Typst broke
    /// to one, on the same page when only its chrome or numbering changes
    /// and Typst broke the page where it was full, else on a new page.
    fn section_start(&self, s: usize) -> SectionStart {
        let groups = &self.groups;
        let (Some(&first), Some(&before)) = (
            groups[s].first(),
            s.checked_sub(1).and_then(|p| groups[p].last()),
        ) else {
            return SectionStart::NextPage;
        };
        match self.opening_break(first) {
            Some(Some(Parity::Odd)) => SectionStart::OddPage,
            Some(Some(Parity::Even)) => SectionStart::EvenPage,
            Some(None) => SectionStart::NextPage,
            None if self.setup_key(first) != self.setup_key(before) => SectionStart::NextPage,
            None => SectionStart::Continuous,
        }
    }

    /// The parity a page Typst broke to was asked for, when it was broken
    /// to: such a page carries a break mark before its first text outside
    /// chrome.
    fn opening_break(&self, page: usize) -> Option<Option<Parity>> {
        let chrome = |n: NodeId| {
            self.doc
                .ancestor(n, |k| matches!(k, NodeKind::Artifact { .. }))
                .is_some()
        };
        self.doc.pages[page]
            .items
            .iter()
            .find_map(|i| match i.kind {
                ItemKind::Mark(PointHint::Break { to, .. }) => Some(Some(to)),
                ItemKind::Text(_) if !chrome(i.node) => Some(None),
                _ => None,
            })
            .flatten()
    }

    /// Runs of consecutive pages one Word section holds: one page setup, one
    /// way of printing the page number, a count that runs on, chrome that
    /// is the same on every page but the first, and no break to an odd or
    /// even page after the first.
    fn section_pages(&self) -> Vec<Vec<usize>> {
        let doc = self.doc;
        let numbering = |i: usize| {
            self.number[i]?;
            Some(self.printed(i).map(|p| (&p.before, p.format, &p.after)))
        };
        let chrome = |i: usize| [false, true].map(|footer| self.signature_of(i, footer));
        let mut out: Vec<Vec<usize>> = Vec::new();
        for i in 0..doc.pages.len() {
            match out.last_mut() {
                Some(g)
                    if self.setup_key(g[0]) == self.setup_key(i)
                        && numbering(g[0]) == numbering(i)
                        && doc.pages[i].number == doc.pages[i - 1].number + 1
                        && g.get(1).is_none_or(|&d| chrome(d) == chrome(i))
                        && !matches!(self.opening_break(i), Some(Some(_))) =>
                {
                    g.push(i)
                }
                _ => out.push(vec![i]),
            }
        }
        if out.is_empty() {
            out.push(Vec::new());
        }
        out
    }

    /// Every text run of chrome on `page`, header then footer.
    fn chrome_texts(&self, page: usize) -> Vec<(ItemRef, &'a TextRun)> {
        let doc = self.doc;
        let mut out = Vec::new();
        for footer in [false, true] {
            for &n in self.chrome_of(page, footer) {
                for m in doc.subtree(n) {
                    for c in &doc.nodes[m].children {
                        if let Child::Item(r) = c
                            && let ItemKind::Text(t) = &doc.item(*r).kind
                        {
                            out.push((*r, t));
                        }
                    }
                }
            }
        }
        out
    }

    /// The text around each page number chrome prints that recurs around two
    /// or more different numbers.
    fn numbered_runs(&self) -> HashSet<(String, String)> {
        let mut seen: HashMap<(String, String), BTreeSet<&str>> = HashMap::new();
        for page in 0..self.doc.pages.len() {
            let Some(number) = self.number[page] else {
                continue;
            };
            for (_, TextRun { text, .. }) in self.chrome_texts(page) {
                for i in tokens(text, number, char::is_alphanumeric) {
                    let around = (text[..i].to_string(), text[i + number.len()..].to_string());
                    seen.entry(around).or_default().insert(number);
                }
            }
        }
        seen.into_iter()
            .filter(|(_, numbers)| numbers.len() >= 2)
            .map(|(around, _)| around)
            .collect()
    }

    /// The pages whose chrome holds the page's number where
    /// [`number_in`](Self::number_in) finds it, but whose number Word cannot
    /// count in any format, so no field is written for it.
    fn frozen_pages(&self) -> usize {
        (0..self.doc.pages.len())
            .filter(|&page| {
                self.printed(page).is_none()
                    && self.chrome_texts(page).into_iter().any(|(r, t)| {
                        matches!(self.number_in(t, page, self.tag_of(r)), Some((_, _, None)))
                    })
            })
            .count()
    }

    /// Where `page`'s printed number stands in a chrome text run, and the
    /// format it is in when that is not the one the page's own number takes:
    /// where the source prints the page counter, or in a run under `tag`,
    /// the node a hint tags as the page number, its first place there, or
    /// else where the page's count [recurs](Self::recast) there in another
    /// of Word's formats; otherwise the first place it stands alone or
    /// inside text that recurs around other numbers.
    pub(super) fn number_in(
        &self,
        run: &TextRun,
        page: usize,
        tag: Option<NodeId>,
    ) -> Option<(usize, usize, Option<NumFormat>)> {
        let text = run.text.as_str();
        let number = self.number[page]?;
        let own = |text: &str, a: usize, b: usize| {
            let i = tokens(&text[a..b], number, char::is_alphanumeric).next()?;
            Some((a + i, a + i + number.len(), None))
        };
        if let Some((a, b)) = run.counted.page
            && let Some(found) = own(text, a, b).or_else(|| self.recast(text, a, b, page))
        {
            return Some(found);
        }
        if tag.is_some() {
            let beside = || {
                self.chrome_texts(page)
                    .into_iter()
                    .any(|(r, t)| self.tag_of(r) == tag && own(&t.text, 0, t.text.len()).is_some())
            };
            return own(text, 0, text.len())
                .or_else(|| self.recast(text, 0, text.len(), page).filter(|_| !beside()));
        }
        number_at(text, number, &self.numbered).map(|(a, b)| (a, b, None))
    }

    /// Where `page`'s count stands in `text[a..b]` in one of Word's formats:
    /// the first place a neighbouring page prints its own count in the same
    /// text, as `p` in `p. xvi` and `A` in `Appendix A, page i` are words
    /// that count a page too. A page with no such neighbour takes the one
    /// place its count is the range's only word, unless a neighbour prints
    /// the same text around a different count.
    fn recast(
        &self,
        text: &str,
        a: usize,
        b: usize,
        page: usize,
    ) -> Option<(usize, usize, Option<NumFormat>)> {
        let count = self.doc.pages[page].number;
        let mut found: Vec<(usize, usize, NumFormat)> = FORMATS
            .into_iter()
            .filter_map(|format| {
                let shown = word_number(count, format)?;
                let i = tokens(&text[a..b], &shown, char::is_alphanumeric).next()?;
                Some((a + i, a + i + shown.len(), format))
            })
            .collect();
        found.sort_by_key(|f| f.0);
        let beside: Vec<usize> = [page.checked_sub(1), Some(page + 1)]
            .into_iter()
            .flatten()
            .filter(|&q| q < self.doc.pages.len() && self.doc.pages[q].number != count)
            .collect();
        let prints = |q: usize, want: &str| {
            self.chrome_texts(q)
                .into_iter()
                .any(|(_, t)| t.text == want)
        };
        let recurs = |&(i, j, format): &(usize, usize, NumFormat)| {
            beside.iter().any(|&q| {
                word_number(self.doc.pages[q].number, format)
                    .is_some_and(|n| prints(q, &format!("{}{n}{}", &text[..i], &text[j..])))
            })
        };
        if let Some(&(i, j, format)) = found.iter().find(|f| recurs(f)) {
            return Some((i, j, Some(format)));
        }
        let &[(i, j, format)] = &found[..] else {
            return None;
        };
        let lone = !(text[a..i].chars().chain(text[j..b].chars())).any(char::is_alphanumeric);
        (lone && !beside.iter().any(|&q| prints(q, text))).then_some((i, j, Some(format)))
    }

    /// Where the page count stands in a chrome text run whose `page` number
    /// ends at `end` and is in `format`, and the field that counts it: the
    /// first whole number after the page's, or in a run whose number the
    /// source prints, the first one where the source prints the page
    /// counter's final value or later in the same display, as
    /// `display(.., both: true)` prints it, when it is the document's page
    /// count or else its section's. It is read in `format`, or else in
    /// digits, and in roman numerals or letters only where the source prints
    /// it.
    pub(super) fn total_in(
        &self,
        run: &TextRun,
        page: usize,
        end: usize,
        format: NumFormat,
    ) -> Option<(usize, usize, &'static str, NumFormat)> {
        let text = run.text.as_str();
        let (from, to) = match run.counted {
            Counted {
                total: Some((c, d)),
                ..
            } if c >= end => (c, d),
            Counted {
                page: Some((_, d)),
                total: None,
            } if d > end => (end, d),
            Counted { page: None, .. } => (end, text.len()),
            _ => return None,
        };
        let range = &text[from..to];
        let stands = |n: usize, format: NumFormat| match format {
            NumFormat::Decimal => {
                first_decimal(range).filter(|&(a, b)| range[a..b].parse() == Ok(n))
            }
            _ if run.counted == Counted::default() => None,
            _ => {
                let shown = word_number(n as u64, format)?;
                let i = tokens(range, &shown, char::is_alphanumeric).next()?;
                Some((i, i + shown.len()))
            }
        };
        let section = self.groups.iter().find(|g| g.contains(&page))?.len();
        [format, NumFormat::Decimal].into_iter().find_map(|format| {
            let ((a, b), field) = stands(self.doc.pages.len(), format)
                .map(|at| (at, "NUMPAGES"))
                .or_else(|| stands(section, format).map(|at| (at, "SECTIONPAGES")))?;
            Some((from + a, from + b, field, format))
        })
    }
}

/// The switch that sets a field's number in `format`, whatever its section
/// counts pages in.
pub(super) fn format_switch(format: NumFormat) -> &'static str {
    match format {
        NumFormat::LowerRoman => " \\* roman",
        NumFormat::UpperRoman => " \\* ROMAN",
        NumFormat::LowerLetter => " \\* alphabetic",
        NumFormat::UpperLetter => " \\* ALPHABETIC",
        _ => " \\* Arabic",
    }
}

/// Where `number` stands in `text`: the first place it stands alone or
/// inside text that `numbered` holds as recurring around other numbers.
fn number_at(
    text: &str,
    number: &str,
    numbered: &HashSet<(String, String)>,
) -> Option<(usize, usize)> {
    tokens(text, number, char::is_alphanumeric)
        .map(|i| (i, i + number.len()))
        .find(|&(i, end)| {
            let (before, after) = (&text[..i], &text[end..]);
            (before.trim().is_empty() && after.trim().is_empty())
                || numbered.contains(&(before.to_string(), after.to_string()))
        })
}

/// The places a `chrome` hint holds, each with its page and whether it sits
/// at the foot, outside any other place.
fn chrome_places(doc: &LayoutDoc) -> Vec<(usize, NodeId, bool)> {
    let mut out = Vec::new();
    for n in 0..doc.nodes.len() {
        let NodeKind::Place {
            valign: Some(v), ..
        } = doc.nodes[n].kind
        else {
            continue;
        };
        let chrome = doc
            .ancestor(n, |k| matches!(k, NodeKind::Hint(BracketHint::Chrome)))
            .is_some();
        let nested = doc.nodes[n].parent.is_some_and(|p| {
            doc.ancestor(p, |k| matches!(k, NodeKind::Place { .. }))
                .is_some()
        });
        let page = doc.nodes[n].frames.first().map(|f| f.0);
        if let (true, false, Some(page)) = (chrome, nested, page) {
            out.push((page as usize, n, v == VAlign::Bottom));
        }
    }
    out
}

/// Where the body on `page` stops short of `band`: past its last line
/// above `band` by less than the next line would need, so that Word lays
/// out no line Typst moved past the floats at the foot.
fn body_end(doc: &LayoutDoc, page: usize, band: f64) -> Option<f64> {
    let mut last: Option<(f64, f64)> = None;
    for (n, node) in doc.nodes.iter().enumerate() {
        if node.lines.is_empty()
            || doc
                .ancestor(n, |k| {
                    matches!(
                        k,
                        NodeKind::Place { .. }
                            | NodeKind::Artifact { .. }
                            | NodeKind::Footnote
                            | NodeKind::Hint(BracketHint::Chrome)
                    )
                })
                .is_some()
        {
            continue;
        }
        let mut prev: Option<f64> = None;
        for line in node.lines.iter().filter(|l| l.page as usize == page) {
            if line.baseline < band && last.is_none_or(|(b, _)| line.baseline > b) {
                let pitch = prev.map_or(0.0, |p| line.baseline - p);
                last = Some((line.baseline, pitch));
            }
            prev = Some(line.baseline);
        }
    }
    let (baseline, pitch) = last?;
    let pitch = if pitch > 0.0 { pitch } else { 12.0 };
    Some(baseline + 0.6 * pitch)
}

/// The drawings of the backgrounds in `chrome` that no other page's
/// background draws and that sit within their page's margins.
fn page_own(doc: &LayoutDoc, chrome: &[[Vec<NodeId>; 2]]) -> HashSet<ItemRef> {
    let mut drawn: Vec<(ItemRef, String)> = Vec::new();
    for (p, [header, _]) in chrome.iter().enumerate() {
        let page = &doc.pages[p];
        let (top, bottom) = (
            page.setup.margins.top,
            page.size[1] - page.setup.margins.bottom,
        );
        for &n in header {
            if !matches!(
                doc.nodes[n].kind,
                NodeKind::Artifact {
                    kind: ArtifactKind::Background
                }
            ) {
                continue;
            }
            for m in doc.subtree(n) {
                for c in &doc.nodes[m].children {
                    let Child::Item(r) = c else { continue };
                    let (rect, key) = match &doc.item(*r).kind {
                        ItemKind::Shape(s) => (
                            s.rect,
                            format!("{:?}{:?}{:?}", s.geometry, s.fill, s.stroke),
                        ),
                        ItemKind::Image { rect, image, .. }
                        | ItemKind::Raster { rect, image, .. } => (*rect, format!("img{image}")),
                        _ => continue,
                    };
                    if rect.y0 >= top - 0.5 && rect.y1 <= bottom + 0.5 {
                        let at = [rect.x0, rect.y0, rect.x1, rect.y1].map(|v| (v * 10.0).round());
                        drawn.push((*r, format!("{key}@{at:?}")));
                    }
                }
            }
        }
    }
    if doc.pages.len() < 2 {
        return HashSet::new();
    }
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (_, key) in &drawn {
        *seen.entry(key).or_default() += 1;
    }
    drawn
        .iter()
        .filter(|(_, key)| seen[key.as_str()] == 1)
        .map(|(r, _)| *r)
        .collect()
}

/// The header or footer artifacts on `page`, then the `places` there.
fn chrome_on(
    doc: &LayoutDoc,
    places: &[(usize, NodeId, bool)],
    page: usize,
    footer: bool,
) -> Vec<NodeId> {
    doc.nodes[0]
        .children
        .iter()
        .filter_map(|c| match c {
            Child::Node(n) => match &doc.nodes[*n].kind {
                NodeKind::Artifact { kind }
                    if !matches!(
                        kind,
                        ArtifactKind::Other
                            | ArtifactKind::FootnoteSeparator
                            | ArtifactKind::LineNumber
                    ) =>
                {
                    let at = doc.nodes[*n].frames.first()?.0 as usize;
                    let low = matches!(kind, ArtifactKind::Footer | ArtifactKind::PageNumber);
                    (at == page && low == footer).then_some(*n)
                }
                _ => None,
            },
            Child::Item(_) => None,
        })
        .chain(
            places
                .iter()
                .filter(|c| c.0 == page && c.2 == footer)
                .map(|c| c.1),
        )
        .collect()
}

/// The header and the footer of a section that are set as paragraphs: how
/// far from the page's top edge the header starts, and from its bottom edge
/// the footer ends.
pub(super) type Reach = [Option<f64>; 2];

/// Chrome a header or footer part sets as paragraphs: its blocks down the
/// page, and where its first line box starts and its last one ends.
struct Lines {
    blocks: Vec<NodeId>,
    top: f64,
    bottom: f64,
}

impl<'a> Lower<'a> {
    /// The header and footer parts of the section of `pages`, and how far
    /// from the page's edges those set as paragraphs start.
    pub(super) fn chrome(
        &mut self,
        pages: &[usize],
        headers: &mut Vec<Blocks>,
        footers: &mut Vec<Blocks>,
    ) -> (HeaderRefs, HeaderRefs, bool, Reach) {
        let plan = self.pages;
        let mut title_page = false;
        let mut refs = [HeaderRefs::default(), HeaderRefs::default()];
        let mut reach = [None, None];
        for (part, footer) in [(0, false), (1, true)] {
            let of = |p: usize| plan.chrome_of(p, footer);
            let sig = |p: usize| plan.signature_of(p, footer);
            let floats: Vec<NodeId> = if footer && pages.first() == Some(&0) {
                std::mem::take(&mut self.footer_floats)
            } else {
                Vec::new()
            };
            let tint = |p: usize| plan.tint(p).filter(|_| !footer);
            if floats.is_empty() && pages.iter().all(|&p| of(p).is_empty() && tint(p).is_none()) {
                continue;
            }
            let first = pages[0];
            let second = pages.get(1).copied();
            let differs = !floats.is_empty() || second.is_some_and(|s| sig(first) != sig(s));
            let lines = |l: &Self, p: usize, floats: &[NodeId]| {
                (floats.is_empty() && tint(p).is_none())
                    .then(|| l.chrome_lines(of(p), p, footer))
                    .flatten()
            };
            let made = [
                lines(self, first, &floats),
                second.filter(|_| differs).and_then(|s| lines(self, s, &[])),
            ];
            let height = self.doc.pages[first].size[1];
            let edge = made
                .iter()
                .flatten()
                .map(|l| if footer { height - l.bottom } else { l.top })
                .reduce(f64::min);
            reach[part] = edge;
            let mut make = |l: &mut Self, p: usize, floats: &[NodeId], lines: Option<&Lines>| {
                let parts = if footer { &mut *footers } else { &mut *headers };
                let page = &l.doc.pages[p];
                let ctx = Ctx {
                    page_number: Some(p),
                    ..Ctx::default()
                };
                let blocks = match (lines, edge) {
                    (Some(lines), Some(edge)) => {
                        let start = if footer { lines.top } else { edge };
                        let after = if footer {
                            height - edge - lines.bottom
                        } else {
                            0.0
                        };
                        l.chrome_flow(lines, p, start, after)
                    }
                    _ => {
                        let mut drawings = Vec::new();
                        if let Some(fill) = tint(p) {
                            drawings.push(l.shape(&Shape {
                                rect: Rect {
                                    x0: 0.0,
                                    y0: 0.0,
                                    x1: page.size[0],
                                    y1: page.size[1],
                                },
                                geometry: Geometry::Rect,
                                fill: Some(fill),
                                stroke: None,
                                opacity: Opacity::default(),
                                backdrop: None,
                                sides: None,
                                edge: false,
                                dash: None,
                                gradient: None,
                            }));
                        }
                        for &n in of(p) {
                            drawings.extend(l.text_box(n, &ctx));
                        }
                        let mut line = 20;
                        if let Some(band) = floats
                            .iter()
                            .filter_map(|&f| l.doc.nodes[f].frames.first().map(|r| r.1.y0))
                            .reduce(f64::min)
                        {
                            let distance = edge.unwrap_or(
                                (page.setup.margins.bottom - page.setup.footer_descent - 1.0)
                                    .max(0.0),
                            );
                            let top = body_end(l.doc, p, band).map_or(band, |end| end.min(band));
                            line = tw((page.size[1] - distance - top).max(1.0));
                            for &f in floats {
                                drawings.extend(l.text_box(f, &Ctx::default()));
                            }
                        }
                        vec![Block::Paragraph(Paragraph {
                            content: vec![Inline::Run(Run {
                                props: RunProps::default(),
                                content: drawings.into_iter().map(RunContent::Drawing).collect(),
                            })],
                            ..spacer(line)
                        })]
                    }
                };
                for &q in pages {
                    if q != p && sig(q) == sig(p) {
                        for &n in of(q) {
                            l.consume_subtree(n);
                        }
                    }
                }
                parts.push(Blocks::from_blocks(blocks));
                parts.len() - 1
            };
            let [first_lines, second_lines] = &made;
            if differs {
                title_page = true;
                refs[part].first = Some(make(self, first, &floats, first_lines.as_ref()));
                refs[part].default = match second {
                    Some(second) => Some(make(self, second, &[], second_lines.as_ref())),
                    None => None,
                };
            } else {
                refs[part].default = Some(make(self, first, &[], first_lines.as_ref()));
            }
        }
        if title_page {
            for r in &mut refs {
                if r.default.is_some() && r.first.is_none() {
                    r.first = r.default;
                }
            }
        }
        let [h, f] = refs;
        (h, f, title_page, reach)
    }

    /// The chrome `nodes` hold on `page` as paragraphs, when a header or a
    /// footer of Word's can hold it so: nothing but lines of text within the
    /// side margins, each where its paragraph's alignment sets it between
    /// the edges of the block or pad around it, which are its indents, each
    /// paragraph under the one before, all of it inside the top
    /// margin, or the bottom one for a `footer`, where Word starts the body
    /// no lower for it. A header or footer of paragraphs is the
    /// one a reader of the file types in, and what a page number is in a
    /// file Word made.
    fn chrome_lines(&self, nodes: &[NodeId], page: usize, footer: bool) -> Option<Lines> {
        let doc = self.doc;
        let mut blocks = Vec::new();
        let mut open: Vec<NodeId> = nodes.iter().rev().copied().collect();
        while let Some(n) = open.pop() {
            match doc.nodes[n].kind {
                NodeKind::Artifact { .. }
                | NodeKind::Place { .. }
                | NodeKind::Hint(BracketHint::Chrome) => {
                    for c in doc.nodes[n].children.iter().rev() {
                        match c {
                            Child::Node(m) => open.push(*m),
                            Child::Item(r) if matches!(doc.item(*r).kind, ItemKind::Mark(_)) => {}
                            Child::Item(_) => return None,
                        }
                    }
                }
                _ => blocks.push(n),
            }
        }
        let mut pars: Vec<(usize, NodeId)> = Vec::new();
        for (i, &b) in blocks.iter().enumerate() {
            let mut lined = HashSet::new();
            let mut text = Vec::new();
            for m in doc.subtree(b) {
                let node = &doc.nodes[m];
                let plain = matches!(
                    node.kind,
                    NodeKind::Par { .. }
                        | NodeKind::InlineRun { .. }
                        | NodeKind::Align { .. }
                        | NodeKind::Pad { .. }
                        | NodeKind::PageNumber
                ) || matches!(node.kind, NodeKind::Block { .. })
                    || node.kind.is_inline();
                if !plain {
                    return None;
                }
                if !node.lines.is_empty() {
                    if node.lines.iter().any(|l| l.page as usize != page) {
                        return None;
                    }
                    lined.extend(node.lines.iter().flat_map(|l| l.items.iter().copied()));
                    pars.push((i, m));
                }
                for c in &node.children {
                    if let Child::Item(r) = c {
                        match doc.item(*r).kind {
                            ItemKind::Text(_) => text.push(*r),
                            ItemKind::Mark(_) => {}
                            _ => return None,
                        }
                    }
                }
            }
            if text.iter().any(|r| !lined.contains(r)) {
                return None;
            }
        }
        let first_line = |m: NodeId| doc.nodes[m].lines[0].baseline;
        let start = |i: usize| {
            pars.iter()
                .filter(|p| p.0 == i)
                .map(|p| first_line(p.1))
                .reduce(f64::min)
        };
        let mut order: Vec<usize> = (0..blocks.len()).collect();
        if order.iter().any(|&i| start(i).is_none()) {
            return None;
        }
        order.sort_by(|&a, &b| start(a).unwrap_or(0.0).total_cmp(&start(b).unwrap_or(0.0)));
        let p = &doc.pages[page];
        let m = p.setup.margins;
        let (left, right) = (m.left, p.size[0] - m.right);
        let mut ends: Option<(f64, f64)> = None;
        let mut top = 0.0;
        for &i in &order {
            for &(_, par) in pars.iter().filter(|p| p.0 == i) {
                let lines = &doc.nodes[par].lines;
                let pitch = self.strides.pitch(par, lines, self.par_style(par));
                let (lo, hi) = self.edges_around(par, true).unwrap_or((left, right));
                if lo < left - 0.5
                    || hi > right + 0.5
                    || lines.iter().any(|l| l.x0 < lo - 0.5 || l.x1 > hi + 0.5)
                {
                    return None;
                }
                let around = doc
                    .ancestor(par, |k| {
                        matches!(k, NodeKind::Align { .. } | NodeKind::Raw { .. })
                    })
                    .map(|a| match doc.nodes[a].kind {
                        NodeKind::Align { h } | NodeKind::Raw { align: h } => h,
                        _ => HAlign::Start,
                    });
                let ctx = Ctx {
                    align: around,
                    ..Ctx::default()
                };
                let set = match self.aligned(par, &ctx) {
                    HAlign::Start => true,
                    HAlign::Center => lines.iter().all(|l| (l.x0 + l.x1 - lo - hi).abs() < 1.0),
                    HAlign::End => lines.iter().all(|l| (hi - l.x1).abs() < 0.5),
                };
                if !set {
                    return None;
                }
                match ends {
                    Some((last, _)) if lines[0].baseline - last < pitch - 0.01 => return None,
                    Some(_) => {}
                    None => top = lines[0].baseline - 0.8 * pitch,
                }
                ends = Some((lines[lines.len() - 1].baseline, pitch));
            }
        }
        let (last, pitch) = ends?;
        let bottom = last + 0.2 * pitch;
        let fits = if footer {
            top >= p.size[1] - m.bottom && bottom <= p.size[1]
        } else {
            top >= 0.0 && bottom <= m.top
        };
        fits.then(|| Lines {
            blocks: order.into_iter().map(|i| blocks[i]).collect(),
            top,
            bottom,
        })
    }

    /// The paragraphs of `lines`, the first set down from `start` and the
    /// last with `after` under it.
    fn chrome_flow(&mut self, lines: &Lines, page: usize, start: f64, after: f64) -> Vec<Block> {
        let p = &self.doc.pages[page];
        let m = p.setup.margins;
        let ctx = Ctx {
            left: m.left,
            width: p.size[0] - m.left - m.right,
            page_number: Some(page),
            ..Ctx::default()
        };
        self.boxed += 1;
        self.lined = true;
        let mut entries = Vec::new();
        for &b in &lines.blocks {
            entries.extend(self.node(b, &ctx));
        }
        self.lined = false;
        self.boxed -= 1;
        let (mut blocks, drawings, _) =
            space::nested(entries, Some((page as u32, start)), None, 0.0);
        if !drawings.is_empty() {
            let held = Inline::Run(Run {
                props: RunProps::default(),
                content: drawings
                    .into_iter()
                    .map(|(_, d)| RunContent::Drawing(d))
                    .collect(),
            });
            match blocks.first_mut() {
                Some(Block::Paragraph(first)) => first.content.insert(0, held),
                _ => blocks.insert(
                    0,
                    Block::Paragraph(Paragraph {
                        content: vec![held],
                        ..spacer(20)
                    }),
                ),
            }
        }
        let after = tw(after);
        if after > 0
            && let Some(Block::Paragraph(last)) = blocks.last_mut()
        {
            last.props
                .spacing
                .get_or_insert_with(Default::default)
                .after = Some(after);
        }
        blocks
    }
}
