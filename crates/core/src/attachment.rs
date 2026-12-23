//! Attachments: bytes a host supplies a render under keys, which an image
//! reference in a document names.
//!
//! A key is a relative path in one grammar on every host ([`is_key`]): what a
//! CLI reads beside the document, a store keeps and an export writes needs no
//! translation between them. A document carries the key, never the bytes, and
//! a quill holds no attachments. A render reads an attachment only through a reference, and
//! only after its header passed [`read_header`] and its pixels fit the
//! session's [`ImageLimits`]: [`Attachments::resolve`] judges each reference
//! once per compile, in document order.

use crate::error::{Diagnostic, Severity, diag_args};
use crate::path::DocPath;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A raster format an attachment may hold: the two the Word export writes as
/// real pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    /// The name Typst's `image(format: ..)` and an `args` value spell.
    pub fn as_str(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
        }
    }
}

/// What a header says before any decode: the format, the pixel size, the bits
/// each channel holds, and the size of a compressed colour profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageHeader {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    /// Bits per channel: a PNG's bit depth, a JPEG's sample precision.
    pub depth: u8,
    /// The bytes a PNG's colour profile inflates to, counted no further than
    /// just past [`ImageLimits::CEILING`]'s one image. `0` for a JPEG, whose
    /// profile is stored as it is.
    pub profile: u64,
}

impl ImageHeader {
    /// The pixels a decode allocates.
    pub fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// The bytes a decode to four channels allocates, the colour profile's
    /// among them: two bytes a channel past 8 bits, since a decoder keeps a
    /// deep image deep. A size past `u64` saturates, so no header's product
    /// wraps under a limit.
    pub fn decoded_bytes(&self) -> u64 {
        let per_channel = if self.depth > 8 { 2 } else { 1 };
        self.pixels()
            .saturating_mul(4 * per_channel)
            .saturating_add(self.profile)
    }
}

/// The format and size `bytes` declare, or `None` for anything but a PNG or
/// JPEG header that names a size above zero. Reads the header alone: a decode
/// cannot guard against a parser panic, since every build profile aborts on
/// one.
pub fn read_header(bytes: &[u8]) -> Option<ImageHeader> {
    png_header(bytes).or_else(|| jpeg_header(bytes))
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn png_header(bytes: &[u8]) -> Option<ImageHeader> {
    let rest = bytes.strip_prefix(PNG_SIGNATURE)?;
    if rest.get(4..8)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(rest.get(8..12)?.try_into().ok()?);
    let height = u32::from_be_bytes(rest.get(12..16)?.try_into().ok()?);
    let header = sized(ImageFormat::Png, width, height, *rest.get(16)?)?;
    Some(ImageHeader {
        profile: png_profile(rest).map_or(0, inflated_len),
        ..header
    })
}

/// The zlib stream of the first `iCCP` chunk ahead of the pixels, the one a
/// decoder inflates.
fn png_profile(mut chunks: &[u8]) -> Option<&[u8]> {
    loop {
        let len = u32::from_be_bytes(chunks.get(..4)?.try_into().ok()?) as usize;
        let body = &chunks[8.min(chunks.len())..];
        match chunks.get(4..8)? {
            b"IDAT" => return None,
            b"iCCP" => {
                let body = &body[..len.min(body.len())];
                let name = body.iter().position(|&b| b == 0)?;
                // Past the name's NUL and the compression method.
                return body.get(name + 2..);
            }
            _ => chunks = body.get(len.checked_add(4)?..)?,
        }
    }
}

/// How many bytes `zlib` inflates to, or how many it had when it broke or
/// passed [`ImageLimits::CEILING`]'s one image. Holds a window of them at a
/// time.
fn inflated_len(zlib: &[u8]) -> u64 {
    #[cfg(test)]
    tests::INFLATES.with(|n| n.set(n.get() + 1));
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    let mut window = vec![0; 1 << 15];
    let (mut read, mut len) = (0, 0);
    while len <= ImageLimits::CEILING.image_bytes {
        let step = inflate(&mut state, &zlib[read..], &mut window, MZFlush::None);
        read += step.bytes_consumed;
        len += step.bytes_written as u64;
        if step.status != Ok(MZStatus::Ok) || step.bytes_consumed + step.bytes_written == 0 {
            break;
        }
    }
    len
}

fn jpeg_header(bytes: &[u8]) -> Option<ImageHeader> {
    let mut at = 2;
    if bytes.get(..at)? != [0xFF, 0xD8] {
        return None;
    }
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        while *bytes.get(at)? == 0xFF {
            at += 1;
        }
        let marker = *bytes.get(at)?;
        at += 1;
        match marker {
            0x01 | 0xD0..=0xD7 => continue,
            0xD9 | 0xDA => return None,
            _ => {}
        }
        let len = usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        if len < 2 {
            return None;
        }
        let start_of_frame = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if start_of_frame {
            let frame = bytes.get(at + 2..at + 7)?;
            let height = u16::from_be_bytes([frame[1], frame[2]]);
            let width = u16::from_be_bytes([frame[3], frame[4]]);
            return sized(ImageFormat::Jpeg, width.into(), height.into(), frame[0]);
        }
        at += len;
    }
}

