//! Conform-on-load: the bound input path that lands a document at its stored
//! form.
//!
//! The walk is the typed write driven by the schema instead of by a caller:
//! every content-bearing field goes through the same [`resolve_field_write`]
//! the typed writer commits through. What differs is the failure posture:
//! the writer refuses, conform leaves the value authored and warns.

use crate::document::edit::resolve_field_write;
use crate::document::{
    Card, Document, EditError, Parsed, PayloadItem, TITLE_FIELD, dropped_constructs,
};
use crate::path::DocPath;
use crate::quill::config::field_contains_content;
use crate::{
    error::{Diagnostic, ParseError, RenderError, Severity},
    quill::Quill,
    value::QuillValue,
};

use super::{CardSchema, FieldType, QuillConfig};

/// The failure of the bound door ([`Quill::parse`]): the markdown did not
/// parse, or it parsed under a `$quill` this quill does not answer to. Nothing
/// conforms under the wrong schema, so the mismatch is an error and not a
/// warning; [`to_diagnostics`](Self::to_diagnostics) flattens either half for a
/// consumer that only routes on codes.
#[derive(Debug, thiserror::Error)]
pub enum BoundParseError {
    /// The markdown is not a well-formed document.
    #[error(transparent)]
    Parse(#[from] ParseError),
    /// The document is well-formed but declares a different `$quill`
    /// (`quill::name_mismatch` / `quill::version_mismatch`).
    #[error(transparent)]
    Mismatch(#[from] RenderError),
    /// A guarded revise's base no longer names the document
    /// (`edit::stale_base`).
    #[error(transparent)]
    StaleBase(#[from] crate::document::StaleBase),
}

impl BoundParseError {
    /// Every diagnostic this failure carries: the one parse diagnostic, or the
    /// mismatch's list.
    pub fn to_diagnostics(&self) -> Vec<Diagnostic> {
        match self {
            BoundParseError::Parse(e) => vec![e.to_diagnostic()],
            BoundParseError::Mismatch(e) => e.diagnostics().to_vec(),
            BoundParseError::StaleBase(e) => vec![e.to_diagnostic()],
        }
    }
}

impl Quill {
    /// Parse `markdown` and conform it against this quill: the **primary
    /// ingestion path**, and the one that lands the document at canonical rest.
    ///
    /// [`Document::parse`] followed by [`conform`](Self::conform), returning the
    /// same [`Parsed`] record with the conform diagnostics appended to
    /// `warnings`. A `$quill` naming a different quill fails here rather than
    /// conforming under the wrong schema; the escape hatch for a stale reference
    /// is the transport door ([`Document::parse`], retarget `$quill`, then
    /// [`conform`](Self::conform)).
    ///
    /// Bootstrap needs nothing extra: `$quill` is mandatory at the root, so the
    /// schema-free parse is the sniffer. Resolve the quill it names, then enter
    /// here.
    pub fn parse(&self, markdown: &str) -> Result<Parsed, BoundParseError> {
        let Parsed {
            mut document,
            mut warnings,
        } = Document::parse(markdown)?;
        warnings.extend(self.conform(&mut document)?);
        Ok(Parsed { document, warnings })
    }

    /// Land `doc`'s declared content fields at their canonical rest, returning
    /// the `conform::*` diagnostics for the values that would not commit, and
    /// a `parse::dropped_construct` at each `richtext` markdown string whose
    /// import drops a construct, a `parse::stray_heading` at one with a `#`
    /// heading.
    ///
    /// The document's `$quill` is checked against this quill **before any
    /// mutation**, so a mismatch (`quill::name_mismatch` /
    /// `quill::version_mismatch`) leaves `doc` untouched.
    ///
    /// The walk covers the main card, the strings a row older than `0.155.0`
    /// holds in `$seed`, and every composable card whose kind
    /// resolves, recursing through array `items` and object `properties`. A
    /// field whose type tree bears no content leaf is outside the walk, and a
    /// value the strict write refuses stays as authored under a `conform::*`
    /// warning.
    ///
    /// An equal value is **not written**: every write path clears the field's
    /// `nested_comments`, so an unguarded conform would strip YAML comments and
    /// move bytes on an untouched document. Idempotent: a second call is a byte
    /// no-op and re-emits the identical `conform::*` diagnostics; a string's
    /// drops report at the call that imports it.
    pub fn conform(&self, doc: &mut Document) -> Result<Vec<Diagnostic>, RenderError> {
        self.config().conform(doc)
    }
}

impl QuillConfig {
    /// [`Quill::conform`] over the schema alone, for a door that holds only the
    /// config.
    pub(crate) fn conform(&self, doc: &mut Document) -> Result<Vec<Diagnostic>, RenderError> {
        self.check_quill_reference(doc)?;
        let mut diags = Vec::new();
        conform_card(
            &self.main,
            doc.main_card_mut(),
            &DocPath::main(),
            &mut diags,
        );
        self.conform_seed(doc.main_card_mut(), &mut diags);
        for (index, card) in doc.cards_vec_mut().iter_mut().enumerate() {
            // A card whose kind declares no schema has no declared field to
            // conform: it passes untouched, as the render gate passes it. The
            // kind is copied out so the card is free to be borrowed mutably.
            let Some(kind) = card.kind().map(str::to_string) else {
                continue;
            };
            let Some(schema) = self.card_kind(&kind) else {
                continue;
            };
            conform_card(schema, card, &DocPath::card(Some(&kind), index), &mut diags);
        }
        Ok(diags)
    }
}

impl QuillConfig {
    /// Spell each markdown string an older row's `$seed` holds as the kind it
    /// seeds reads it: a host hands an overlay on as it stands, so its headings
    /// count from `##` from here on.
    fn conform_seed(&self, main: &mut Card, diags: &mut Vec<Diagnostic>) {
        for (kind, field) in main.payload().seeded_from_one() {
            let schema = self.card_kind(&kind).and_then(|k| k.fields.get(&field));
            let held = main.seed().and_then(|seed| seed.get(&kind)?.get(&field));
            let (Some(schema), Some(held)) = (schema, held) else {
                continue;
            };
            let mut dropped = Vec::new();
            let value = crate::reader::respell_from_one(held, schema, &mut dropped);
            let at = DocPath::new().field("$seed").field(&kind).field(&field);
            for (path, drop) in dropped {
                let at = path.iter().fold(at.clone(), |at, seg| at.segment(seg));
                diags.extend(dropped_constructs(vec![drop], Some(&at)));
            }
            main.payload_mut().respell_seeded(&kind, &field, value);
        }
    }
}

/// Conform one card's declared content fields in place. Field-name resolution
/// is the render gate's raw lookup (`schema.declared_cell(name)`, no NFC respelling)
/// so the two walks cannot diverge on which fields count as declared.
fn conform_card(schema: &CardSchema, card: &mut Card, base: &DocPath, diags: &mut Vec<Diagnostic>) {
    let mut updates: Vec<(String, QuillValue)> = Vec::new();
    for item in card.payload().items() {
        let PayloadItem::Field { key: name, value } = item else {
            continue;
        };
        let Some(field) = schema.declared_cell(name) else {
            continue;
        };
        // Only a field whose type tree bears a content leaf has a resting form
        // to enforce; a scalar field's shorthands are the typed write's to
        // canonicalize.
        if !field_contains_content(field) {
            continue;
        }
        let mut dropped = Vec::new();
        let read = card.payload().counted(name, value, field, &mut dropped);
        match resolve_field_write(name, &read, field, base) {
            Ok((conformed, drops)) => {
                if &conformed != value {
                    diags.extend(drops);
                    for (at, drop) in dropped {
                        let path = at
                            .iter()
                            .fold(base.field(name), |path, seg| path.segment(seg));
                        diags.extend(dropped_constructs(vec![drop], Some(&path)));
                    }
                    updates.push((name.clone(), conformed));
                }
            }
            Err(e) => diags.push(conform_diagnostic(&e, base)),
        }
    }
    for (name, value) in updates {
        card.payload_mut().replace_keeping_nested(&name, value);
    }
    conform_title(card, schema, base, diags);
    card.payload_mut().lift_title();
}

/// Rest a card's title as its kind reads it: a string as content, and content
/// with nothing but words in it under the kind's own codec, so a `text` title
/// equals the one its `#` line gives back.
fn conform_title(
    card: &mut Card,
    schema: &CardSchema,
    base: &DocPath,
    diags: &mut Vec<Diagnostic>,
) {
    use crate::document::as_title;
    use quillmark_content::model::Codec;
    let (Some(field), Some(held)) = (schema.cell(TITLE_FIELD), card.payload().title_value()) else {
        return;
    };
    let rested = match held.as_json().as_str() {
        Some(_) if field_contains_content(field) => {
            let held = card
                .payload()
                .counted(TITLE_FIELD, held, field, &mut Vec::new());
            match resolve_field_write(TITLE_FIELD, &held, field, base) {
                Ok((title, drops)) => {
                    diags.extend(drops);
                    title.into_json()
                }
                Err(e) => return diags.push(conform_diagnostic(&e, base)),
            }
        }
        Some(words) => quillmark_content::markdown::plain(words).to_value(),
        None => {
            let Some(mut title) = card.payload().title().filter(|title| title.is_plain()) else {
                return;
            };
            title.codec = match field.r#type {
                FieldType::RichText { .. } => Codec::Rich,
                _ => Codec::Plain,
            };
            title.to_value()
        }
    };
    match as_title(&rested) {
        Some(Some(title)) => card.payload_mut().hold_title(title),
        // `&#32;` is written and reads as nothing but a space: no title.
        Some(None) => card.payload_mut().set_title(None),
        None => {}
    }
}

/// The `conform::*` diagnostic for a value the strict write refuses: the
/// `edit::*` class the typed write would have raised, re-namespaced and demoted
/// to a **warning**. Conform leaves the value authored, so this reports a
/// repairable departure rather than a refusal; the code family lets a consumer
/// route on "this field is not at rest" without parsing message text.
pub(crate) fn conform_diagnostic(err: &EditError, base: &DocPath) -> Diagnostic {
    let code = err.code().strip_prefix("edit::").unwrap_or(err.code());
    let mut diag = Diagnostic::new(Severity::Warning, err.to_string())
        .with_code(format!("conform::{code}"))
        .with_args(err.args());
    if let Some(path) = err.doc_path(base) {
        diag = diag.with_path(path.to_string());
    }
    diag
}

#[cfg(test)]
mod tests;
