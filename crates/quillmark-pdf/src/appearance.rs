//! The `/AP` `/N` appearance a stamped widget carries: Form XObjects drawing the
//! field's value, which every viewer and rasterizer shows until someone edits
//! the box. A value widget draws one stream; a checkbox draws one per state.
//!
//! Drawing commits to a [`Face`] and a concrete size: [`FieldSpec::font_size`],
//! or an auto-size that shrinks to fit. A multiline value is broken into lines
//! that fit the box's width, and each line sits where [`TextAlign`] puts it. A
//! viewer that edits the box rebuilds the stream from `/V`, `/DA` and `/Q`.

use pdf_writer::{Chunk, Finish, Name, Rect};

use crate::error::PdfError;
use crate::face::{Face, Subsets, composed};
use crate::reader::UpdatedObject;
use crate::stamp::CHECK_GLYPH;
use crate::writer::to_ref;
use crate::{CHECK_FONT_RESOURCE, FieldSpec, FieldType, TextAlign};
use quillmark_core::widget::TextFit;

const MIN_SIZE: f32 = 4.0;
const MAX_SIZE: f32 = 12.0;

/// How far an auto-sized multiline value steps down at a time to fit its box.
const SIZE_STEP: f32 = 0.5;

/// Inset, in points, of value text from the field box's left edge.
const TEXT_INSET: f32 = 2.0;

/// The clear space, in points, a value leaves at each side of its box, and a
/// paragraph under its last line, for Preview to show all of it.
const PREVIEW_INSET: f32 = 4.0;

/// The smallest size, in points, a paragraph shrinks to for a long word to stay
/// whole in Preview. Past it the word is one, such as a web address, that only
/// breaks.
const PREVIEW_WORD_SIZE: f32 = 6.0;

/// Inset, in points, between the box's top edge and the first baseline.
const TEXT_TOP_INSET: f32 = 1.0;

/// How much of a line's size sits above its baseline, as a viewer reckons it
/// when it centres a one-line value in its box.
const ONE_LINE_RISE: f32 = 0.65;

/// How far a face's descenders reach below the baseline, as a fraction of its
/// size: the deepest of the three, Times'.
const DESCENT: f32 = 0.217;

/// Line height = point size × this.
const LINE_SPACING: f32 = 1.2;

/// The [`CHECK_GLYPH`]'s advance width, and how far above its baseline the
/// middle of its ink sits, as fractions of its point size: ZapfDingbats' own
/// metrics, `WX 846` and `B 36 -14 810 705`.
const CHECK_GLYPH_ADVANCE: f32 = 0.846;
const CHECK_GLYPH_MIDDLE: f32 = 0.3455;

/// The size a widget's value text is drawn at: its own when it carries one,
/// else the `0 Tf` auto-size a synthesizing viewer would pick for the box.
fn text_size(spec: &FieldSpec, h: f32) -> f32 {
    explicit_size(spec).unwrap_or_else(|| (h * 0.65).clamp(MIN_SIZE, MAX_SIZE))
}

fn explicit_size(spec: &FieldSpec) -> Option<f32> {
    spec.font_size.filter(|s| s.is_finite() && *s > 0.0)
}

/// A one-line value's size: an auto-sized one shrinks until its widest line
/// fits `room`, as a viewer's `0 Tf` does, down to [`MIN_SIZE`].
fn one_line_size(spec: &FieldSpec, face: Face, lines: &[String], room: f32, h: f32) -> f32 {
    let size = text_size(spec, h);
    if explicit_size(spec).is_some() {
        return size;
    }
    let widest = lines
        .iter()
        .map(|line| face.width(line, 1.0))
        .fold(0.0, f32::max);
    if widest * size <= room {
        size
    } else {
        ((room / widest * 100.0).floor() / 100.0).max(MIN_SIZE)
    }
}

/// A multiline value broken into lines that fit `room`. An auto-sized one
/// steps down from [`text_size`] until its lines fit the box's height too, down
/// to [`MIN_SIZE`], where what still overflows is cut off at the bottom.
fn wrapped(spec: &FieldSpec, face: Face, value: &str, room: f32, h: f32) -> (f32, Vec<String>) {
    let mut size = text_size(spec, h);
    if explicit_size(spec).is_some() {
        return (size, wrap(face, value, room, size));
    }
    loop {
        let lines = wrap(face, value, room, size);
        if lines_height(size, lines.len()) <= h || size <= MIN_SIZE {
            return (size, lines);
        }
        size = (size - SIZE_STEP).max(MIN_SIZE);
    }
}

