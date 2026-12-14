//! What a compile says about the images its plate drew.

use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::region::plate_addr_to_doc_path;
use typst::foundations::{Label, Selector, Value};
use typst::introspection::Introspector;
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use quillmark_docx::from_typst::tags::marker;

/// The marker the helper sets beside an image it draws with no alt text and
/// not as decoration.
pub(crate) const NO_ALT: &str = "__qm_alt__";

/// One `image::no_alt` warning per image address the plate drew with no alt
/// text and did not mark decorative, at the address's document path. The
/// helper raises it rather than the PDF/UA-1 attempt, which runs at PDF export
/// alone, so a live session carries it while the writer still edits.
pub(crate) fn alt_warnings(doc: &PagedDocument, data: &serde_json::Value) -> Vec<Diagnostic> {
    let Some(label) = Label::new(PicoStr::intern(NO_ALT)) else {
        return Vec::new();
    };
    let kinds: Vec<Option<&str>> = data
        .get("$cards")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
        .map(|card| card.get("$kind").and_then(|k| k.as_str()))
        .collect();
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