fn sized(format: ImageFormat, width: u32, height: u32, depth: u8) -> Option<ImageHeader> {
    (width > 0 && height > 0).then_some(ImageHeader {
        format,
        width,
        height,
        depth,
        profile: 0,
    })
}

/// How many decoded bytes ([`ImageHeader::decoded_bytes`]) a session may
/// hold: one image's ceiling, and the whole session's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageLimits {
    /// The most bytes one image may decode to.
    pub image_bytes: u64,
    /// The most bytes every distinct image a compile draws may decode to
    /// together.
    pub session_bytes: u64,
}

impl ImageLimits {
    /// The engine's ceiling, the same on every host: an 8-bit image of 50
    /// megapixels, and 800 MB a session, which leaves a 2 GiB WASM render
    /// room to lay out and paint around them.
    pub const CEILING: ImageLimits = ImageLimits {
        image_bytes: 200_000_000,
        session_bytes: 800_000_000,
    };
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self::CEILING
    }
}

/// The longest key, in bytes.
pub const KEY_MAX_LEN: usize = 255;

/// Whether `s` is an attachment key: segments of ASCII letters, digits, `.`,
/// `-` and `_`, joined by `/`, none empty, `.` or `..`, at most
/// [`KEY_MAX_LEN`] bytes. Every other string is reserved, so the grammar can
/// loosen and never tighten.
pub fn is_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= KEY_MAX_LEN
        && s.split('/').all(|seg| {
            !seg.is_empty()
                && seg != "."
                && seg != ".."
                && seg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        })
}

/// A string handed as a key that is none ([`is_key`]).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "'{0}' is not an attachment key: a key is a relative path of ASCII letters, digits, `.`, `-` \
     and `_` segments joined by `/`, at most {max} bytes",
    max = KEY_MAX_LEN
)]
pub struct InvalidKey(pub String);

impl InvalidKey {
    /// The refusal a verb handed this key returns.
    pub fn to_diagnostic(&self) -> Diagnostic {
        Diagnostic::new(Severity::Error, self.to_string())
            .with_code("image::invalid_key".to_string())
            .with_args(diag_args! { "key" => self.0.as_str() })
    }
}

/// The bytes a host supplies a session under keys.
#[derive(Debug, Clone, Default)]
pub struct Attachments {
    files: BTreeMap<String, File>,
    limits: ImageLimits,
}

/// Bytes with the header read once at insert, since a compile judges every
/// reference again and a PNG's profile may inflate to the ceiling.
#[derive(Debug, Clone)]
struct File {
    bytes: Arc<[u8]>,
    header: Option<ImageHeader>,
}

