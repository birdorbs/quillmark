//! Word export of a compiled document: [`quillmark_docx::from_typst`]
//! wrapped in Quillmark's diagnostics, with the PDF's form fields declined.

use std::collections::BTreeSet;

use quillmark_core::error::{Diagnostic, Severity};
use quillmark_docx::from_typst;
use quillmark_docx::layout::Notice;
use quillmark_docx::notice::Code;
use quillmark_pdf::{FieldSpec, FieldType};
use serde_json::json;
use typst_layout::PagedDocument;

use crate::world::QuillWorld;

const _: () = assert!(
    from_typst::MAX_RASTER_SIDE == quillmark_core::backend::MAX_RASTER_SIDE,
    "the reader's pictures share the backend's raster ceiling"
);

/// The probed compile of `world` when its ink equals `live`'s, else the
/// `docx::probes_disabled` warning.
pub(crate) fn probed(
    live: &PagedDocument,
    world: &QuillWorld,
) -> Result<PagedDocument, Diagnostic> {
    let probed = from_typst::probed(live, world);
    typst::comemo::evict(crate::compile::COMEMO_EVICT_MAX_AGE);
    probed.ok_or_else(|| probes_disabled(Code::ProbesDisabled.message("", 1, &[])))
}

fn probes_disabled(message: String) -> Diagnostic {
    Diagnostic::new(Severity::Warning, message)
        .with_code(Code::ProbesDisabled.as_str().to_string())
        .with_hint(
            "A `linebreak(justify: true)` does this, since the line break probe cannot \
             keep its `justify`."
                .to_string(),
        )
}

/// The `.docx` bytes for `live`, whose PDF carries `fields` as widgets, and
/// the warnings the export raises.
pub(crate) fn export(
    live: &PagedDocument,
    world: &QuillWorld,
    title: Option<String>,
    fields: &[FieldSpec],
) -> (Vec<u8>, Vec<Diagnostic>) {
    let (bytes, notices) = from_typst::export(live, world, title);
    typst::comemo::evict(crate::compile::COMEMO_EVICT_MAX_AGE);
    let mut warnings: Vec<Diagnostic> = notices.into_iter().map(diagnostic).collect();
    warnings.extend(declined(fields));
    (bytes, warnings)
}

/// A notice as a warning, which carries its count and pages as args where it
/// is about ink on a page.
fn diagnostic(notice: Notice) -> Diagnostic {
    if notice.code == Code::ProbesDisabled.as_str() {
        return probes_disabled(notice.message);
    }
    let d = Diagnostic::new(Severity::Warning, notice.message).with_code(notice.code);
    if notice.pages.is_empty() {
        return d;
    }
    d.with_arg("count", json!(notice.count))
        .with_arg("pages", json!(notice.pages))
}

/// `docx::form_field_declined` for the PDF's `fields`, counted by name, since
/// the buttons of a radio field share one, or nothing where there are none.
fn declined(fields: &[FieldSpec]) -> Option<Diagnostic> {
    let names: BTreeSet<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    if names.is_empty() {
        return None;
    }
    let pages: Vec<u32> = fields
        .iter()
        .map(|f| f.page as u32 + 1)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let kinds: BTreeSet<&str> = fields.iter().map(|f| kind(&f.field_type)).collect();
    let code = Code::FormFieldDeclined;
    Some(
        Diagnostic::new(Severity::Warning, code.message("", names.len(), &pages))
            .with_code(code.as_str().to_string())
            .with_arg("count", json!(names.len()))
            .with_arg("pages", json!(pages))
            .with_arg("kinds", json!(kinds)),
    )
}

/// A field type's spelling in `docx::form_field_declined`'s `kinds`.
fn kind(field_type: &FieldType) -> &'static str {
    match field_type {
        FieldType::Text { .. } => "text",
        FieldType::Checkbox => "checkbox",
        FieldType::Radio { .. } => "radio",
        FieldType::Choice { .. } => "choice",
        FieldType::Signature => "signature",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// The `docx::` rows of `diagnostic-codes.md` § Args.
    fn declared() -> BTreeMap<String, Vec<String>> {
        include_str!("../../../../../docs/reference/diagnostic-codes.md")
            .lines()
            .skip_while(|l| !l.starts_with("| Code | Args | Outcome |"))
            .skip(2)
            .take_while(|l| l.starts_with('|'))
            .filter_map(|row| {
                let cells: Vec<&str> = row.trim_matches('|').split('|').map(str::trim).collect();
                let code = cells[0].trim_matches('`');
                let mut keys: Vec<String> = cells[1]
                    .split(',')
                    .map(|k| k.trim().trim_matches('`').to_string())
                    .collect();
                keys.sort();
                code.starts_with("docx::").then(|| (code.to_string(), keys))
            })
            .collect()
    }

    #[test]
    fn word_export_args_match_reference() {
        let field = FieldSpec::new("sig".into(), 0, [0.0; 4], FieldType::Signature);
        let mut tally = quillmark_docx::notice::Tally::default();
        tally.count_on(Code::InkDropped, "", 0);
        tally.count_on(Code::ShapeDropped, "", 0);
        let minted: BTreeMap<String, Vec<String>> = declined(&[field])
            .into_iter()
            .chain(tally.notices().into_iter().map(diagnostic))
            .map(|d| (d.code.unwrap(), d.args.into_keys().collect()))
            .collect();
        assert_eq!(declared(), minted);
    }
}
