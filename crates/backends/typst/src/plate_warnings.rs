//! The metadata a plate leaves in the compiled document about a field, and the
//! warnings `qm.warn` raises through it.

use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::region::plate_addr_to_doc_path;
use typst::foundations::{Dict, Label, Selector, Value};
use typst::introspection::Introspector;
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use quillmark_docx::from_typst::tags::marker;

const WARN: &str = "__qm_warn__";
const UNPRINTED: &str = "__qm_unprinted__";

/// The kind of each card of the plate JSON `data`, which a card's address names.
pub(crate) fn card_kinds(data: &serde_json::Value) -> Vec<Option<&str>> {
    data.get("$cards")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
        .map(|card| card.get("$kind").and_then(|k| k.as_str()))
        .collect()
}

/// Each marker of `kind` in `doc`, in document order, by the document path of
/// the field it names.
pub(crate) fn field_markers(
    doc: &PagedDocument,
    data: &serde_json::Value,
    kind: &str,
) -> Vec<(String, Dict)> {
    let Some(label) = Label::new(PicoStr::intern(kind)) else {
        return Vec::new();
    };
    let kinds = card_kinds(data);
    doc.introspector()
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|elem| {
            let dict = marker(elem, kind)?;
            let Ok(Value::Str(field)) = dict.get("field") else {
                return None;
            };
            let path = plate_addr_to_doc_path(field.as_str(), &kinds)?;
            Some((path.to_string(), dict))
        })
        .collect()
}

/// A warning for each key a field refers to whose label the plate left out.
pub(crate) fn unprinted(doc: &PagedDocument, data: &serde_json::Value) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for (path, dict) in field_markers(doc, data, UNPRINTED) {
        let Ok(Value::Str(key)) = dict.get("key") else {
            continue;
        };
        let message =
            format!("What `{key}` names is not on the page, so the reference prints as typed.");
        let warning = Diagnostic::new(Severity::Warning, message)
            .with_code("ref::unprinted".to_string())
            .with_path(path)
            .with_arg("key", key.as_str().into())
            .with_hint(
                "A card is named by its title: give it one, or refer to a heading in its text. A \
                 kind that prints no title cannot be referred to."
                    .to_string(),
            );
        if !out.contains(&warning) {
            out.push(warning);
        }
    }
    out
}

/// The warnings the plate raised with `qm.warn`, one for each field and message.
pub(crate) fn raised(doc: &PagedDocument, data: &serde_json::Value) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for (path, dict) in field_markers(doc, data, WARN) {
        let Ok(Value::Str(message)) = dict.get("message") else {
            continue;
        };
        let warning = Diagnostic::new(Severity::Warning, message.to_string())
            .with_code("typst::plate_warning".to_string())
            .with_path(path);
        if !out.contains(&warning) {
            out.push(warning);
        }
    }
    out
}
