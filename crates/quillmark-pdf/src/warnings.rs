//! What the baked appearance loses of a field's value, as warnings.

use std::collections::BTreeSet;

use quillmark_core::error::{Diagnostic, Severity};
use quillmark_core::region::plate_addr_to_doc_path;

use crate::appearance::{fitted, overflows};
use crate::writer::unencodable_chars;
use crate::{FieldSpec, FieldType};

/// The smallest size, in points, a printed form's text stays readable at. An
/// auto-sized value that shrinks below it to fit warns as one that does not.
const READABLE_SIZE: f32 = 6.0;

/// A backend's own codes for what [`value_warnings`] reports.
pub struct ValueCodes {
    /// The appearance draws characters of the value as `?`.
    pub unencodable: &'static str,
    /// It cuts the value off, or shrinks it below a readable size that a
    /// shorter one would keep.
    pub overflow: &'static str,
}

/// The warnings on what the baked appearance draws of each field's value, one
/// of each of `codes` per field, at the document path of its `schema_field`
/// among cards of `card_kinds`.
pub fn value_warnings(
    fields: &[FieldSpec],
    card_kinds: &[Option<&str>],
    codes: &ValueCodes,
) -> Vec<Diagnostic> {
    let mut warned = BTreeSet::new();
    let mut warnings = Vec::new();
    for spec in fields {
        let Some(value) = spec.value.as_deref() else {
            continue;
        };
        if !matches!(
            spec.field_type,
            FieldType::Text { .. } | FieldType::Choice { .. }
        ) {
            continue;
        }
        let address = spec.schema_field.as_deref();
        let whose = match address {
            Some(_) => "this field".to_string(),
            None => format!("form field `{}`", spec.name),
        };
        let mut warn = |code: &'static str, message: String, hint: &str| {
            if !warned.insert((address.unwrap_or(&spec.name), code)) {
                return;
            }
            let mut diagnostic = Diagnostic::new(Severity::Warning, message)
                .with_code(code.to_string())
                .with_hint(hint.to_string());
            if let Some(address) = address {
                diagnostic = diagnostic.with_path(
                    plate_addr_to_doc_path(address, card_kinds)
                        .map_or_else(|| address.to_string(), |path| path.to_string()),
                );
            }
            warnings.push(diagnostic);
        };

        let count = unencodable_chars(value);
        if count > 0 {
            warn(
                codes.unencodable,
                format!(
                    "{count} character(s) in {whose} are outside the form's font and draw as `?` \
                     in the PDF's own appearance"
                ),
                "The filled field keeps the full text, and a viewer that redraws the field \
                 (Acrobat, Chrome, pdf.js) shows it.",
            );
        }
        if overflows(spec) {
            let smallest = match spec.font_size {
                Some(_) => "",
                None => " even at the smallest size",
            };
            warn(
                codes.overflow,
                format!("{whose}'s text does not fit its box{smallest}, so the PDF cuts it off"),
                "The filled field keeps the full text; shorten it to show all of it on the \
                 printed form.",
            );
        } else if let Some(size) = fitted(spec).filter(|size| *size < READABLE_SIZE) {
            warn(
                codes.overflow,
                format!(
                    "{whose}'s text fits its box only at {size:.1} pt, too small to read on the \
                     printed form"
                ),
                "A viewer shrinks it the same way; shorten it to print at a readable size.",
            );
        }
    }
    warnings
}
