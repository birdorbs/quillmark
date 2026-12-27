//! What a Word export carries less of: one code per kind of loss, with its
//! message, and the tally the reader and lowering add to.

use std::collections::{BTreeMap, BTreeSet};

/// One thing the Word file carries less of than the document it was exported
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Notice {
    /// The diagnostic code, a [`Code`]'s `docx::` string.
    pub code: String,
    /// The notice in a sentence.
    pub message: String,
    /// What a reader of the notice can do about it, where there is something.
    pub hint: Option<String>,
    /// How many of what the notice is about the export found.
    pub count: usize,
    /// The pages, from 1 and ascending, that hold what the notice is about,
    /// or empty where the notice is not about ink on a page.
    pub pages: Vec<u32>,
}

/// A kind of notice. Two kinds can share a diagnostic code and differ in
/// their message. A notice says the Word file carries less than the document
/// shows, never that Word lays it out differently, which is expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Code {
    /// `docx::hint_unknown`: a hint names a kind the export does not know, so it is ignored.
    HintUnknown,
    /// `docx::hint_unclosed`: a hint bracket is still open where its element ends, so it closes there.
    HintUnclosed,
    /// `docx::list_marker_replaced`: a list's marker is not text, so its items carry a bullet.
    BulletReplaced,
    /// `docx::list_marker_replaced`: a list's numbering is not a pattern Word can count, so its numbers are kept as printed.
    NumbersPrinted,
    /// `docx::margins_assumed`: a page carries no page probe, so its margins are taken as 1 in.
    MarginsAssumed,
    /// `docx::rasterized`: content Word has no construct for is carried as a picture of its ink: an equation that holds content other than math, a dashed or rotated curve, a gradient or pattern paint, an image that is neither PNG nor JPEG, or a rotated, skewed, mirrored or clipped group.
    Rasterized,
    /// `docx::picture_failed`: a group that needs to be carried as a picture could not be drawn as one, so its ink is read as it is laid out, unrotated and unclipped.
    PictureFailed,
    /// `docx::equation_text`: an equation that wraps across lines keeps its glyphs as text.
    EquationText,
    /// `docx::link_internal`: a link goes to a place the Word file has no bookmark for, such as a bare page position, so its text is kept without the link.
    LinkInternal,
    /// `docx::spacing_dropped`: a fractional `v` spacing, such as `v(1fr)`, is left out, so what follows it takes the space between its paragraphs, or the fixed spacing beside it where that is more.
    SpacingDropped,
    /// `docx::toc_frozen`: a table of contents prints page numbers with a prefix Word's `PAGE` field cannot print, so its field is locked against an update.
    TocFrozen,
    /// `docx::label_mismatch`: a paragraph number a `label` hint marks is not the number Word would count and print, so it stays as printed text.
    LabelMismatch,
    /// `docx::page_number_frozen`: a header or footer prints its page's number where no `PAGE` field can be written for it, so it stays as printed text.
    PageNumberFrozen,
    /// `docx::link_script`: a link's target names a scheme other than `http`, `https`, `mailto` and `tel`, so its text is kept without the link.
    LinkScript,
    /// `docx::unstructured_text`: text that no element tags is set as one paragraph per printed line.
    UnstructuredText,
    /// `docx::hint_unchecked`: a `tabbed` hint is around a grid the frames contradict, such as one whose cell before the last wraps, so it is not taken.
    GridUntabbed,
    /// `docx::columns_flattened`: a `columns` block in a table cell, placed content, a footnote or a list, or on a page already set in columns, is written as one column.
    ColumnsFlattened,
    /// `docx::direction_dropped`: a paragraph runs right to left in a list or a table, whose indents and columns the Word file measures from the left.
    DirectionDropped,
    /// `docx::hint_unchecked`: a hint marks what it cannot apply to, as a `label` outside any `list` does, so it is not taken.
    HintMisused,
    /// `docx::font_not_embedded`: a font with no metric-compatible Word face and no `font` hint is named without being embedded, so Word substitutes another where it is not installed.
    FontNotEmbedded,
    /// `docx::shape_dropped`: a drawn line or box that no table border, text decoration or footnote rule explains is left out.
    ShapeDropped,
    /// `docx::ink_dropped`: text or an image that no paragraph, table, text box or picture holds is left out.
    InkDropped,
    /// `docx::probes_disabled`: the probes the export adds moved the document's ink, so the Word file is read without the ones around blocks, without all but the page's, or without any, and carries less structure. A `linebreak(justify: true)` does this.
    ProbesDisabled,
    /// `docx::form_field_declined`: a form or signature field of the document's PDF is left out. [`export`](crate::from_typst::export) never raises it; a caller that writes such fields does.
    FormFieldDeclined,
    /// `docx::footnote_frozen`: a footnote is marked in another footnote, so its mark is its number as printed text.
    FootnoteNested,
    /// `docx::footnote_frozen`: a footnote is marked in a header, footer or placed object, so its mark is its number as printed text.
    FootnoteBoxed,
    /// `docx::footnote_frozen`: a footnote's mark is not one Word would count for it, so it stays as printed text and Word numbers the other notes past it.
    FootnoteMarked,
    /// `docx::font_weight_flattened`: a font is drawn in more weights than the two Word holds of it, so some are shown as another.
    FontWeightFlattened,
}