impl Attachments {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn with_limits(mut self, limits: ImageLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Supply `bytes` under `key`, returning what it held. Refuses a string
    /// that is no key ([`is_key`]), which no reference could name.
    pub fn insert(
        &mut self,
        key: impl Into<String>,
        bytes: impl Into<Arc<[u8]>>,
    ) -> Result<Option<Arc<[u8]>>, InvalidKey> {
        let key = key.into();
        if !is_key(&key) {
            return Err(InvalidKey(key));
        }
        let bytes = bytes.into();
        let header = read_header(&bytes);
        Ok(self
            .files
            .insert(key, File { bytes, header })
            .map(|file| file.bytes))
    }

    pub fn get(&self, key: &str) -> Option<&Arc<[u8]>> {
        self.files.get(key).map(|file| &file.bytes)
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Judge each reference, `(path, key)` in document order: a key whose
    /// bytes are present, read as PNG or JPEG, fit one image's limit, fit what
    /// the session's budget has left and then decode, as `decodes` answers for
    /// the backend that draws them, is drawable. Every other reference
    /// warns on its path and draws nothing, so the render still succeeds.
    /// A key counts against the budget once, however many references name it.
    pub fn resolve<'a>(
        &self,
        refs: impl IntoIterator<Item = (DocPath, &'a str)>,
        mut decodes: impl FnMut(&str, &Arc<[u8]>, ImageFormat) -> bool,
    ) -> Resolution {
        let mut verdicts: BTreeMap<&str, Verdict> = BTreeMap::new();
        let mut spent = 0u64;
        let mut warnings = Vec::new();
        for (path, key) in refs {
            let verdict = *verdicts.entry(key).or_insert_with(|| {
                if !is_key(key) {
                    return Verdict::NotAKey;
                }
                let Some(file) = self.files.get(key) else {
                    return Verdict::Missing;
                };
                let Some(header) = file.header else {
                    return Verdict::Unsupported;
                };
                let bytes = header.decoded_bytes();
                if bytes > self.limits.image_bytes {
                    return Verdict::TooLarge(bytes);
                }
                if spent + bytes > self.limits.session_bytes {
                    return Verdict::OverBudget(spent + bytes);
                }
                if !decodes(key, &file.bytes, header.format) {
                    return Verdict::Damaged;
                }
                spent += bytes;
                Verdict::Drawable(header.format)
            });
            if let Some(warning) = verdict.warning(key, &path, self.limits) {
                warnings.push(warning);
            }
        }
        Resolution {
            drawable: verdicts
                .into_iter()
                .filter_map(|(key, verdict)| match verdict {
                    Verdict::Drawable(format) => Some((key.to_string(), format)),
                    _ => None,
                })
                .enumerate()
                .map(|(slot, (key, format))| (key, (slot, format)))
                .collect(),
            warnings,
        }
    }
}

#[derive(Clone, Copy)]
enum Verdict {
    Drawable(ImageFormat),
    NotAKey,
    Missing,
    Unsupported,
    Damaged,
    TooLarge(u64),
    OverBudget(u64),
}

impl Verdict {
    fn warning(self, key: &str, path: &DocPath, limits: ImageLimits) -> Option<Diagnostic> {
        let (code, message, hint, args) = match self {
            Verdict::Drawable(_) => return None,
            Verdict::NotAKey => {
                let web = ["http:", "https:"].into_iter().find(|scheme| {
                    key.get(..scheme.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
                });
                let mut args = diag_args! { "key" => key };
                if let Some(scheme) = web {
                    args.insert("scheme".to_string(), scheme.trim_end_matches(':').into());
                }
                (
                    "image::invalid_key",
                    format!("'{key}' is not an attachment key, so this image draws nothing"),
                    match web {
                        Some(_) => {
                            "A web address is not an image key: download the image and \
                                    add it as a file, then name it by its relative path."
                        }
                        None => {
                            "Name the image by a relative path of ASCII letters, digits, \
                                 `.`, `-` and `_` segments joined by `/`."
                        }
                    },
                    args,
                )
            }
            Verdict::Missing => (
                "image::missing",
                format!("no attachment is supplied under '{key}', so this image draws nothing"),
                "Supply the image's bytes under its key before the render.",
                diag_args! { "key" => key },
            ),
            Verdict::Unsupported => (
                "image::unsupported",
                format!("the attachment '{key}' is not a PNG or JPEG image, so it draws nothing"),
                "Supply the image as a PNG or JPEG file.",
                diag_args! { "key" => key },
            ),
            Verdict::Damaged => (
                "image::damaged",
                format!("the image '{key}' is damaged or cut short, so it draws nothing"),
                "Save or upload the image again, as an 8-bit PNG or JPEG file.",
                diag_args! { "key" => key },
            ),
            Verdict::TooLarge(bytes) => (
                "image::too_large",
                format!(
                    "the image '{key}' decodes to {bytes} bytes, past the {} a single image \
                     may hold, so it draws nothing",
                    limits.image_bytes
                ),
                "Scale the image down, or save it with 8 bits a channel, before supplying it.",
                diag_args! { "key" => key, "bytes" => bytes, "limit" => limits.image_bytes },
            ),
            Verdict::OverBudget(bytes) => (
                "image::over_budget",
                format!(
                    "with the image '{key}' the document's images decode to {bytes} bytes, \
                     past the {} a session may hold, so it draws nothing",
                    limits.session_bytes
                ),
                "Scale the document's images down, or use fewer of them.",
                diag_args! { "key" => key, "bytes" => bytes, "limit" => limits.session_bytes },
            ),
        };
        Some(
            Diagnostic::new(Severity::Warning, message)
                .with_code(code.to_string())
                .with_path(path.to_string())
                .with_hint(hint.to_string())
                .with_args(args),
        )
    }
}

/// One compile's verdict on its references: the keys it may draw, each with
/// the format its header read as, and a warning per reference it may not.
#[derive(Debug, Clone, Default)]
pub struct Resolution {
    drawable: BTreeMap<String, (usize, ImageFormat)>,
    pub warnings: Vec<Diagnostic>,
}

impl Resolution {
    /// Where the compile may draw `key`, its position in [`Self::keys`] and the
    /// format of its bytes.
    pub fn drawable(&self, key: &str) -> Option<(usize, ImageFormat)> {
        self.drawable.get(key).copied()
    }

    /// Every key the compile may draw.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.drawable.keys().map(String::as_str)
    }
}

/// The keys a list of references names, each once, in first-reference order.
pub(crate) fn distinct<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    keys.into_iter()
        .filter(|key| seen.insert(*key))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        pub(super) static INFLATES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
        png_deep(width, height, 8)
    }

