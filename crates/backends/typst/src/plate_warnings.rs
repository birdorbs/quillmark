//! The metadata a plate leaves in the compiled document about a field, and the
//! warnings `qm.warn` raises through it.

use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::plate::PlateData;
use quillmark_core::region::plate_addr_to_doc_path;
use typst::foundations::{Dict, Label, Selector, Value};
use typst::introspection::Introspector;
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use quillmark_docx::from_typst::tags::marker;

const WARN: &str = "__qm_warn__";

/// Each marker of `kind` in `doc`, in document order, by the document path of
/// the field it names.
pub(crate) fn field_markers(
    doc: &PagedDocument,
    data: &PlateData<'_>,
    kind: &str,
) -> Vec<(String, Dict)> {
    let Some(label) = Label::new(PicoStr::intern(kind)) else {
        return Vec::new();
    };
    let kinds = data.card_kinds();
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

/// The warnings the plate raised with `qm.warn`, one for each field and message.
pub(crate) fn raised(doc: &PagedDocument, data: &PlateData<'_>) -> Vec<Diagnostic> {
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
