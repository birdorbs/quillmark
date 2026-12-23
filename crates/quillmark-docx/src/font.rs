//! Embedding a face in the Word file: which faces may be embedded, the cut to
//! the characters the document shows, and the obfuscation ECMA-376 Part 1
//! §17.8.1 asks of an embedded font part.

use std::collections::BTreeSet;

use read_fonts::collections::IntSet;
use read_fonts::types::{NameId, Tag};
use read_fonts::{FontRef, TableProvider};
use skera::{DEFAULT_DROP_TABLES, DEFAULT_LAYOUT_FEATURES, Plan, SubsetFlags};

/// Whether `data` is a TrueType-outline font its licence lets a document
/// carry: OS/2 `fsType` neither restricts embedding nor allows a bitmap
/// only. Word embeds no CFF-outline face.
pub(crate) fn embeddable(data: &[u8]) -> bool {
    let u16_at = |i: usize| data.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let u32_at = |i: usize| {
        data.get(i..i + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    if !matches!(u32_at(0), Some(0x0001_0000 | 0x7472_7565)) {
        return false;
    }
    let Some(tables) = u16_at(4) else {
        return false;
    };
    let record = (0..tables as usize)
        .map(|t| 12 + 16 * t)
        .find(|&at| data.get(at..at + 4) == Some(b"OS/2"));
    let Some(fs_type) = record
        .and_then(|at| u32_at(at + 8))
        .and_then(|offset| u16_at(offset as usize + 8))
    else {
        return false;
    };
    fs_type & 0x0002 == 0 && fs_type & 0x0200 == 0
}

/// The characters an embedded face must map: printable ASCII, which also
/// holds what Word draws itself (page and list numbers), and every other
/// character `parts` carry. Markup is ASCII, so the parts' text needs no
/// parsing.
pub(crate) fn shown<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> BTreeSet<char> {
    let mut chars: BTreeSet<char> = (' '..='~').collect();
    for part in parts {
        let text = String::from_utf8_lossy(part);
        chars.extend(text.chars().filter(|c| *c > '~' && !c.is_control()));
    }
    chars
}

/// Whether the face `data` holds more than one weight or style to pick from.
pub(crate) fn variable(data: &[u8]) -> bool {
    FontRef::new(data).is_ok_and(|font| font.table_data(Tag::new(b"fvar")).is_some())
}

/// The advance of the space in the face `data`, in ems.
pub(crate) fn space_advance(data: &[u8]) -> Option<f64> {
    let font = FontRef::new(data).ok()?;
    let glyph = font.cmap().ok()?.map_codepoint(' ')?;
    let advance = font.hmtx().ok()?.advance(glyph)?;
    Some(advance as f64 / font.head().ok()?.units_per_em() as f64)
}

/// The underscore of the face `data`, which Word draws a tab's underscore
/// leader with: its thickness and the height of its middle above the
/// baseline, in ems.
pub(crate) fn underscore(data: &[u8]) -> Option<(f64, f64)> {
    let font = FontRef::new(data).ok()?;
    let glyph = font.cmap().ok()?.map_codepoint('_')?;
    let em = font.head().ok()?.units_per_em() as f64;
    let shape = font
        .loca(None)
        .ok()?
        .get_glyf(glyph, &font.glyf().ok()?)
        .ok()??;
    let (lo, hi) = (shape.y_min() as f64, shape.y_max() as f64);
    (hi > lo).then(|| ((hi - lo) / em, (hi + lo) / 2.0 / em))
}

/// `data` cut to the glyphs that draw `chars` and what they reach through
/// composites and the default layout features, keeping every table Word
/// reads of a face (`cmap`, `name`, `OS/2`, metrics, `GSUB` and `GPOS`). A
/// face whose pair kerning lives in a `kern` table, which the subsetter
/// cannot cut, and one it fails on stay whole: `None`.
pub(crate) fn subset(data: &[u8], chars: &BTreeSet<char>) -> Option<Vec<u8>> {
    let font = FontRef::new(data).ok()?;
    if font.table_data(Tag::new(b"kern")).is_some() {
        return None;
    }
    let unicodes: IntSet<u32> = chars.iter().map(|&c| u32::from(c)).collect();
    let mut scripts = IntSet::<Tag>::empty();
    scripts.invert();
    let mut name_ids = IntSet::<NameId>::empty();
    name_ids.invert();
    let mut languages = IntSet::<u16>::empty();
    languages.invert();
    let plan = Plan::new(
        &IntSet::empty(),
        &unicodes,
        &font,
        SubsetFlags::SUBSET_FLAGS_NOTDEF_OUTLINE,
        &DEFAULT_DROP_TABLES.iter().copied().collect(),
        &scripts,
        &DEFAULT_LAYOUT_FEATURES.iter().copied().collect(),
        &name_ids,
        &languages,
    );
    let out = skera::subset_font(&font, &plan).ok()?;
    let cut = FontRef::new(&out).ok()?;
    let (before, after) = (font.cmap().ok()?, cut.cmap().ok()?);
    let kept = chars
        .iter()
        .all(|&c| before.map_codepoint(c).is_none() || after.map_codepoint(c).is_some());
    (kept && embeddable(&out) && out.len() < data.len()).then_some(out)
}

/// The `w:fontKey` of an embedded face: a GUID drawn from its bytes, so the
/// file is a function of the model.
pub(crate) fn key(data: &[u8], salt: u32) -> String {
    let words: Vec<u32> = (0..4u32)
        .map(|i| {
            let mut h = crc32fast::Hasher::new();
            h.update(&salt.to_le_bytes());
            h.update(&i.to_le_bytes());
            h.update(data);
            h.finalize()
        })
        .collect();
    let b: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    let hex =
        |r: std::ops::Range<usize>| -> String { b[r].iter().map(|x| format!("{x:02X}")).collect() };
    format!(
        "{{{}-{}-{}-{}-{}}}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

/// `data` as an obfuscated font part under `key`: its first 32 bytes XORed
/// with the key's 16 bytes, read from the GUID's last hex pair to its first.
pub(crate) fn obfuscate(data: &[u8], key: &str) -> Vec<u8> {
    let digits: Vec<u8> = key
        .chars()
        .filter_map(|c| c.to_digit(16))
        .map(|d| d as u8)
        .collect();
    let bytes: Vec<u8> = digits.chunks(2).map(|p| p[0] << 4 | p[1]).rev().collect();
    let mut out = data.to_vec();
    for (i, b) in out.iter_mut().take(32).enumerate() {
        *b ^= bytes[i % 16];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{key, obfuscate};

    #[test]
    fn obfuscation_xors_the_head_with_the_reversed_key_and_undoes_itself() {
        let key_text = "{00112233-4455-6677-8899-AABBCCDDEEFF}";
        let data = vec![0u8; 40];
        let once = obfuscate(&data, key_text);
        assert_eq!(once[0], 0xFF);
        assert_eq!(once[15], 0x00);
        assert_eq!(once[16], 0xFF);
        assert_eq!(&once[32..], &data[32..]);
        assert_eq!(obfuscate(&once, key_text), data);
        let k = key(b"face", 1);
        assert_eq!(k.len(), 38);
        assert_eq!(k, key(b"face", 1));
        assert_ne!(k, key(b"face", 2));
    }
}
