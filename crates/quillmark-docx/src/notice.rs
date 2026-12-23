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
    /// `docx::spacing_dropped`: a fractional `v` spacing, such as `v(1fr)`, is left out, so what follows it takes the space between its paragraphs.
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
    /// `docx::probes_disabled`: the probes the export adds moved the document's ink, so the Word file is read without the ones around blocks, without all but the page's, or without any, as the message says, and carries less structure. A `linebreak(justify: true)` does this.
    ProbesDisabled,
    /// `docx::form_field_declined`: a form or signature field of the document's PDF is left out. [`export`](crate::from_typst::export) never raises it; a caller that writes such fields does.
    FormFieldDeclined,
    /// `docx::footnote_frozen`: a footnote is marked in another footnote, so its mark is its number as printed text.
    FootnoteNested,
    /// `docx::footnote_frozen`: a footnote is marked in a header, footer or placed object, so its mark is its number as printed text.
    FootnoteBoxed,
    /// `docx::footnote_frozen`: a footnote's mark is not one Word would count for it, so it stays as printed text and Word numbers the other notes past it.
    FootnoteMarked,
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
                "A `linebreak(justify: true)` does this, since the line break probe cannot keep \
                 its `justify`, as does a `pad` or `columns` alone in a box or \
                 cell taller than what it holds, since it takes that height only where no probe \
                 is beside it.",
            ),
            Code::FontNotEmbedded => Some(
                "The Word file carries a face set from a TrueType `.ttf` file whose licence \
                 allows embedding, so put such a file of the family before any other copy of it, \
                 or name a Word font for it with a `font` hint.",
            ),
            _ => None,
        }
    }

    /// The message for `n` occurrences on `pages`, from 1, about `name` for a
    /// kind that names what it is about.
    pub fn message(self, name: &str, n: usize, pages: &[u32]) -> String {
        let on = on_pages(pages);
        match self {
            Code::HintUnknown => {
                format!("the hint {name:?} is not one the Word export knows, so it is ignored")
            }
            Code::HintUnclosed => {
                "a hint bracket is still open where its element ends, so it closes there".into()
            }
            Code::BulletReplaced => {
                "a list's marker is not text, so its items carry a bullet".into()
            }
            Code::NumbersPrinted => "a numbered list's numbering is not a pattern Word can count, \
                                     so its numbers are kept as printed"
                .into(),
            Code::MarginsAssumed => {
                format!("{n} page(s) carry no page probe, so their margins are taken as 1 in")
            }
            Code::Rasterized => format!(
                "{n} equation(s), curve(s), gradient(s), vector image(s), or rotated, mirrored or \
                 clipped group(s) are carried as pictures"
            ),
            Code::PictureFailed => format!(
                "{n} rotated, clipped or drawn group(s) on the page could not be carried as \
                 pictures, so their ink is read as it is laid out, unrotated and unclipped"
            ),
            Code::EquationText => format!(
                "{n} equation(s) with no Office Math form that Typst sets across lines or pages \
                 are carried as their glyphs' text, not as pictures"
            ),
            Code::LinkInternal => {
                format!("{n} link(s) to a place in the document are carried as plain text")
            }
            Code::SpacingDropped => format!(
                "{n} fractional spacing(s){on}, such as `v(1fr)`, are left out, so what they \
                 push to the bottom of a page or cell follows the text before it"
            ),
            Code::TocFrozen => format!(
                "{n} table(s) of contents print page numbers Word's PAGE field cannot, so they \
                 are locked against an update"
            ),
            Code::LabelMismatch => format!(
                "{n} paragraph number(s) are not the number Word would count and print, so they \
                 stay as printed text"
            ),
            Code::PageNumberFrozen => format!(
                "{n} page(s) print their own number in a header or footer, but not as a pattern \
                 the export can tell is the page number or as a number Word can count, so it \
                 stays as printed text"
            ),
            Code::LinkScript => format!(
                "{n} link(s) to a target other than an http, https, mailto or tel URL or a \
                 relative one are carried as plain text"
            ),
            Code::UnstructuredText => format!(
                "{n} line(s) of text that no element tags are set as a paragraph each, as printed"
            ),
            Code::GridUntabbed => format!(
                "{n} grid(s) marked as tabbed lines wrap a cell before the last or hold a table, \
                 so they stay tables"
            ),
            Code::ColumnsFlattened => {
                format!(
                    "{n} block(s) set in columns inside a cell, placed content, a note, a list \
                     or a page in columns are written as one column"
                )
            }
            Code::DirectionDropped => format!(
                "{n} paragraph(s) run right to left in a list or a table, whose indents and \
                 columns the Word file lays out left to right"
            ),
            Code::HintMisused => format!(
                "{n} hint(s) mark what they cannot apply to: a label outside any list, tabbed \
                 around no grid, or chrome around no place, so the export ignores them"
            ),
            Code::FontNotEmbedded => format!(
                "the Word file names the font {name} without embedding it, so Word substitutes \
                 another where it is not installed"
            ),
            Code::ShapeDropped => format!(
                "{n} drawn line(s) or box(es){on} that no table or decoration explains are left \
                 out of the Word file"
            ),
            Code::InkDropped => {
                format!("{n} piece(s) of text or image{on} are left out of the Word file")
            }
            Code::ProbesDisabled => format!(
                "the layout probes the Word export adds moved the document's ink, so the Word \
                 file is read without {name} and carries less structure"
            ),
            Code::FormFieldDeclined => format!(
                "{n} form or signature field(s){on}, which the PDF carries as widgets, have no \
                 Word counterpart and are left out"
            ),
            Code::FootnoteNested => format!(
                "{n} footnote(s) marked inside another footnote keep their number as printed \
                 text, and their text follows the note that holds the mark"
            ),
            Code::FootnoteBoxed => format!(
                "{n} footnote(s) marked in a header, footer or placed object keep their number \
                 as printed text, and the text Typst sets for them ends their section"
            ),
            Code::FootnoteMarked => format!(
                "{n} footnote(s) keep their mark as printed text, since Word would count another \
                 for them"
            ),
        }
    }
}

/// ` on page 2` or ` on pages 1, 3`, or nothing for no page.
fn on_pages(pages: &[u32]) -> String {
    let list = pages
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    match pages.len() {
        0 => String::new(),
        1 => format!(" on page {list}"),
        _ => format!(" on pages {list}"),
    }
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
