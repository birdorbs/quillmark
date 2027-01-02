//! The face a widget draws its value in. A value Windows-1252 spells is set in
//! the base-14 face its `/DA` names, which no PDF embeds. Any other is set whole
//! in an embedded face with the same advances, so a letter the base-14 encoding
//! has no code for still draws.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Chunk, Name, Rect, Ref, Str};
use subsetter::GlyphRemapper;
use unicode_normalization::UnicodeNormalization;

use crate::FormFont;
use crate::error::PdfError;
use crate::reader::UpdatedObject;
use crate::writer::{alloc_id, pdf_escape, to_ref, winansi_byte};

/// What a value is drawn in, and so how its characters are measured and
/// spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Face {
    /// The base-14 face, in WinAnsi.
    Standard(FormFont),
    /// Its embedded stand-in, by glyph id.
    Embedded(FormFont),
}

impl Face {
    /// The face `text` is set in: the embedded one only where it draws a
    /// character WinAnsi cannot.
    pub(crate) fn of(font: FormFont, text: &str) -> Self {
        let embedded = Self::Embedded(font);
        if text
            .chars()
            .any(|c| winansi_byte(c).is_none() && embedded.draws(c))
        {
            embedded
        } else {
            Self::Standard(font)
        }
    }

    fn draws(self, c: char) -> bool {
        match self {
            Self::Standard(_) => winansi_byte(c).is_some(),
            Self::Embedded(font) => stand_in(font).face.glyph_index(c).is_some(),
        }
    }

    /// `text` as this face draws it: a gap for a tab or a line break inside a
    /// line, and `?` for a character it has no glyph for.
    pub(crate) fn drawn(self, text: &str) -> String {
        text.chars()
            .map(|c| match c {
                '\t' | '\n' | '\r' => ' ',
                c if self.draws(c) => c,
                _ => '?',
            })
            .collect()
    }

    fn advance(self, c: char) -> f32 {
        match self {
            Self::Standard(font) => {
                let byte = usize::from(winansi_byte(c).unwrap_or(b'?'));
                f32::from(match font {
                    FormFont::Courier => 600,
                    FormFont::Helvetica => HELVETICA[byte],
                    FormFont::Times => TIMES[byte],
                })
            }
            Self::Embedded(font) => {
                let stand_in = stand_in(font);
                stand_in.advance(stand_in.glyph(c))
            }
        }
    }

    /// The advance of `text` set at `size` points.
    pub(crate) fn width(self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.advance(c)).sum::<f32>() * size / 1000.0
    }
}

/// `value` with each letter and its accents as the one character a face has a
/// glyph for, where there is one: text copied from a Mac or a PDF often holds
/// them apart.
pub(crate) fn composed(value: &str) -> String {
    value.nfc().collect()
}

/// How many characters of `value` its baked appearance draws as `?`.
pub(crate) fn undrawable_chars(font: FormFont, value: &str) -> usize {
    let value = composed(value);
    let face = Face::of(font, &value);
    value
        .chars()
        .filter(|&c| !matches!(c, '\t' | '\n' | '\r') && !face.draws(c))
        .count()
}

/// The embedded counterpart of a base-14 face.
struct StandIn {
    name: &'static str,
    data: &'static [u8],
    face: ttf_parser::Face<'static>,
}

fn stand_in(font: FormFont) -> &'static StandIn {
    static ARIMO: LazyLock<StandIn> =
        LazyLock::new(|| StandIn::new("Arimo", include_bytes!("fonts/Arimo-Regular.ttf")));
    static TINOS: LazyLock<StandIn> =
        LazyLock::new(|| StandIn::new("Tinos", include_bytes!("fonts/Tinos-Regular.ttf")));
    static COUSINE: LazyLock<StandIn> =
        LazyLock::new(|| StandIn::new("Cousine", include_bytes!("fonts/Cousine-Regular.ttf")));
    match font {
        FormFont::Helvetica => &ARIMO,
        FormFont::Times => &TINOS,
        FormFont::Courier => &COUSINE,
    }
}