impl Code {
    /// The diagnostic code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Code::HintUnknown => "docx::hint_unknown",
            Code::HintUnclosed => "docx::hint_unclosed",
            Code::BulletReplaced | Code::NumbersPrinted => "docx::list_marker_replaced",
            Code::MarginsAssumed => "docx::margins_assumed",
            Code::Rasterized => "docx::rasterized",
            Code::PictureFailed => "docx::picture_failed",
            Code::EquationText => "docx::equation_text",
            Code::LinkInternal => "docx::link_internal",
            Code::SpacingDropped => "docx::spacing_dropped",
            Code::TocFrozen => "docx::toc_frozen",
            Code::LabelMismatch => "docx::label_mismatch",
            Code::PageNumberFrozen => "docx::page_number_frozen",
            Code::LinkScript => "docx::link_script",
            Code::UnstructuredText => "docx::unstructured_text",
            Code::GridUntabbed | Code::HintMisused => "docx::hint_unchecked",
            Code::ColumnsFlattened => "docx::columns_flattened",
            Code::DirectionDropped => "docx::direction_dropped",
            Code::FontNotEmbedded => "docx::font_not_embedded",
            Code::FontWeightFlattened => "docx::font_weight_flattened",
            Code::ShapeDropped => "docx::shape_dropped",
            Code::InkDropped => "docx::ink_dropped",
            Code::ProbesDisabled => "docx::probes_disabled",
            Code::FormFieldDeclined => "docx::form_field_declined",
            Code::FootnoteNested | Code::FootnoteBoxed | Code::FootnoteMarked => {
                "docx::footnote_frozen"
            }
        }
    }

    /// What a reader of the notice can do about it, where there is something.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Code::ProbesDisabled => Some(
                "A `linebreak(justify: true)` does this, as does a `pad` or `columns` alone in a \
                 box or cell taller than what it holds.",
            ),
            Code::FontNotEmbedded => Some(
                "To embed it, supply a TrueType (.ttf) copy whose licence allows embedding, or \
                 name a Word font for it with a `font` hint.",
            ),
            Code::HintMisused => Some(
                "A `label` goes inside a `list`, `tabbed` around a grid, and `chrome` around \
                 placed content.",
            ),
            _ => None,
        }
    }

    /// The message for `n` occurrences on `pages`, from 1, about `name` for a
    /// kind that names what it is about.
    pub fn message(self, name: &str, n: usize, pages: &[u32]) -> String {
        let on = on_pages(pages);
        let one = n == 1;
        let pick = |single: &'static str, many: &'static str| if one { single } else { many };
        match self {
            Code::HintUnknown => format!("`{name}` is not a hint, so it is ignored."),
            Code::HintUnclosed => {
                "A hint is still open where its element ends, so it ends there.".into()
            }
            Code::BulletReplaced => "A list's marker is not text, so Word shows a bullet.".into(),
            Code::NumbersPrinted => {
                "Word cannot count a list's numbering, so its numbers are fixed text.".into()
            }
            Code::MarginsAssumed => format!(
                "Margins could not be read on {n} {}; 1 inch is used.",
                pick("page", "pages")
            ),
            Code::Rasterized if name.ends_with("image") => format!(
                "{n} {name}{} redrawn as {}.",
                pick(" was", "s were"),
                pick("a picture", "pictures")
            ),
            Code::Rasterized => format!(
                "{n} {name}{} became {}.",
                pick("", "s"),
                pick("a picture", "pictures")
            ),
            Code::PictureFailed => format!(
                "{n} {name}{} could not be drawn as {}, so Word shows {}.",
                pick("", "s"),
                pick("a picture", "pictures"),
                match (name, one) {
                    ("equation", true) => "its characters as text",
                    ("equation", false) => "their characters as text",
                    (_, true) => "it upright and uncut",
                    (_, false) => "them upright and uncut",
                }
            ),
            Code::EquationText => format!(
                "{n} {} plain text in Word.",
                pick(
                    "equation that breaks across lines is",
                    "equations that break across lines are"
                )
            ),
            Code::LinkInternal => format!(
                "{n} {} plain text in Word.",
                pick(
                    "link to a place in the document is",
                    "links to places in the document are"
                )
            ),
            Code::SpacingDropped => format!(
                "{}`v(1fr)` has no Word equivalent, so what it pushed down moves up.",
                match pages {
                    [] => String::new(),
                    [page] => format!("Page {page}: "),
                    _ => format!("Pages {}: ", listed(pages)),
                }
            ),
            Code::TocFrozen => format!(
                "Word cannot count the page numbers in {n} {} of contents, so they do not update.",
                pick("table", "tables")
            ),
            Code::LabelMismatch => format!(
                "{n} {} fixed text.",
                pick(
                    "paragraph number is not the one Word would count, so it is",
                    "paragraph numbers are not the ones Word would count, so they are"
                )
            ),
            Code::PageNumberFrozen => format!(
                "Word cannot count the page number on {n} {}, so it is fixed text there.",
                pick("page", "pages")
            ),
            Code::LinkScript => format!(
                "{n} {} plain text in Word: only http, https, mailto, tel and relative links are \
                 kept.",
                pick("link is", "links are")
            ),
            Code::UnstructuredText => format!(
                "{n} {} in Word.",
                pick(
                    "line of text has no structure, so it is its own paragraph",
                    "lines of text have no structure, so each is its own paragraph"
                )
            ),
            Code::GridUntabbed => format!(
                "{n} {}.",
                pick(
                    "grid with a `tabbed` hint wraps a cell or holds a table, so it stays a table",
                    "grids with a `tabbed` hint wrap a cell or hold a table, so they stay tables"
                )
            ),
            Code::ColumnsFlattened => format!(
                "{n} {} one column.",
                pick(
                    "`columns` block sits where Word has no columns, so it is",
                    "`columns` blocks sit where Word has no columns, so each is"
                )
            ),
            Code::DirectionDropped => format!(
                "{n} right-to-left {} laid out from the left in Word.",
                pick(
                    "paragraph in a list or table is",
                    "paragraphs in lists or tables are"
                )
            ),
            Code::HintMisused => format!(
                "{n} {} ignored.",
                pick(
                    "hint is around nothing it applies to, so it is",
                    "hints are around nothing they apply to, so they are"
                )
            ),
            Code::FontNotEmbedded => {
                format!("{name} is not in the Word file. A computer without it shows another font.")
            }
            Code::FontWeightFlattened => format!("Word shows {name}."),
            Code::ShapeDropped => format!(
                "{n} {}{on} {} missing from the Word file.",
                pick("line or box", "lines or boxes"),
                pick("is", "are")
            ),
            Code::InkDropped => format!(
                "{n} {} of text or image{on} {} missing from the Word file.",
                pick("piece", "pieces"),
                pick("is", "are")
            ),
            Code::ProbesDisabled => "This document's layout could not be measured fully, so the \
                                     Word file has less structure."
                .into(),
            Code::FormFieldDeclined => format!(
                "{n} form or signature {}{on} {} missing from the Word file.",
                pick("field", "fields"),
                pick("is", "are")
            ),
            Code::FootnoteNested => format!(
                "{n} {}.",
                pick(
                    "footnote inside another footnote has a fixed number, and its text follows \
                     that note's",
                    "footnotes inside other footnotes have fixed numbers, and their text follows \
                     those notes'"
                )
            ),
            Code::FootnoteBoxed => format!(
                "{n} {}.",
                pick(
                    "footnote in a header, footer or placed content has a fixed number, and its \
                     text ends the section",
                    "footnotes in headers, footers or placed content have fixed numbers, and \
                     their text ends the section"
                )
            ),
            Code::FootnoteMarked => format!(
                "{n} footnote {} fixed text.",
                pick(
                    "mark is not the one Word would count, so it is",
                    "marks are not the ones Word would count, so they are"
                )
            ),
        }
    }
}