/// From the box's top edge to the foot of the last line's descenders.
fn lines_height(size: f32, lines: usize) -> f32 {
    TEXT_TOP_INSET + size * (1.0 + (lines.max(1) - 1) as f32 * LINE_SPACING + DESCENT)
}

/// Whether the baked appearance cuts off some of `spec`'s value: a line wider
/// than the box, or wrapped lines taller than it, at the size it draws them,
/// which an auto-sized value reaches only at its smallest, 4 pt.
pub(crate) fn overflows(spec: &FieldSpec) -> bool {
    spec.value
        .as_deref()
        .and_then(|value| layout(spec, value))
        .is_some_and(|layout| layout.overflows)
}

/// The size the baked appearance shrinks an auto-sized value to for it to fit
/// its box. `None` where the value is set at the size the box gives any, or at
/// the widget's own, or draws no text.
pub(crate) fn fitted(spec: &FieldSpec) -> Option<f32> {
    let [_, y0, _, y1] = spec.rect;
    let layout = layout(spec, spec.value.as_deref()?)?;
    Some(layout.size).filter(|size| *size < text_size(spec, y1 - y0))
}

/// The size a text value's `/DA` names where the value nearly fills its box.
/// Preview on a Mac draws a box itself, whatever its appearance, and at an
/// auto-size it sets too large and drops the words past the edge. It rounds a
/// size to a whole number, so the size is one. `None` where the value leaves
/// [`PREVIEW_INSET`] clear: a one-line value at the size it is drawn at, a
/// paragraph at the size it shrinks from.
pub(crate) fn tight_size(spec: &FieldSpec) -> Option<f32> {
    let FieldType::Text { multiline } = spec.field_type else {
        return None;
    };
    let value = composed(spec.value.as_deref()?);
    let layout = layout(spec, &value)?;
    let [x0, y0, x1, y1] = spec.rect;
    let room = (x1 - x0 - 2.0 * PREVIEW_INSET).max(0.0);
    let widest = |texts: &mut dyn Iterator<Item = &str>| {
        texts
            .map(|text| layout.face.width(text, 1.0))
            .fold(0.0, f32::max)
    };
    let line = widest(&mut layout.lines.iter().map(|(_, line)| line.as_str()));
    let word = widest(&mut value.split_whitespace().flat_map(hyphen_pieces));
    let held = if word * PREVIEW_WORD_SIZE <= room {
        word
    } else {
        0.0
    };
    let fits = |size: f32| {
        if !multiline {
            return line * size <= room;
        }
        let lines = wrap(layout.face, &value, room, size).len();
        held * size <= room && (lines == 1 || lines_height(size, lines) + PREVIEW_INSET <= y1 - y0)
    };
    let auto = if multiline {
        text_size(spec, y1 - y0)
    } else {
        layout.size
    };
    if fits(auto.ceil()) {
        return None;
    }
    let mut size = layout.size.floor();
    while size > MIN_SIZE && !fits(size) {
        size -= 1.0;
    }
    Some(size.max(MIN_SIZE))
}

/// How the baked appearance would set `text` in `spec`'s box, whatever value
/// the spec holds: what a surface typing over the box draws to match what
/// will rest there. `None` for a widget that draws no text and for a box with
/// no area.
pub fn fit(spec: &FieldSpec, text: &str) -> Option<TextFit> {
    let layout = layout(spec, text)?;
    Some(TextFit {
        size: layout.size,
        x: layout
            .lines
            .iter()
            .map(|(x, _)| *x)
            .reduce(f32::min)
            .unwrap_or(TEXT_INSET),
        baseline: layout.y,
        leading: layout.size * LINE_SPACING,
        lines: layout.lines.into_iter().map(|(_, line)| line).collect(),
        overflows: layout.overflows,
    })
}

/// Where a text or choice widget sets a string: the one layout the drawn
/// stream, the overflow warning and [`fit`] all read.
struct Layout {
    face: Face,
    size: f32,
    /// The first line's baseline in appearance space.
    y: f32,
    /// Each line as the face draws it, and its left edge.
    lines: Vec<(f32, String)>,
    overflows: bool,
}

