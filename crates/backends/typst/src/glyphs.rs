//! Laid-out text no loaded font covers. Typst's shaper draws such a
//! character as a `.notdef` box and reports nothing.

use std::collections::{BTreeMap, BTreeSet};

use quillmark_core::error::{Diagnostic, Severity};
use typst::layout::{Frame, FrameItem};
use typst::text::{FontBook, is_default_ignorable};
use typst_layout::PagedDocument;

use crate::world::QuillWorld;

const CODE: &str = "typst::missing_glyph";

/// The message names at most this many characters; the rest are counted.
const NAMED: usize = 8;

/// The characters drawn as `.notdef`, by the path of the field that prints
/// them, `None` for the plate's own text.
type Boxed = BTreeMap<Option<String>, BTreeSet<char>>;

/// One `typst::missing_glyph` for the plate's own text and one for each field,
/// naming in code-point order the characters the laid-out `document` draws as
/// `.notdef`.
pub(crate) fn missing(document: &PagedDocument, world: &QuillWorld) -> Vec<Diagnostic> {
    let mut boxed = Boxed::new();
    for page in document.pages() {
        collect(&page.frame, world, &mut boxed);
    }
    boxed
        .into_iter()
        .map(|(path, chars)| {
            let mut warning = warning(chars, world.font_book());
            warning.path = path;
            warning
        })
        .collect()
}

/// Typst sets a word its fonts do not cover whole in one fallback face, which
/// can box a letter another face has. Such a letter is named only where no
/// other is missing.
fn warning(boxed: BTreeSet<char>, book: &FontBook) -> Diagnostic {
    let uncovered: Vec<char> = boxed
        .iter()
        .copied()
        .filter(|&c| {
            book.select_fallback(None, Default::default(), &c.to_string())
                .is_none()
        })
        .collect();
    let (chars, message) = if uncovered.is_empty() {
        (
            boxed.into_iter().collect(),
            "no one font covers the words that hold",
        )
    } else {
        (uncovered, "no loaded font has a glyph for")
    };
    let mut named: Vec<String> = chars
        .iter()
        .take(NAMED)
        .map(|c| format!("`{c}` (U+{:04X})", u32::from(*c)))
        .collect();
    if chars.len() > NAMED {
        named.push(format!("{} more", chars.len() - NAMED));
    }
    Diagnostic::new(
        Severity::Warning,
        format!(
            "{message} {}; the page draws an empty box in its place",
            named.join(", ")
        ),
    )
    .with_code(CODE.to_string())
    .with_hint(
        "bundle a font that covers these characters under the quill's `assets/fonts/`".to_string(),
    )
}

fn collect(frame: &Frame, world: &QuillWorld, boxed: &mut Boxed) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => collect(&group.frame, world, boxed),
            FrameItem::Text(text) => {
                for glyph in text.glyphs.iter().filter(|g| g.id == 0) {
                    // A glyph's range is `u16` and saturates past 64 KiB into
                    // its item, where it can split a character.
                    let chars: Vec<char> = text
                        .text
                        .get(glyph.range())
                        .unwrap_or_default()
                        .chars()
                        .filter(|&c| {
                            !c.is_whitespace() && !c.is_control() && !is_default_ignorable(c)
                        })
                        .collect();
                    if !chars.is_empty() {
                        let path = world.field_at(glyph.span.0.into()).map(str::to_string);
                        boxed.entry(path).or_default().extend(chars);
                    }
                }
            }
            _ => {}
        }
    }
}