/// `1, 3` for `pages`.
fn listed(pages: &[u32]) -> String {
    let pages: Vec<String> = pages.iter().map(u32::to_string).collect();
    pages.join(", ")
}

/// ` on page 2` or ` on pages 1, 3`, or nothing for no page.
fn on_pages(pages: &[u32]) -> String {
    match pages {
        [] => String::new(),
        [page] => format!(" on page {page}"),
        _ => format!(" on pages {}", listed(pages)),
    }
}

/// The usual name of an OpenType weight, or its number.
fn weight_name(weight: u16) -> String {
    match weight {
        100 => "thin".into(),
        200 => "extra light".into(),
        300 => "light".into(),
        400 => "regular".into(),
        500 => "medium".into(),
        600 => "semibold".into(),
        700 => "bold".into(),
        800 => "extra bold".into(),
        900 => "black".into(),
        other => other.to_string(),
    }
}

/// What [`Code::FontWeightFlattened`] is about: each weight Word shows of
/// `family`, with the others it shows as it.
pub(crate) fn flattened(family: &str, shown: &BTreeMap<u16, BTreeSet<u16>>) -> String {
    let parts: Vec<String> = shown
        .iter()
        .map(|(&shown, weights)| {
            let names: Vec<String> = weights.iter().map(|&w| weight_name(w)).collect();
            let noun = if names.len() == 1 {
                "weight"
            } else {
                "weights"
            };
            let list = match names.split_last() {
                Some((last, head)) if !head.is_empty() => {
                    format!("{} and {last}", head.join(", "))
                }
                _ => names.concat(),
            };
            format!("{list} {noun} as {}", weight_name(shown))
        })
        .collect();
    format!("{family}'s {}", parts.join(" and its "))
}

