//! What a compile says about the images its plate drew.

use std::collections::HashMap;
use std::sync::Arc;

use quillmark_core::attachment::ImageFormat;
use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::region::plate_addr_to_doc_path;
use typst::foundations::{Bytes, Label, Selector, Value};
use typst::introspection::Introspector;
use typst::utils::PicoStr;
use typst::visualize::{ExchangeFormat, RasterImage};
use typst_layout::PagedDocument;

use quillmark_docx::from_typst::tags::marker;

/// Each attachment Typst has been handed, under its key: the host's bytes, the
/// same ones as Typst holds them, and whether they decode. A later compile
/// drawing the same file neither hashes nor decodes it again.
#[derive(Clone, Default)]
pub(crate) struct Decoded(HashMap<String, (Arc<[u8]>, Bytes, bool)>);

impl Decoded {
    /// `file` as Typst holds it, and whether Typst can draw it: a file cut
    /// short or in a variant of its format Typst does not read fails the
    /// compile that draws it. Typst keeps the decode, so drawing repeats none.
    pub fn of(&mut self, key: &str, file: &Arc<[u8]>, format: ImageFormat) -> (&Bytes, bool) {
        if !matches!(self.0.get(key), Some((held, ..)) if Arc::ptr_eq(held, file)) {
            let bytes = Bytes::new(file.clone());
            let format = match format {
                ImageFormat::Png => ExchangeFormat::Png,
                ImageFormat::Jpeg => ExchangeFormat::Jpg,
            };
            let decodes = RasterImage::plain(bytes.clone(), format).is_ok();
            self.0
                .insert(key.to_string(), (file.clone(), bytes, decodes));
        }
        let (_, bytes, decodes) = &self.0[key];
        (bytes, *decodes)
    }

    /// Forgets every key but those `keep` answers for.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.0.retain(|key, _| keep(key));
    }
}

/// The marker the helper sets beside an image it draws with no alt text and
/// not as decoration.
pub(crate) const NO_ALT: &str = "__qm_alt__";

/// The kind of each card of the plate JSON `data`, which a card's address names.
pub(crate) fn card_kinds(data: &serde_json::Value) -> Vec<Option<&str>> {
    data.get("$cards")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
        .map(|card| card.get("$kind").and_then(|k| k.as_str()))
        .collect()
}

/// One `image::no_alt` warning per image address the plate drew with no alt
/// text and did not mark decorative, at the address's document path. The
/// helper raises it rather than the PDF/UA-1 attempt, which runs at PDF export
/// alone, so a live session carries it while the writer still edits.
pub(crate) fn alt_warnings(doc: &PagedDocument, data: &serde_json::Value) -> Vec<Diagnostic> {
    let Some(label) = Label::new(PicoStr::intern(NO_ALT)) else {
        return Vec::new();
    };
    let kinds = card_kinds(data);
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for elem in doc.introspector().query(&Selector::Label(label)).iter() {
        let Some(dict) = marker(elem, NO_ALT) else {
            continue;
        };
        let Ok(Value::Str(field)) = dict.get("field") else {
            continue;
        };
        let Some(path) = plate_addr_to_doc_path(field.as_str(), &kinds) else {
            continue;
        };
        let path = path.to_string();
        if !seen.insert(path.clone()) {
            continue;
        }
        out.push(
            Diagnostic::new(
                Severity::Warning,
                "this image has no alt text, so a screen reader announces nothing for it \
                 and the PDF cannot claim PDF/UA-1"
                    .to_string(),
            )
            .with_code("image::no_alt".to_string())
            .with_path(path)
            .with_hint(
                "Describe the image in its alt text, or draw it with \
                 `qm.image(.., decorative: true)` where it only decorates."
                    .to_string(),
            ),
        );
    }
    out
}