fn layout(spec: &FieldSpec, value: &str) -> Option<Layout> {
    let [x0, y0, x1, y1] = spec.rect;
    let (w, h) = (x1 - x0, y1 - y0);
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let room = w - 2.0 * TEXT_INSET;
    let value = &composed(value);
    let face = Face::of(spec.font, value);
    let one_line = |lines: Vec<String>| {
        let size = one_line_size(spec, face, &lines, room, h);
        let y = if lines.len() == 1 {
            one_line_baseline(h, size)
        } else {
            h - size - TEXT_TOP_INSET
        };
        let overflows = lines.iter().any(|line| face.width(line, size) > room)
            || (lines.len() > 1 && lines_height(size, lines.len()) > h);
        (size, y, lines, overflows)
    };
    let (size, y, lines, overflows) = match &spec.field_type {
        FieldType::Text { multiline: true } => {
            let (size, lines) = wrapped(spec, face, value, room, h);
            let overflows = lines_height(size, lines.len()) > h;
            (size, h - size - TEXT_TOP_INSET, lines, overflows)
        }
        FieldType::Text { multiline: false } => {
            one_line(value.lines().map(|line| face.drawn(line)).collect())
        }
        FieldType::Choice { .. } => {
            let (size, _, lines, overflows) = one_line(vec![face.drawn(value)]);
            (size, one_line_baseline(h, size), lines, overflows)
        }
        FieldType::Checkbox | FieldType::Radio { .. } | FieldType::Signature => return None,
    };
    // A line past the box keeps its start, where the box cuts off its end.
    let left = |line: &str| {
        let slack = (room - face.width(line, size)).max(0.0);
        TEXT_INSET
            + match spec.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => slack * 0.5,
                TextAlign::Right => slack,
            }
    };
    Some(Layout {
        face,
        size,
        y,
        lines: lines.into_iter().map(|line| (left(&line), line)).collect(),
        overflows,
    })
}

/// `value` broken where a line would pass `room` at `size`: at a space or a tab,
/// after a hyphen inside a word, and inside a piece wider than `room` on its
/// own. A newline always breaks, and a space a break falls on is not drawn.
///
/// The hyphen break is a browser's: a surface typing over the box in the same
/// face wraps with the browser's line breaker, and the value must rest on the
/// lines it was typed on.
fn wrap(face: Face, value: &str, room: f32, size: f32) -> Vec<String> {
    let space = face.width(" ", size);
    let mut lines = Vec::new();
    for paragraph in value.lines() {
        let mut line = String::new();
        let mut line_width = 0.0;
        let mut first = true;
        for word in paragraph.split([' ', '\t']) {
            let word = face.drawn(word);
            for (j, piece) in hyphen_pieces(&word).enumerate() {
                let glue = if j == 0 && !first { space } else { 0.0 };
                let piece_width = face.width(piece, size);
                if first || line_width + glue + piece_width <= room {
                    if glue > 0.0 {
                        line.push(' ');
                    }
                    line.push_str(piece);
                    line_width += glue + piece_width;
                } else {
                    lines.push(std::mem::replace(&mut line, piece.to_string()));
                    line_width = piece_width;
                }
                first = false;
                while line_width > room {
                    let mut head = 0.0;
                    let cut = line.char_indices().find(|&(at, c)| {
                        let next = head + face.width(c.encode_utf8(&mut [0; 4]), size);
                        if at > 0 && next > room {
                            return true;
                        }
                        head = next;
                        false
                    });
                    let Some((cut, _)) = cut else { break };
                    let tail = line.split_off(cut);
                    lines.push(std::mem::replace(&mut line, tail));
                    line_width -= head;
                }
            }
        }
        lines.push(line);
    }
    lines
}

/// `word` cut after each hyphen a line may end on: one with a letter or digit
/// before it and no digit after it, so `well-known` breaks and `555-0100` and
/// `-5` do not. An en or em dash ends a line wherever it stands.
fn hyphen_pieces(word: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    let mut cuts: Vec<&str> = Vec::new();
    let (mut before, mut last) = (None::<char>, None::<char>);
    for (at, c) in word.char_indices() {
        let after_dash = matches!(last, Some('\u{2013}' | '\u{2014}'));
        let after_hyphen =
            last == Some('-') && before.is_some_and(char::is_alphanumeric) && !c.is_ascii_digit();
        if after_dash || after_hyphen {
            cuts.push(&word[start..at]);
            start = at;
        }
        (before, last) = (last, Some(c));
    }
    cuts.push(&word[start..]);
    cuts.into_iter()
}