/// The notices of one export. A raised notice is reported once, in the
/// order notices are first raised; a counted one is reported with its count
/// and the pages it was counted on, in the order of [`Code`] and then of what
/// it names, after every raised one.
#[doc(hidden)]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    raised: Vec<(Code, String)>,
    counted: BTreeMap<(Code, String), (usize, BTreeSet<u32>)>,
}

impl Tally {
    pub fn raise(&mut self, code: Code, name: &str) {
        if !self.raised.iter().any(|(c, n)| *c == code && n == name) {
            self.raised.push((code, name.to_string()));
        }
    }

    /// Adds `n` to the count of `code` about `name`; a count of none is not
    /// reported.
    pub fn count(&mut self, code: Code, name: &str, n: usize) {
        if n > 0 {
            self.counted.entry((code, name.to_string())).or_default().0 += n;
        }
    }

    /// Adds one to the count of `code` about `name`, on `page`, from 0.
    pub fn count_on(&mut self, code: Code, name: &str, page: u32) {
        let entry = self.counted.entry((code, name.to_string())).or_default();
        entry.0 += 1;
        entry.1.insert(page + 1);
    }

    pub fn notices(&self) -> Vec<Notice> {
        let raised = self
            .raised
            .iter()
            .map(|(code, name)| (*code, name, 1, Vec::new()));
        let counted = self.counted.iter().map(|((code, name), (n, pages))| {
            (*code, name, *n, pages.iter().copied().collect::<Vec<u32>>())
        });
        raised
            .chain(counted)
            .map(|(code, name, count, pages)| Notice {
                code: code.as_str().into(),
                message: code.message(name, count, &pages),
                hint: code.hint().map(str::to_string),
                count,
                pages,
            })
            .collect()
    }
}
