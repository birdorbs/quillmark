//! Embedding a face in the Word file: which faces may be embedded, and the
//! obfuscation ECMA-376 Part 1 §17.8.1 asks of an embedded font part.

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