fn one_line_baseline(h: f32, size: f32) -> f32 {
    (h - size * ONE_LINE_RISE) * 0.5
}

/// Larger than [`text_size`]: the check glyph reads a touch small.
fn check_size(h: f32) -> f32 {
    (h * 0.75).clamp(MIN_SIZE, MAX_SIZE)
}

/// What a widget's `/AP` `/N` holds.
pub(crate) enum Normal {
    /// The one stream a text or choice widget draws its value in, and the
    /// face it selects.
    Value(Appearance, Face),
    /// A box's two states, drawn whatever its value, so a filler renaming
    /// `/AS` has a state to show (ISO 32000-1 §12.7.4.2.3).
    States { on: Appearance, off: Appearance },
}

/// One appearance stream: the name of the face it selects, if any, the field box's
/// extent, and the stream itself in appearance space — the field box with its
/// lower-left corner at the origin.
pub(crate) struct Appearance {
    resource: Option<&'static str>,
    bbox: [f32; 2],
    content: Vec<u8>,
}

/// The appearance `spec` draws, or `None` when it draws nothing: a blank field,
/// a signature, or a box with no area to draw in. An embedded face's glyphs join
/// `subsets`.
pub(crate) fn of(spec: &FieldSpec, subsets: &mut Subsets) -> Option<Normal> {
    let [x0, y0, x1, y1] = spec.rect;
    let (w, h) = (x1 - x0, y1 - y0);
    if !(w > 0.0 && h > 0.0) {
        return None;
    }

    match &spec.field_type {
        FieldType::Signature => return None,
        FieldType::Checkbox | FieldType::Radio { .. } => return Some(check_states([w, h])),
        FieldType::Text { .. } | FieldType::Choice { .. } => {}
    }
    let layout = layout(spec, spec.value.as_deref()?)?;
    if layout.lines.is_empty() {
        return None;
    }
    let resource = Subsets::resource_name(layout.face);
    let lines: Vec<(f32, Vec<u8>)> = layout
        .lines
        .iter()
        .map(|(x, line)| {
            let mut string = Vec::new();
            subsets.push_string(&mut string, layout.face, line);
            (*x, string)
        })
        .collect();
    let appearance = Appearance {
        resource: Some(resource),
        bbox: [w, h],
        content: marked(&show_lines(resource, layout.size, layout.y, &lines)),
    };
    Some(Normal::Value(appearance, layout.face))
}

/// On shows the check glyph centred in the box. Off draws nothing: the
/// background owns the box's border and fill, so the mark is all on draws.
fn check_states(bbox: [f32; 2]) -> Normal {
    let [w, h] = bbox;
    let size = check_size(h);
    let x = (w - size * CHECK_GLYPH_ADVANCE) * 0.5;
    let y = h * 0.5 - size * CHECK_GLYPH_MIDDLE;
    Normal::States {
        on: Appearance {
            resource: Some(CHECK_FONT_RESOURCE),
            bbox,
            content: show_lines(
                CHECK_FONT_RESOURCE,
                size,
                y,
                &[(x, [b"(", CHECK_GLYPH, b")"].concat())],
            ),
        },
        off: Appearance {
            resource: None,
            bbox,
            content: Vec::new(),
        },
    }
}

impl Appearance {
    /// This appearance as one indirect Form XObject, over a `/BBox` the size of
    /// the field box and a `/Resources` binding the one face it selects, as
    /// `font_id`: a form resolves names in its own dictionary, not the page's,
    /// and the `/BBox` clips an over-long value off the neighbouring content.
    pub(crate) fn object(&self, id: u32, font_id: u32) -> Result<UpdatedObject, PdfError> {
        let [w, h] = self.bbox;
        let mut chunk = Chunk::new();
        {
            let mut form = chunk.form_xobject(to_ref(id)?, &self.content);
            form.bbox(Rect::new(0.0, 0.0, w, h));
            if let Some(resource) = self.resource {
                form.resources()
                    .fonts()
                    .pair(Name(resource.as_bytes()), to_ref(font_id)?);
            }
            form.finish();
        }
        Ok(UpdatedObject::new(id, chunk.as_bytes().to_vec()))
    }
}

