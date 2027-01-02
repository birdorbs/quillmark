//! The metadata a plate leaves in the compiled document about a field, and the
//! warnings `qm.warn` raises through it.

use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::plate::Plate;
use quillmark_core::region::plate_addr_to_doc_path;
use typst::foundations::{Dict, Label, Selector, Value};
use typst::introspection::Introspector;
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use quillmark_docx::from_typst::tags::marker;

const WARN: &str = "__qm_warn__";
const UNPRINTED: &str = "__qm_unprinted__";

/// Each marker of `kind` in `doc`, in document order, by the document path of
/// the field it names.
pub(crate) fn field_markers(
    doc: &PagedDocument,
    plate: &Plate<'_>,
    kind: &str,
) -> Vec<(String, Dict)> {
    markers(doc, plate, kind)
        .into_iter()
        .filter_map(|(path, dict)| Some((path?, dict)))
        .collect()
}

/// [`field_markers`], and with no path each marker whose `field` is `none`.
fn markers(doc: &PagedDocument, plate: &Plate<'_>, kind: &str) -> Vec<(Option<String>, Dict)> {
    let Some(label) = Label::new(PicoStr::intern(kind)) else {
        return Vec::new();
    };
    let kinds = plate.card_kinds();
    doc.introspector()
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|elem| {
            let dict = marker(elem, kind)?;
            let path = match dict.get("field") {
                Ok(Value::Str(field)) => {
                    Some(plate_addr_to_doc_path(field.as_str(), &kinds)?.to_string())
                }
                Ok(Value::None) => None,
                _ => return None,
            };
            Some((path, dict))
        })
        .collect()
}

/// A warning for each key a field refers to whose label the plate left out.
pub(crate) fn unprinted(doc: &PagedDocument, plate: &Plate<'_>) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for (path, dict) in field_markers(doc, plate, UNPRINTED) {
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

/// The warnings the plate raised with `qm.warn`, one for each field, or the
/// document, and message.
pub(crate) fn raised(doc: &PagedDocument, plate: &Plate<'_>) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for (path, dict) in markers(doc, plate, WARN) {
        let Ok(Value::Str(message)) = dict.get("message") else {
            continue;
        };
        let mut warning = Diagnostic::new(Severity::Warning, message.to_string())
            .with_code("typst::plate_warning".to_string());
        warning.path = path;
        if !out.contains(&warning) {
            out.push(warning);
        }
    }
    out
}