    fn png_deep(width: u32, height: u32, depth: u8) -> Vec<u8> {
        let mut out = PNG_SIGNATURE.to_vec();
        out.extend(13u32.to_be_bytes());
        out.extend(b"IHDR");
        out.extend(width.to_be_bytes());
        out.extend(height.to_be_bytes());
        out.extend([depth, 6, 0, 0, 0]);
        out
    }

    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        out.extend([0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00]);
        out.extend([0xFF, 0xFF, 0xC2, 0x00, 0x0B, 0x08]);
        out.extend(height.to_be_bytes());
        out.extend(width.to_be_bytes());
        out.extend([0x01, 0x01, 0x11, 0x00]);
        out
    }

    #[test]
    fn a_header_reads_its_format_and_size_and_nothing_else_reads() {
        let header = |bytes: &[u8]| read_header(bytes).map(|h| (h.format, h.width, h.height));
        assert_eq!(header(&png(640, 480)), Some((ImageFormat::Png, 640, 480)));
        assert_eq!(
            header(&jpeg(4032, 3024)),
            Some((ImageFormat::Jpeg, 4032, 3024))
        );
        assert_eq!(header(&png(0, 480)), None);
        assert_eq!(header(&jpeg(640, 0)), None);
        assert_eq!(header(b"GIF89a\x01\x00\x01\x00"), None);
        assert_eq!(header(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"), None);
        assert_eq!(header(&png(640, 480)[..20]), None);
        assert_eq!(header(&[0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02]), None);
        let cost = |bytes: &[u8]| read_header(bytes).map(|h| h.decoded_bytes());
        assert_eq!(cost(&png(10, 10)), Some(400));
        assert_eq!(cost(&png_deep(10, 10, 16)), Some(800));
        assert_eq!(cost(&jpeg(10, 10)), Some(400));
        assert_eq!(cost(&png(1 << 31, 1 << 31)), Some(u64::MAX));
    }

    fn refs<'a>(pairs: &[(&str, &'a str)]) -> Vec<(DocPath, &'a str)> {
        pairs
            .iter()
            .map(|(field, key)| (DocPath::main().field(field), *key))
            .collect()
    }

    fn codes(resolution: &Resolution) -> Vec<(String, String)> {
        resolution
            .warnings
            .iter()
            .map(|d| (d.code.clone().unwrap(), d.path.clone().unwrap()))
            .collect()
    }

    #[test]
    fn each_reference_past_what_the_session_may_draw_warns_on_its_own_path() {
        let mut files = Attachments::new().with_limits(ImageLimits {
            image_bytes: 4_000,
            session_bytes: 6_000,
        });
        files.insert("a", png(30, 30)).unwrap();
        files.insert("b", png(30, 30)).unwrap();
        files.insert("big", png(40, 40)).unwrap();
        files.insert("deep", png_deep(25, 25, 16)).unwrap();
        files.insert("gif", b"GIF89a".to_vec()).unwrap();
        files.insert("cut", png(31, 31)).unwrap();
        let named = refs(&[
            ("zero", "cut"),
            ("one", "a"),
            ("two", "a"),
            ("three", "b"),
            ("four", "big"),
            ("five", "gif"),
            ("six", "gone"),
            ("seven", "deep"),
        ]);
        let mut tried = Vec::new();
        let resolution = files.resolve(named, |key, _, _| {
            tried.push(key.to_string());
            key != "cut"
        });
        assert_eq!(tried, ["cut", "a"], "nothing past a limit is decoded");
        assert_eq!(resolution.drawable("a"), Some((0, ImageFormat::Png)));
        assert_eq!(resolution.keys().collect::<Vec<_>>(), ["a"]);
        assert_eq!(
            codes(&resolution),
            [
                ("image::damaged".to_string(), "main.zero".to_string()),
                ("image::over_budget".to_string(), "main.three".to_string()),
                ("image::too_large".to_string(), "main.four".to_string()),
                ("image::unsupported".to_string(), "main.five".to_string()),
                ("image::missing".to_string(), "main.six".to_string()),
                ("image::too_large".to_string(), "main.seven".to_string()),
            ]
        );
        let over = &resolution.warnings[1].args;
        assert_eq!(over["bytes"], 7_200);
        assert_eq!(over["limit"], 6_000);
    }

    fn png_with_profile(len: usize) -> Vec<u8> {
        let zlib = miniz_oxide::deflate::compress_to_vec_zlib(&vec![0; len], 1);
        let body = [b"icc\0\0", zlib.as_slice()].concat();
        let mut out = png(1, 1);
        out.extend([0; 4]);
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(b"iCCP");
        out.extend(body);
        out
    }

    /// A profile compresses a thousandfold, so a small file of few pixels can
    /// hold one past any limit.
    #[test]
    fn a_png_costs_its_colour_profile_inflated_and_no_more_than_one_image() {
        let with_profile = |len: usize| {
            read_header(&png_with_profile(len))
                .expect("a PNG")
                .decoded_bytes()
        };
        assert_eq!(with_profile(100_000), 100_004);
        let ceiling = ImageLimits::CEILING.image_bytes;
        let bomb = with_profile(ceiling as usize + (1 << 20));
        assert!(bomb > ceiling && bomb < ceiling + (1 << 20), "{bomb}");
    }

    /// A live session resolves on every edit, so a profile inflates once, at
    /// insert, however many compiles read it.
    #[test]
    fn a_profile_inflates_once_per_insert_not_per_compile() {
        let mut files = Attachments::new();
        files.insert("p", png_with_profile(1_000)).unwrap();
        let before = INFLATES.with(|n| n.get());
        for _ in 0..3 {
            let resolution = files.resolve(refs(&[("a", "p"), ("b", "p")]), |_, _, _| true);
            assert_eq!(resolution.drawable("p"), Some((0, ImageFormat::Png)));
        }
        assert_eq!(INFLATES.with(|n| n.get()), before);
    }

    #[test]
    fn a_key_is_a_relative_path_in_one_grammar() {
        let longest = "a".repeat(KEY_MAX_LEN);
        for key in [
            "a",
            "photo.png",
            "images/2f9c.jpg",
            "a/b-c/d_e.f",
            ".hidden",
            "a..b",
            &longest,
        ] {
            assert!(is_key(key), "{key}");
        }
        let long = "a".repeat(KEY_MAX_LEN + 1);
        for key in [
            "",
            "/a.png",
            "a/",
            "a//b",
            ".",
            "./a.png",
            "a/../b",
            "..",
            "a\\b",
            "C:a.png",
            "a b.png",
            "é.png",
            "https://example.com/a.png",
            "a?b",
            &long,
        ] {
            assert!(!is_key(key), "{key}");
        }
    }

    #[test]
    fn a_string_that_is_no_key_is_refused_by_insert_and_warns_at_its_reference() {
        let mut files = Attachments::new();
        assert_eq!(
            files.insert("../a.png", png(1, 1)),
            Err(InvalidKey("../a.png".into()))
        );
        assert!(files.is_empty());
        let resolution = files.resolve(
            refs(&[("one", "../a.png"), ("two", "HTTPS://example.com/a.png")]),
            |_, _, _| true,
        );
        assert_eq!(
            codes(&resolution),
            [
                ("image::invalid_key".to_string(), "main.one".to_string()),
                ("image::invalid_key".to_string(), "main.two".to_string()),
            ]
        );
        let [path, web] = &resolution.warnings[..] else {
            unreachable!()
        };
        assert!(!path.args.contains_key("scheme"));
        assert_eq!(web.args["scheme"], "https");
        assert_ne!(path.hint, web.hint);
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn any_bytes_read_or_refuse(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
                let _ = read_header(&bytes);
            }

            #[test]
            fn any_segments_after_a_jpeg_start_read_or_refuse(
                segments in proptest::collection::vec(
                    (any::<u8>(), proptest::collection::vec(any::<u8>(), 0..12)),
                    0..6,
                ),
            ) {
                let mut bytes = vec![0xFF, 0xD8];
                for (marker, body) in segments {
                    bytes.extend([0xFF, marker]);
                    bytes.extend(((body.len() + 2) as u16).to_be_bytes());
                    bytes.extend(body);
                }
                if let Some(header) = read_header(&bytes) {
                    prop_assert!(header.width > 0 && header.height > 0);
                }
            }

            #[test]
            fn a_png_header_reads_back_its_size(width in 1u32.., height in 1u32..) {
                let header = read_header(&png(width, height)).expect("a well-formed header reads");
                prop_assert_eq!((header.width, header.height), (width, height));
            }
        }
    }
}
