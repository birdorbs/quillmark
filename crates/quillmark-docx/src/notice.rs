//! What a Word export carries less of: one code per kind of loss, with its
//! message, and the tally the reader and lowering add to.

use std::collections::{BTreeMap, BTreeSet};

use crate::layout::Notice;

/// A kind of notice. Two kinds can share a diagnostic code and differ in
/// their message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Code {
    HintUnknown,
    HintUnclosed,
    BulletReplaced,
    NumbersPrinted,
    MarginsAssumed,
    Rasterized,
    PictureFailed,
    EquationText,
    LinkInternal,
    SpacingDropped,
    TocFrozen,
    LabelMismatch,
    PageNumberFrozen,
    LinkScript,
    UnstructuredText,
    GridUntabbed,
    ColumnsFlattened,
    DirectionDropped,
    HintMisused,
    FontNotEmbedded,
    ShapeDropped,
    InkDropped,
    ProbesDisabled,
    FormFieldDeclined,
    FootnoteNested,
    FootnoteBoxed,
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
            Code::FootnoteNested | Code::FootnoteBoxed => "docx::footnote_frozen",
        }
    }

    /// What a reader of the notice can do about it, where there is something.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            Code::ProbesDisabled => Some(
                "A `linebreak(justify: true)` does this, since the line break probe cannot keep \
                 its `justify`.",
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
            Code::ProbesDisabled => "the layout probes the Word export adds moved the \
                                     document's ink, so the Word file is read without them and \
                                     carries less structure"
                .into(),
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