impl StandIn {
    fn new(name: &'static str, data: &'static [u8]) -> Self {
        let face = ttf_parser::Face::parse(data, 0).expect("a face built into the crate parses");
        Self { name, data, face }
    }

    fn glyph(&self, c: char) -> u16 {
        self.face.glyph_index(c).map_or(0, |glyph| glyph.0)
    }

    fn advance(&self, glyph: u16) -> f32 {
        let units = self.face.glyph_hor_advance(ttf_parser::GlyphId(glyph));
        self.scaled(units.unwrap_or(0))
    }

    /// Font units as thousandths of an em.
    fn scaled(&self, units: impl Into<f32>) -> f32 {
        units.into() * 1000.0 / f32::from(self.face.units_per_em())
    }
}

/// The embedded faces one stamp draws with, each holding only the glyphs its
/// values show.
#[derive(Default)]
pub(crate) struct Subsets(Vec<Subset>);

struct Subset {
    font: FormFont,
    /// Its composite font's object id, once an appearance names it.
    id: Option<u32>,
    glyphs: GlyphRemapper,
    /// The character each written glyph stands for, so its text can be copied
    /// and searched.
    text: BTreeMap<u16, char>,
}

impl Subsets {
    /// The `/Resources` name an appearance selects `face` by.
    pub(crate) fn resource_name(face: Face) -> &'static str {
        match face {
            Face::Standard(font) => font.resource_name(),
            Face::Embedded(font) => stand_in(font).name,
        }
    }

    /// Append `line` to `out` as the string operand `face` reads, taking what
    /// an embedded face needs into its subset.
    pub(crate) fn push_string(&mut self, out: &mut Vec<u8>, face: Face, line: &str) {
        match face {
            Face::Standard(_) => {
                let bytes: Vec<u8> = line
                    .chars()
                    .map(|c| winansi_byte(c).unwrap_or(b'?'))
                    .collect();
                out.push(b'(');
                pdf_escape(out, &bytes);
                out.push(b')');
            }
            Face::Embedded(font) => {
                let subset = self.subset(font);
                out.push(b'<');
                for c in line.chars() {
                    let glyph = subset.glyphs.remap(stand_in(font).glyph(c));
                    subset.text.entry(glyph).or_insert(c);
                    out.extend_from_slice(format!("{glyph:04X}").as_bytes());
                }
                out.push(b'>');
            }
        }
    }

    fn subset(&mut self, font: FormFont) -> &mut Subset {
        let at = self.0.iter().position(|subset| subset.font == font);
        let at = at.unwrap_or_else(|| {
            self.0.push(Subset {
                font,
                id: None,
                glyphs: GlyphRemapper::new(),
                text: BTreeMap::new(),
            });
            self.0.len() - 1
        });
        &mut self.0[at]
    }

    /// The id of the composite font `font`'s embedded face is written under.
    pub(crate) fn font_id(&mut self, font: FormFont, next_id: &mut u32) -> Result<u32, PdfError> {
        let subset = self.subset(font);
        match subset.id {
            Some(id) => Ok(id),
            None => Ok(*subset.id.insert(alloc_id(next_id)?)),
        }
    }

    /// The objects of every font [`font_id`](Self::font_id) has named.
    pub(crate) fn objects(&self, next_id: &mut u32) -> Result<Vec<UpdatedObject>, PdfError> {
        let mut objects = Vec::new();
        for subset in &self.0 {
            if let Some(id) = subset.id {
                objects.extend(subset.objects(id, next_id)?);
            }
        }
        Ok(objects)
    }
}

impl Subset {
    /// A composite font reading two-byte glyph ids, its descendant, their
    /// descriptor, the font file and the map back to Unicode.
    fn objects(&self, id: u32, next_id: &mut u32) -> Result<[UpdatedObject; 5], PdfError> {
        let stand_in = stand_in(self.font);
        let face = &stand_in.face;
        let data = subsetter::subset(stand_in.data, 0, &self.glyphs)
            .expect("a face built into the crate subsets");
        let name = format!("{}+{}-Regular", self.tag(), stand_in.name);
        let name = Name(name.as_bytes());
        let identity = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };

        let mut ids = [id, 0, 0, 0, 0];
        for id in &mut ids[1..] {
            *id = alloc_id(next_id)?;
        }
        let [font_ref, cid_ref, descriptor_ref, file_ref, unicode_ref] = [
            to_ref(ids[0])?,
            to_ref(ids[1])?,
            to_ref(ids[2])?,
            to_ref(ids[3])?,
            to_ref(ids[4])?,
        ];

        let font = object(font_ref, |chunk, at| {
            chunk
                .type0_font(at)
                .base_font(name)
                .encoding_predefined(Name(b"Identity-H"))
                .descendant_font(cid_ref)
                .to_unicode(unicode_ref);
        });
        let cid = object(cid_ref, |chunk, at| {
            let mut cid = chunk.cid_font(at);
            cid.subtype(CidFontType::Type2)
                .base_font(name)
                .system_info(identity)
                .font_descriptor(descriptor_ref)
                .default_width(0.0)
                .cid_to_gid_map_predefined(Name(b"Identity"));
            let advances = self.glyphs.remapped_gids().map(|g| stand_in.advance(g));
            cid.widths().consecutive(0, advances);
        });
        let descriptor = object(descriptor_ref, |chunk, at| {
            let bbox = face.global_bounding_box();
            let kind = match self.font {
                FormFont::Helvetica => FontFlags::empty(),
                FormFont::Times => FontFlags::SERIF,
                FormFont::Courier => FontFlags::FIXED_PITCH,
            };
            chunk
                .font_descriptor(at)
                .name(name)
                // Symbolic: the subset holds no character map of its own.
                .flags(kind | FontFlags::SYMBOLIC)
                .bbox(Rect::new(
                    stand_in.scaled(bbox.x_min),
                    stand_in.scaled(bbox.y_min),
                    stand_in.scaled(bbox.x_max),
                    stand_in.scaled(bbox.y_max),
                ))
                .italic_angle(0.0)
                .ascent(stand_in.scaled(face.ascender()))
                .descent(stand_in.scaled(face.descender()))
                .cap_height(stand_in.scaled(face.capital_height().unwrap_or(face.ascender())))
                .stem_v(80.0)
                .font_file2(file_ref);
        });
        let file = object(file_ref, |chunk, at| {
            chunk
                .stream(at, &data)
                .pair(Name(b"Length1"), data.len() as i32);
        });
        let mut cmap = UnicodeCmap::new(Name(b"Quillmark-UCS"), identity);
        for (&glyph, &c) in &self.text {
            cmap.pair(glyph, c);
        }
        let cmap = cmap.finish();
        let unicode = object(unicode_ref, |chunk, at| {
            chunk.cmap(at, cmap.as_slice());
        });

        let mut objects = [font, cid, descriptor, file, unicode].into_iter();
        Ok(ids.map(|id| {
            let bytes = objects.next().expect("one object per id");
            UpdatedObject::new(id, bytes)
        }))
    }

    /// The six capitals a subset's name opens with, told by the characters it
    /// holds: two subsets of one face in a merged PDF are two fonts.
    fn tag(&self) -> String {
        let mut hash = self
            .text
            .values()
            .fold(0xcbf2_9ce4_8422_2325u64, |hash, &c| {
                (hash ^ u64::from(u32::from(c))).wrapping_mul(0x0100_0000_01b3)
            });
        (0..6)
            .map(|_| {
                let letter = b'A' + (hash % 26) as u8;
                hash /= 26;
                char::from(letter)
            })
            .collect()
    }
}

fn object(id: Ref, write: impl FnOnce(&mut Chunk, Ref)) -> Vec<u8> {
    let mut chunk = Chunk::new();
    write(&mut chunk, id);
    chunk.as_bytes().to_vec()
}