/// `content` as a field's variable text: the `/Tx` marked content a viewer
/// replaces when the value changes (ISO 32000-1 §12.7.3.3). Acrobat does not
/// show a text box whose stream leaves it out.
fn marked(content: &[u8]) -> Vec<u8> {
    [b"/Tx BMC\nq\n", content, b"Q\nEMC\n"].concat()
}

/// `lines` shown downward from the baseline `y` in `resource` at `size`, each a
/// left edge and a string operand.
fn show_lines(resource: &str, size: f32, y: f32, lines: &[(f32, Vec<u8>)]) -> Vec<u8> {
    let mut out = format!("BT\n/{resource} ").into_bytes();
    push_f32(&mut out, size);
    out.extend_from_slice(b" Tf\n0 g\n");
    let mut from = 0.0;
    for (i, (x, string)) in lines.iter().enumerate() {
        push_f32(&mut out, x - from);
        out.push(b' ');
        push_f32(&mut out, if i == 0 { y } else { -size * LINE_SPACING });
        out.extend_from_slice(b" Td\n");
        from = *x;
        out.extend_from_slice(string);
        out.extend_from_slice(b" Tj\n");
    }
    out.extend_from_slice(b"ET\n");
    out
}

/// Append `v` as a compact `%.2f` float, stripping trailing zeros and dot.
fn push_f32(out: &mut Vec<u8>, v: f32) {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    out.extend_from_slice(s.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CHECKBOX_ON_STATE, FormFont};

    const HELVETICA: Face = Face::Standard(FormFont::Helvetica);

    fn text(value: Option<&str>) -> FieldSpec {
        let mut spec = FieldSpec::new(
            "FullName".into(),
            0,
            [72.0, 700.0, 300.0, 720.0],
            FieldType::Text { multiline: false },
        );
        spec.value = value.map(str::to_string);
        spec
    }

    fn checkbox() -> FieldSpec {
        let mut spec = FieldSpec::new(
            "Agree".into(),
            0,
            [72.0, 660.0, 90.0, 678.0],
            FieldType::Checkbox,
        );
        spec.value = Some(CHECKBOX_ON_STATE.to_string());
        spec
    }

    fn value(spec: &FieldSpec) -> Appearance {
        match of(spec, &mut Subsets::default()) {
            Some(Normal::Value(ap, _)) => ap,
            _ => panic!("{} draws no value stream", spec.name),
        }
    }

    fn content(spec: &FieldSpec) -> String {
        String::from_utf8_lossy(&value(spec).content).into_owned()
    }

    #[test]
    fn a_box_with_no_area_draws_nothing_rather_than_dividing_by_it() {
        // hayro maps the `/BBox` onto the `/Rect` by their ratio, so a zero side
        // would reach the raster as a non-finite transform.
        for rect in [
            [72.0, 700.0, 72.0, 720.0],
            [72.0, 700.0, 300.0, 700.0],
            [300.0, 700.0, 72.0, 720.0],
        ] {
            for mut spec in [text(Some("Dwight Space")), checkbox()] {
                spec.rect = rect;
                assert!(of(&spec, &mut Subsets::default()).is_none(), "{rect:?}");
            }
        }
    }

    /// The `(..) Tj` lines a stream shows, unescaped, and the size it sets.
    fn shown(spec: &FieldSpec) -> (f32, Vec<String>) {
        let drawn = content(spec);
        let size = drawn
            .split_once(" Tf")
            .and_then(|(head, _)| head.rsplit(' ').next())
            .and_then(|s| s.parse().ok())
            .expect("a stream sets its size");
        let lines = drawn
            .lines()
            .filter_map(|l| l.strip_prefix('(')?.strip_suffix(") Tj"))
            .map(|l| l.replace("\\(", "(").replace("\\)", ")"))
            .collect();
        (size, lines)
    }

    fn paragraph(spec: &mut FieldSpec, value: &str, rect: [f32; 4]) {
        spec.field_type = FieldType::Text { multiline: true };
        spec.value = Some(value.into());
        spec.rect = rect;
    }

    #[test]
    fn a_multiline_value_breaks_into_lines_that_fit_its_box() {
        let value = "Led an 8-member team that rebuilt the base network core, restoring \
                     service to 2,100 users in six hours and saving the contract support.\n\
                     Second statement.";
        for font in [FormFont::Helvetica, FormFont::Times, FormFont::Courier] {
            let mut spec = text(None);
            spec.font = font;
            paragraph(&mut spec, value, [20.0, 25.0, 300.0, 640.0]);
            let (size, lines) = shown(&spec);
            assert_eq!(size, 12.0, "{font:?}: a tall box keeps the auto-size");
            assert!(lines.len() > 2, "{font:?}: {lines:?}");
            for line in &lines {
                assert!(
                    Face::Standard(font).width(line, size) <= 280.0 - 2.0 * TEXT_INSET,
                    "{font:?}: {line:?} is wider than the box"
                );
            }
            assert_eq!(
                lines.last().unwrap(),
                "Second statement.",
                "a newline breaks"
            );
            assert_eq!(
                lines[..lines.len() - 1].join(" "),
                value.lines().next().unwrap(),
                "{font:?}: every word is drawn once, in order"
            );
        }
    }

    #[test]
    fn fit_sets_any_text_as_the_stream_would_draw_it() {
        let mut spec = text(Some("held"));
        spec.font_size = Some(12.0);
        let room = HELVETICA.width("aaaa well-", 12.0) + 2.0 * TEXT_INSET + 1.0;
        paragraph(
            &mut spec,
            "aaaa well-known \u{674e}",
            [0.0, 0.0, room, 400.0],
        );
        let (size, lines) = shown(&spec);
        let typed = spec.value.take().unwrap();
        spec.value = Some("held".into());
        let fit = fit(&spec, &typed).expect("a text box sets text");
        assert_eq!(fit.size, size);
        assert_eq!(fit.lines, lines);
        assert_eq!(fit.lines.last().map(String::as_str), Some("known ?"));
        assert_eq!(fit.leading, size * LINE_SPACING);
        assert!(!fit.overflows);
        assert!(super::fit(&checkbox(), "x").is_none());
    }

    #[test]
    fn only_a_value_tight_in_its_box_has_a_size_of_its_own() {
        let mut spec = text(Some("r1 WRITTEN"));
        spec.rect = [0.0, 0.0, 200.0, 14.0];
        assert_eq!(tight_size(&spec), None, "room to spare");
        spec.rect[2] = 44.9;
        let size = tight_size(&spec).expect("a tight box");
        assert!(HELVETICA.width("r1 WRITTEN", size) <= 44.9 - 2.0 * PREVIEW_INSET);
        assert!(size < shown(&spec).0);

        let address = format!("https://example.org/{}", "a".repeat(80));
        for (value, [w, h], tight) in [
            ("INSPECTION REQUIREMENT", [54.5, 21.9], true),
            ("6. ORGN WC ASSIGNED", [112.2, 25.8], true),
            ("CORRECTIVE ACTION", [112.8, 21.9], true),
            ("2. REGISTRATION/SERIAL NO.", [177.6, 23.4], true),
            ("Block 8", [120.0, 23.4], false),
            ("Block 8", [120.0, 14.0], false),
            ("Two short\nlines", [285.8, 70.6], false),
            (address.as_str(), [285.8, 70.6], false),
        ] {
            paragraph(&mut spec, value, [0.0, 0.0, w, h]);
            assert_eq!(tight_size(&spec).is_some(), tight, "{value}");
        }
    }

    #[test]
    fn each_line_sits_where_its_justification_puts_it() {
        let mut spec = text(None);
        paragraph(&mut spec, "Pam\nCreed Bratton", [0.0, 0.0, 200.0, 60.0]);
        let edges = |spec: &FieldSpec| -> Vec<[f32; 2]> {
            let layout = layout(spec, spec.value.as_deref().unwrap()).unwrap();
            let lines = layout.lines.iter();
            lines
                .map(|(x, line)| [*x, 200.0 - x - layout.face.width(line, layout.size)])
                .collect()
        };
        for [left, _] in edges(&spec) {
            assert_eq!(left, TEXT_INSET);
        }
        spec.align = TextAlign::Center;
        for [left, right] in edges(&spec) {
            assert!((left - right).abs() < 0.01, "{left} {right}");
        }
        spec.align = TextAlign::Right;
        for [_, right] in edges(&spec) {
            assert!((right - TEXT_INSET).abs() < 0.01, "{right}");
        }
        spec.value = Some("W".repeat(200));
        spec.font_size = Some(12.0);
        spec.field_type = FieldType::Text { multiline: false };
        assert_eq!(
            edges(&spec)[0][0],
            TEXT_INSET,
            "a cut-off line keeps its start"
        );
    }

    #[test]
    fn a_word_wider_than_its_box_breaks_inside_itself() {
        let mut spec = text(None);
        paragraph(&mut spec, &"W".repeat(40), [0.0, 0.0, 100.0, 400.0]);
        let (size, lines) = shown(&spec);
        assert!(lines.len() > 1, "{lines:?}");
        assert_eq!(lines.concat(), "W".repeat(40));
        assert!(lines.iter().all(|l| HELVETICA.width(l, size) <= 96.0));
    }

    #[test]
    fn an_auto_sized_multiline_value_shrinks_until_its_lines_fit_the_box() {
        let mut spec = text(None);
        paragraph(
            &mut spec,
            &"one two three four five six ".repeat(6),
            [0.0, 0.0, 200.0, 60.0],
        );
        let (size, lines) = shown(&spec);
        assert!(size < 12.0, "{size}");
        assert!(
            TEXT_TOP_INSET + size * (1.0 + (lines.len() - 1) as f32 * LINE_SPACING + 0.21) <= 60.0,
            "{} lines at {size}pt overflow the box, the last one's descenders counted",
            lines.len()
        );

        spec.font_size = Some(12.0);
        assert_eq!(shown(&spec).0, 12.0, "an explicit size is never shrunk");
    }

    #[test]
    fn an_auto_sized_line_shrinks_to_its_box_width_and_an_explicit_one_does_not() {
        let value = "Lt Col Casey B. Sample, DSN 555-0100, Comm (555) 555-0100";
        let mut spec = text(Some(value));
        spec.rect = [0.0, 0.0, 150.0, 20.0];
        let (size, lines) = shown(&spec);
        assert_eq!(lines, [value]);
        assert!(size < 12.0, "{size}");
        assert!(HELVETICA.width(value, size) <= 146.0);

        spec.font_size = Some(10.0);
        assert_eq!(shown(&spec).0, 10.0);
    }

    #[test]
    fn a_value_overflows_only_where_the_smallest_size_cannot_fit_it() {
        let mut line = text(Some("Pam"));
        line.rect = [0.0, 0.0, 150.0, 20.0];
        assert!(!overflows(&line));
        line.value = Some("Sample ".repeat(6));
        assert!(!overflows(&line), "a long line shrinks to fit");
        line.value = Some("Sample ".repeat(30));
        assert!(overflows(&line), "past 4pt it runs off the box");
        line.value = Some("Sample ".repeat(6));
        line.font_size = Some(12.0);
        assert!(overflows(&line), "a widget's own size does not shrink");
        line.value = Some("Pam\nJim".into());
        assert!(overflows(&line), "a second line falls under the box");

        let mut box_ = text(None);
        paragraph(
            &mut box_,
            &"Sample text. ".repeat(40),
            [0.0, 0.0, 200.0, 60.0],
        );
        assert!(!overflows(&box_), "a paragraph shrinks until its lines fit");
        paragraph(
            &mut box_,
            &"Sample text. ".repeat(400),
            [0.0, 0.0, 200.0, 60.0],
        );
        assert!(overflows(&box_), "past 4pt its last lines are cut off");
    }

    #[test]
    fn an_auto_sized_value_reports_the_size_it_shrinks_to() {
        let mut line = text(Some("Pam"));
        line.rect = [0.0, 0.0, 150.0, 20.0];
        assert_eq!(fitted(&line), None, "a short line does not shrink");
        line.rect[3] = 9.0;
        assert_eq!(fitted(&line), None, "nor in a box that is itself short");
        line.rect[3] = 20.0;
        line.value = Some("Sample ".repeat(30));
        assert_eq!(
            fitted(&line),
            Some(MIN_SIZE),
            "a cut-off line is at its smallest"
        );
        line.font_size = Some(12.0);
        assert_eq!(fitted(&line), None, "a widget's own size does not shrink");

        let mut box_ = text(None);
        paragraph(
            &mut box_,
            &"Sample text. ".repeat(40),
            [0.0, 0.0, 200.0, 60.0],
        );
        let size = fitted(&box_).expect("an auto-sized paragraph");
        assert!(
            size > MIN_SIZE && size < MAX_SIZE,
            "a paragraph shrinks to {size}pt to fit"
        );
    }

    #[test]
    fn a_value_that_closes_the_literal_string_is_escaped() {
        assert!(content(&text(Some("a(b)c\\d"))).contains("(a\\(b\\)c\\\\d) Tj"));
    }
}