const HELVETICA: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
    0, 556, 0, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, 0, 222, 222,
    333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 0, 500, 667, 278, 333, 556, 556, 556, 556,
    260, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 584, 333, 333, 333, 556, 537, 278, 333,
    333, 365, 556, 834, 834, 834, 611, 667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667,
    278, 278, 278, 278, 722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667,
    611, 556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278, 556, 556,
    556, 556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500,
];

const TIMES: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    250, 333, 408, 500, 500, 833, 778, 180, 333, 333, 500, 564, 250, 333, 250, 278, 500, 500, 500,
    500, 500, 500, 500, 500, 500, 500, 278, 278, 564, 564, 564, 444, 921, 722, 667, 667, 722, 611,
    556, 722, 722, 333, 389, 722, 611, 889, 722, 722, 556, 722, 667, 556, 611, 722, 722, 944, 722,
    722, 611, 333, 278, 333, 469, 500, 333, 444, 500, 444, 500, 444, 333, 500, 500, 278, 278, 500,
    278, 778, 500, 500, 500, 500, 333, 389, 278, 500, 500, 722, 500, 500, 444, 480, 200, 480, 541,
    0, 500, 0, 333, 500, 444, 1000, 500, 500, 333, 1000, 556, 333, 889, 0, 611, 0, 0, 333, 333,
    444, 444, 350, 500, 1000, 333, 980, 389, 333, 722, 0, 444, 722, 250, 333, 500, 500, 500, 500,
    200, 500, 333, 760, 276, 500, 564, 333, 760, 333, 400, 564, 300, 300, 333, 500, 453, 250, 333,
    300, 310, 500, 750, 750, 750, 444, 722, 722, 722, 722, 722, 722, 889, 667, 611, 611, 611, 611,
    333, 333, 333, 333, 722, 722, 722, 722, 722, 722, 722, 564, 722, 722, 722, 722, 722, 722, 556,
    500, 444, 444, 444, 444, 444, 444, 667, 444, 444, 444, 444, 444, 278, 278, 278, 278, 500, 500,
    500, 500, 500, 500, 500, 564, 500, 500, 500, 500, 500, 500, 500, 500,
];

#[cfg(test)]
mod tests {
    use super::*;

    const FONTS: [FormFont; 3] = [FormFont::Helvetica, FormFont::Times, FormFont::Courier];

    #[test]
    fn an_embedded_face_draws_all_a_standard_one_does_and_letters_across_europe() {
        let winansi = (0u32..0x2200)
            .filter_map(char::from_u32)
            .filter(|&c| winansi_byte(c).is_some() && !c.is_control());
        let names = "Łukasz Nguyễn Şahin Đặng Őry Čapek Țîrlea Παπαδόπουλος Шевченко".chars();
        for c in winansi.chain(names) {
            for font in FONTS {
                assert!(Face::Embedded(font).draws(c), "{font:?} has no {c:?}");
            }
        }
    }

    #[test]
    fn an_embedded_face_advances_as_its_standard_one() {
        let text = "Led an 8-member team, Señor Müller (DSN 555-0100) & Žofie.";
        for font in FONTS {
            let [standard, embedded] =
                [Face::Standard(font), Face::Embedded(font)].map(|face| face.width(text, 10.0));
            assert!(
                (standard - embedded).abs() < 0.5,
                "{font:?}: {standard} {embedded}"
            );
        }
    }

    #[test]
    fn a_value_leaves_the_standard_face_only_for_a_letter_the_embedded_one_draws() {
        let of = |text| Face::of(FormFont::Times, text);
        assert_eq!(of("Señor — €5"), Face::Standard(FormFont::Times));
        assert_eq!(of("日本"), Face::Standard(FormFont::Times));
        assert_eq!(of("Łukasz 日"), Face::Embedded(FormFont::Times));
        assert_eq!(of("Łukasz 日").drawn("Ł\t日😀"), "Ł ??");
        assert_eq!(of("a").drawn("a\u{1}\tb\u{7F}"), "a? b?");
        assert_eq!(undrawable_chars(FormFont::Times, "Łu\n日😀"), 2);
        assert_eq!(undrawable_chars(FormFont::Times, "Nguye\u{302}\u{303}n"), 0);
    }
}
