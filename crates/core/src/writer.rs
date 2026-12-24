//! Schema-bound typed writer: the front door for typed field writes.
//!
//! `Card::commit_field` asks the caller to fetch a [`FieldSchema`] per write.
//! [`Quill::writer`](crate::quill::Quill::writer) binds the schema once
//! instead, so callers issue one verb (`set`) and never pass a type token or a
//! shape. An undeclared name is [`EditError::UnknownField`]: on the
//! typed path it is a typo, not a fallback. So is a member a typed dictionary
//! or a variant's worlds leave undeclared, unless the stored value already
//! carries it, equal. Opaque storage stays available
//! through the raw [`Unchecked::store_field`](crate::document::Unchecked::store_field)
//! verb.
//!
//! ```ignore
//! let mut w = quill.writer(&mut doc);
//! w.set("subject", "Q3 results")?;       // richtext → strict content commit
//! w.set("qty", "3")?;                    // integer → strict coerce, stores 3
//! w.card(2)?.set("desc", content_json)?;  // card kind → CardSchema → field type
//! w.set_all([("a", "1"), ("b", "2")])?;  // batched, all-or-nothing, a merge
//! ```
//!
//! The writer holds `&mut Document` and `&QuillConfig`, so a bound `TypedWriter`
//! cannot cross a lifetime-free binding boundary; those surfaces construct one
//! per call from the quill handle.
//!
//! [`Quill::conform`](crate::quill::Quill::conform) is this same strict commit
//! driven by the schema rather than by a caller, so a content field an
//! ingestion lands and one a write lands are the same bytes; conform leaves any
//! other scalar as it was spelled. Where a write refuses, conform leaves the
//! value authored under a `conform::*` warning.

use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

use crate::document::anchors::value_anchors;
use crate::document::edit::{overflow_errors, resolve_field_write};
use crate::document::revise::land_value;
use crate::document::{
    AnchorSelector, Card, Document, DocumentRevised, EditError, Receipt, Revising, StaleBase,
    Target,
};
use crate::error::Diagnostic;
use crate::path::DocPath;
use crate::quill::{
    BoundParseError, FieldSchema, FieldType, QuillConfig, VARIANT_DISCRIMINANT_KEY,
};
use crate::value::{PathSegment, QuillValue};

/// What [`TypedWriter::add_card`] answers: the placed card's `$id` and the
/// warnings its fields and body raised.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CardAdded {
    pub id: String,
    pub warnings: Vec<Diagnostic>,
}

/// The receipt of a typed field write, [`TypedWriter::set`] and
/// [`set_all`](TypedWriter::set_all).
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct FieldsSet {
    /// Every anchor the written fields held that none of them holds now, each
    /// as the selector [`Document::reattach`] takes, read off the stored value.
    pub dropped_anchors: Vec<AnchorSelector>,
    /// One `parse::dropped_construct` per construct a `richtext` markdown
    /// string dropped, at the string's path, in the order written.
    pub warnings: Vec<Diagnostic>,
}

/// A [`Document`] bound to its [`QuillConfig`] for typed writes. Construct with
/// [`Quill::writer`](crate::quill::Quill::writer). Writes target the main card;
/// use [`card`](Self::card) for a composable card.
pub struct TypedWriter<'a> {
    config: &'a QuillConfig,
    doc: &'a mut Document,
}

impl<'a> TypedWriter<'a> {
    /// Bind `doc` to `config`. Prefer
    /// [`Quill::writer`](crate::quill::Quill::writer).
    pub fn new(config: &'a QuillConfig, doc: &'a mut Document) -> Self {
        Self { config, doc }
    }

    /// Write a field on the main card, strict-committing it against the field's
    /// schema type. An undeclared name fails with [`EditError::UnknownField`]
    /// rather than falling to the opaque
    /// [`Unchecked::store_field`](crate::document::Unchecked::store_field). Other errors
    /// are those of `Card::commit_field`.
    ///
    /// Content written over content, at any depth of the value, lands a string
    /// as [`revise`](Self::revise) does and an object as
    /// [`Edit::Replace`](crate::document::Edit::Replace) does: an anchor whose
    /// text survives stays, whether or not the value names it, and a value
    /// without a stored `x-` island is refused as
    /// [`EditError::DropsExtIsland`]. The [`FieldsSet`] names each anchor
    /// dropped. `null` clears the field and all it held.
    pub fn set(
        &mut self,
        name: &str,
        value: impl Into<QuillValue>,
    ) -> Result<FieldsSet, EditError> {
        let schema = Some(&self.config.main.fields);
        let card = self.doc.main_card_mut();
        set_impl(card, schema, name, value, &DocPath::main())
    }

    /// Write several main-card fields atomically. A merge:
    /// fields the batch does not name are untouched. Every field resolves
    /// before any is applied; on a violation nothing is written and every
    /// offending field comes back as a `(name, error)` pair, so a caller
    /// submitting a whole form sees every typo in one pass. The §8 field count
    /// is charged over the whole batch, so a batch that would take the card
    /// past it reports every name in the overflowing tail. Answers one
    /// [`FieldsSet`] for the batch, where an anchor one field gives up and
    /// another takes is not dropped.
    pub fn set_all<K, V, I>(&mut self, fields: I) -> Result<FieldsSet, Vec<(String, EditError)>>
    where
        K: Into<String>,
        V: Into<QuillValue>,
        I: IntoIterator<Item = (K, V)>,
    {
        let schema = Some(&self.config.main.fields);
        set_all_impl(self.doc.main_card_mut(), schema, fields, &DocPath::main())
    }

    /// Revise the main card's body or a content field from authored text:
    /// edit semantics, surviving anchors carry, and the [`Receipt`] a content
    /// write answers. A field is typed as well: the diffed result is
    /// schema-conformed (a one-line `richtext` rejects a multi-block result),
    /// and an undeclared name fails with [`EditError::UnknownField`], as
    /// [`set`](Self::set).
    ///
    /// The codec comes from the declared type, the body's being `richtext`:
    /// `richtext` diffs markdown and carries anchors; `text` diffs the literal
    /// text and never imports markdown, so a byte-identical revise of a value
    /// carrying escapes is a byte no-op, and its [`Receipt`]'s change is one
    /// splice over the literal text.
    ///
    /// A `base` is the hash the writer read, [`hash_of`](Self::hash_of): a
    /// value that hashes otherwise refuses the write with `edit::stale_base`.
    pub fn revise<'t>(
        &mut self,
        target: impl Into<Target<'t>>,
        text: &str,
        base: Option<&str>,
    ) -> Result<Receipt, EditError> {
        let schema = Some(&self.config.main.fields);
        revise_impl(self.doc.main_card_mut(), schema, target.into(), base, text)
    }

    /// Replace the document with `markdown` through [`Document::revise`], then
    /// conform it: the bound door for a whole-document markdown write. The
    /// receipt's `warnings` carry the `conform::*` diagnostics after the
    /// revise's own.
    ///
    /// A `$quill` this quill does not answer to fails as
    /// [`BoundParseError::Mismatch`] before any mutation, and a parse failure
    /// as [`BoundParseError::Parse`].
    pub fn revise_document(&mut self, markdown: &str) -> Result<DocumentRevised, BoundParseError> {
        let revising = Document::parse_revising(markdown)?;
        self.revise_parsed(revising)
    }

    /// [`revise_document`](Self::revise_document) while the document hashes
    /// to `base`, its [`hash`](Self::hash). A document that hashes otherwise
    /// fails as [`BoundParseError::StaleBase`] before any mutation.
    pub fn revise_document_against(
        &mut self,
        base: &str,
        markdown: &str,
    ) -> Result<DocumentRevised, BoundParseError> {
        let current = self.hash()?;
        if current != base {
            return Err(StaleBase {
                current,
                field: None,
            }
            .into());
        }
        let revising = Document::parse_revising(markdown)?;
        self.revise_parsed(revising)
    }

    /// The hash of the document as this quill conforms it: the base
    /// [`revise_document_against`](Self::revise_document_against) checks. A
    /// document loaded without its quill hashes as its conformed self, so a
    /// conform between the read and the write does not stale the base. Fails
    /// as [`BoundParseError::Mismatch`] on a `$quill` this quill does not
    /// answer to.
    pub fn hash(&self) -> Result<String, BoundParseError> {
        Ok(crate::document::base::conformed(self.config, self.doc)?.hash())
    }

    /// The hash of the main card's body or a field through its schema: the
    /// base [`revise`](Self::revise) checks. A `richtext` or `text`
    /// field hashes its content however it is stored, ids and anchors
    /// included, any other type its stored value. An undeclared name fails
    /// with [`EditError::UnknownField`].
    pub fn hash_of<'t>(&self, target: impl Into<Target<'t>>) -> Result<String, EditError> {
        hash_impl(
            self.doc.main(),
            Some(&self.config.main.fields),
            target.into(),
        )
    }

    fn revise_parsed(&mut self, revising: Revising) -> Result<DocumentRevised, BoundParseError> {
        self.config
            .check_quill_reference(&revising.parsed.document)?;
        let mut revised = self.doc.revise_parsed(revising.admitting(self.config));
        revised.warnings.extend(
            self.config
                .conform(self.doc)
                .expect("the revised document carries the `$quill` checked above"),
        );
        Ok(revised)
    }

    /// Build a composable card of `kind`, typed-commit `fields` onto it,
    /// optionally set its body from markdown, and place it. `at` picks the
    /// position: `None` appends, `Some(i)` inserts at index `i`. The card is
    /// committed in full *before* it joins the document, so a rejected field
    /// (or an invalid kind, body, or out-of-range `at`) leaves the document
    /// untouched. Field errors use the all-or-nothing bundle of
    /// [`set_all`](Self::set_all); an invalid kind or body, or an out-of-range
    /// position, surfaces as a single-entry bundle keyed `$kind` / `$body`.
    ///
    /// The card's `$id` mints as [`Unchecked::insert_card`](crate::document::Unchecked::insert_card)
    /// mints one. Returns that id and the
    /// fields' `parse::dropped_construct` warnings, as [`set_all`](Self::set_all)
    /// answers them, then the body import's, all anchored under the placed
    /// card.
    pub fn add_card<K, V, I>(
        &mut self,
        kind: &str,
        fields: I,
        body: Option<&str>,
        at: Option<usize>,
    ) -> Result<CardAdded, Vec<(String, EditError)>>
    where
        K: Into<String>,
        V: Into<QuillValue>,
        I: IntoIterator<Item = (K, V)>,
    {
        let mut card = Card::new(kind).map_err(|e| vec![("$kind".to_string(), e)])?;
        let schema = self.config.card_kind(kind).map(|s| &s.fields);
        let base = DocPath::card(Some(kind), at.unwrap_or(self.doc.cards().len()));
        let mut warnings = set_all_impl(&mut card, schema, fields, &base)?.warnings;
        if let Some(md) = body {
            warnings.extend(
                card.revise_body(md)
                    .map_err(|e| vec![("$body".to_string(), e)])?
                    .diagnostics(Some(&base.body())),
            );
        }
        let id = self
            .doc
            .place_card(at, card)
            .map_err(|e| vec![("$kind".to_string(), e)])?;
        Ok(CardAdded { id, warnings })
    }

    /// Remove the composable card at `index`, returning it. `None` when
    /// `index` is out of range.
    pub fn remove_card(&mut self, index: usize) -> Option<Card> {
        self.doc.remove_card(index)
    }

    /// A schema-bound writer for the composable card at `index`. The card's
    /// `$kind` resolves its [`CardSchema`](crate::quill::CardSchema); an
    /// unknown kind carries no schema, so every typed write on it fails with
    /// [`EditError::UnknownField`] (write such a card opaquely through
    /// [`Unchecked::store_field`](crate::document::Unchecked::store_field)).
    /// [`EditError::IndexOutOfRange`] when `index` is out of range.
    pub fn card(&mut self, index: usize) -> Result<CardWriter<'_>, EditError> {
        let len = self.doc.cards().len();
        if index >= len {
            return Err(EditError::IndexOutOfRange { index, len });
        }
        Ok(CardWriter {
            config: self.config,
            doc: self.doc,
            index,
        })
    }
}

/// A single composable card bound to its
/// [`CardSchema`](crate::quill::CardSchema), from [`TypedWriter::card`]. Same
/// `set` / `set_all` verbs as [`TypedWriter`], targeting the card at its bound
/// index.
pub struct CardWriter<'a> {
    config: &'a QuillConfig,
    doc: &'a mut Document,
    index: usize,
}

impl<'a> CardWriter<'a> {
    fn card(&self) -> &Card {
        self.doc
            .card(self.index)
            .expect("bound in range, and cards cannot move while this cursor holds the document")
    }

    fn card_mut(&mut self) -> &mut Card {
        self.doc
            .cards_vec_mut()
            .get_mut(self.index)
            .expect("bound in range, and cards cannot move while this cursor holds the document")
    }

    fn fields_schema(&self) -> Option<&'a IndexMap<String, FieldSchema>> {
        self.card()
            .kind()
            .and_then(|k| self.config.card_kind(k))
            .map(|s| &s.fields)
    }

    /// The card's `$kind`, if any.
    pub fn kind(&self) -> Option<&str> {
        self.card().kind()
    }

    fn base(&self) -> DocPath {
        DocPath::card(self.kind(), self.index)
    }

    /// Write a field on this card, strict-committed against the card's
    /// [`CardSchema`](crate::quill::CardSchema). An undeclared field (or any
    /// field when the card kind is unknown) fails with
    /// [`EditError::UnknownField`] rather than storing opaquely. Otherwise as
    /// [`TypedWriter::set`], its paths under this card.
    pub fn set(
        &mut self,
        name: &str,
        value: impl Into<QuillValue>,
    ) -> Result<FieldsSet, EditError> {
        let schema = self.fields_schema();
        let base = self.base();
        set_impl(self.card_mut(), schema, name, value, &base)
    }

    /// The card twin of [`TypedWriter::revise`], resolved against the card's
    /// [`CardSchema`](crate::quill::CardSchema).
    pub fn revise<'t>(
        &mut self,
        target: impl Into<Target<'t>>,
        text: &str,
        base: Option<&str>,
    ) -> Result<Receipt, EditError> {
        let schema = self.fields_schema();
        revise_impl(self.card_mut(), schema, target.into(), base, text)
    }

    /// The card twin of [`TypedWriter::hash_of`].
    pub fn hash_of<'t>(&self, target: impl Into<Target<'t>>) -> Result<String, EditError> {
        hash_impl(self.card(), self.fields_schema(), target.into())
    }

    /// Write several fields on this card atomically; see
    /// [`TypedWriter::set_all`]; an undeclared name aborts the whole batch with
    /// [`EditError::UnknownField`].
    pub fn set_all<K, V, I>(&mut self, fields: I) -> Result<FieldsSet, Vec<(String, EditError)>>
    where
        K: Into<String>,
        V: Into<QuillValue>,
        I: IntoIterator<Item = (K, V)>,
    {
        let schema = self.fields_schema();
        let base = self.base();
        set_all_impl(self.card_mut(), schema, fields, &base)
    }
}

/// [`set_all_impl`] of one field, failing with its one error.
fn set_impl(
    card: &mut Card,
    fields_schema: Option<&IndexMap<String, FieldSchema>>,
    name: &str,
    value: impl Into<QuillValue>,
    base: &DocPath,
) -> Result<FieldsSet, EditError> {
    set_all_impl(card, fields_schema, [(name, value)], base)
        .map_err(|mut errors| errors.remove(0).1)
}

/// [`EditError::UnknownField`] at the first member of `value` that its typed
/// dictionary, or its variant-bearing enum's worlds, does not declare. A member
/// the stored value already carries, equal, is unclaimed input carried forward
/// and passes, so a read-modify-write of a container holding one still lands.
fn check_members(
    card: &Card,
    name: &str,
    value: &QuillValue,
    schema: &FieldSchema,
) -> Result<(), EditError> {
    let stored: Vec<&serde_json::Value> = card
        .payload()
        .get(name)
        .map(QuillValue::as_json)
        .into_iter()
        .collect();
    let mut at = Vec::new();
    if undeclared_member(value.as_json(), schema, &stored, &mut at) {
        return Err(EditError::UnknownField {
            field: name.to_string(),
            at,
        });
    }
    Ok(())
}

/// Whether `value` holds a member `schema` does not declare, leaving `at` at
/// it. `stored` holds the values the document carries at this address.
fn undeclared_member(
    value: &serde_json::Value,
    schema: &FieldSchema,
    stored: &[&serde_json::Value],
    at: &mut Vec<PathSegment>,
) -> bool {
    if let (FieldType::Array, Some(items)) = (&schema.r#type, schema.items.as_deref()) {
        let stored: Vec<&serde_json::Value> = stored
            .iter()
            .flat_map(|s| s.as_array().into_iter().flatten())
            .collect();
        let elements = match value.as_array() {
            Some(elements) => elements.iter().collect(),
            None => vec![value],
        };
        for (index, element) in elements.into_iter().enumerate() {
            at.push(PathSegment::Index(index));
            if undeclared_member(element, items, &stored, at) {
                return true;
            }
            at.pop();
        }
        return false;
    }
    let Some(object) = value.as_object() else {
        return false;
    };
    let declared = |key: &str| -> Option<&FieldSchema> {
        if schema.is_variant_bearing() {
            schema.variant_field(key)
        } else {
            schema.namespace_props()?.get(key).map(Box::as_ref)
        }
    };
    if !schema.is_variant_bearing() && schema.namespace_props().is_none() {
        return false;
    }
    for (key, member) in object {
        if member.is_null() || (schema.is_variant_bearing() && key == VARIANT_DISCRIMINANT_KEY) {
            continue;
        }
        at.push(PathSegment::Key(key.clone()));
        let below: Vec<&serde_json::Value> = stored.iter().filter_map(|s| s.get(key)).collect();
        let undeclared = match declared(key) {
            Some(child) => undeclared_member(member, child, &below, at),
            None => !below.contains(&member),
        };
        if undeclared {
            return true;
        }
        at.pop();
    }
    false
}

/// The markdown revise shared by the writers' `revise`.
fn revise_impl(
    card: &mut Card,
    fields_schema: Option<&IndexMap<String, FieldSchema>>,
    target: Target<'_>,
    base: Option<&str>,
    text: &str,
) -> Result<Receipt, EditError> {
    let name = match target {
        Target::Body => {
            return match base {
                None => card.revise_body(text),
                Some(base) => card.revise_body_against(base, text),
            };
        }
        Target::Field(name) => name,
    };
    let Some(schema) = fields_schema.and_then(|m| m.get(name)) else {
        return Err(EditError::unknown_field(name));
    };
    match base {
        None => card.revise_field_checked(name, text, schema),
        Some(base) => card.revise_field_checked_against(name, base, text, schema),
    }
}

fn hash_impl(
    card: &Card,
    fields_schema: Option<&IndexMap<String, FieldSchema>>,
    target: Target<'_>,
) -> Result<String, EditError> {
    let name = match target {
        Target::Body => return Ok(card.body_hash()),
        Target::Field(name) => name,
    };
    match fields_schema.and_then(|m| m.get(name)) {
        Some(schema) => card.field_hash_checked(name, schema),
        None => Err(EditError::unknown_field(name)),
    }
}

/// All-or-nothing batched write shared by [`TypedWriter::set_all`] and
/// [`CardWriter::set_all`]: resolve every field first, collecting every error.
/// A `None` schema is an unknown card kind: every name on it is undeclared.
/// `base` is the card's root, which the receipt's paths start at.
fn set_all_impl<K, V, I>(
    card: &mut Card,
    fields_schema: Option<&IndexMap<String, FieldSchema>>,
    fields: I,
    base: &DocPath,
) -> Result<FieldsSet, Vec<(String, EditError)>>
where
    K: Into<String>,
    V: Into<QuillValue>,
    I: IntoIterator<Item = (K, V)>,
{
    let fields: Vec<(String, QuillValue)> = fields
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect();

    let mut resolved: Vec<(String, QuillValue)> = Vec::with_capacity(fields.len());
    let mut errors: Vec<(String, EditError)> = Vec::new();
    let mut warnings = Vec::new();
    for (name, value) in fields {
        match fields_schema.and_then(|m| m.get(&name)) {
            Some(schema) => match resolve_over_stored(card, &name, &value, schema, base) {
                Ok((landing, drops)) => {
                    warnings.extend(drops);
                    resolved.push((name, landing));
                }
                Err(e) => errors.push((name, e)),
            },
            None => errors.push((name.clone(), EditError::unknown_field(name))),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    if let Some(errors) = overflow_errors(
        card.payload(),
        resolved.iter().map(|(name, _)| name.as_str()),
    ) {
        return Err(errors);
    }
    let dropped_anchors = dropped_anchors(card, &resolved, base);
    for (name, landing) in resolved {
        card.payload_mut()
            .insert(name, landing)
            .expect("the batch's overflow was refused above");
    }
    Ok(FieldsSet {
        dropped_anchors,
        warnings,
    })
}

/// The value a write of `value` to `name` lands over the stored one, and its
/// import's warnings.
fn resolve_over_stored(
    card: &Card,
    name: &str,
    value: &QuillValue,
    schema: &FieldSchema,
    base: &DocPath,
) -> Result<(QuillValue, Vec<Diagnostic>), EditError> {
    check_members(card, name, value, schema)?;
    let (landing, warnings) = resolve_field_write(name, value, schema, base)?;
    let mut landing = landing.into_json();
    if let Some(stored) = card.payload().get(name) {
        land_value(stored.as_json(), value.as_json(), &mut landing)?;
    }
    Ok((QuillValue::from_json(landing), warnings))
}

/// Every anchor `card` holds in a field `landing` writes that no field it
/// writes will hold, in [`Document::anchor_contexts`] order.
fn dropped_anchors(
    card: &Card,
    landing: &[(String, QuillValue)],
    base: &DocPath,
) -> Vec<AnchorSelector> {
    let landing: HashMap<&str, &QuillValue> = landing
        .iter()
        .map(|(name, value)| (name.as_str(), value))
        .collect();
    let anchors =
        |name: &str, value: &QuillValue| value_anchors(value.as_json(), &base.field(name));
    let mut dropped: Vec<AnchorSelector> = card
        .payload()
        .iter()
        .filter(|(name, _)| landing.contains_key(name.as_str()))
        .flat_map(|(name, stored)| anchors(name, stored))
        .collect();
    if dropped.is_empty() {
        return dropped;
    }
    let held: HashSet<String> = landing
        .into_iter()
        .flat_map(|(name, value)| anchors(name, value))
        .map(|anchor| anchor.id)
        .collect();
    dropped.retain(|anchor| !held.contains(&anchor.id));
    for anchor in &mut dropped {
        anchor.card_id = card.id().map(str::to_string);
    }
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Card;
    use crate::document::Codec;
    use crate::quill::{CardSchema, FieldType, blank_doc};
    use quillmark_content::change::{Change, IslandStep, Step, apply};
    use quillmark_content::markdown::from_markdown;
    use quillmark_content::model::{Anchor, Island, IslandType};

    const QUILL_YAML: &str = "\
quill:
  name: memo
  backend: typst
  version: 1.0.0
  description: Editor test quill
schema:
  main:
    fields:
      subject:
        type: richtext
      qty:
        type: integer
      tags:
        type: array
        items:
          type: richtext
      sender:
        type: object
        properties:
          name:
            type: text
      about:
        type: text
  note:
    fields:
      prose:
        type: richtext
        shape: blocks
      blurb:
        type: richtext
        shape: blocks
";

    fn config() -> QuillConfig {
        QuillConfig::from_yaml(QUILL_YAML).expect("valid quill")
    }

    #[test]
    fn set_resolves_schema_field_as_typed_commit() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);

        ed.set("qty", "3").unwrap();
        ed.set("subject", "Hello").unwrap();
        assert_eq!(
            doc.main().payload().get("qty").unwrap().as_json(),
            &serde_json::json!(3)
        );
        assert_eq!(
            doc.main()
                .field_text("subject", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "Hello"
        );
    }

    #[test]
    fn set_rejects_unknown_field() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let err = ed.set("notafield", "x").unwrap_err();
        assert_eq!(err.code(), "edit::unknown_field");
        assert!(doc.main().payload().get("notafield").is_none());
    }

    #[test]
    fn set_rejects_a_non_content_shape() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let err = ed
            .set("subject", QuillValue::from_json(serde_json::json!(true)))
            .unwrap_err();
        assert!(
            matches!(&err, EditError::FieldDecode { field, .. } if field == "subject"),
            "got {err:?}"
        );
        assert!(doc.main().payload().get("subject").is_none());
    }

    #[test]
    fn set_all_is_all_or_nothing() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let errs = ed
            .set_all([("qty", "5"), ("subject", "bad\n\nblock")])
            .unwrap_err();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].0, "subject");
        assert!(doc.main().payload().get("qty").is_none());

        let mut ed = TypedWriter::new(&config, &mut doc);
        ed.set_all([("qty", "5"), ("subject", "ok")]).unwrap();
        assert_eq!(
            doc.main().payload().get("qty").unwrap().as_json(),
            &serde_json::json!(5)
        );
    }

    /// The typed batch charges the §8 field count on the same funnel the opaque
    /// one does, refusing the names past the cap rather than building a document
    /// the parser rejects. The schema is assembled in memory: `Quill.yaml` load
    /// refuses one this wide (`quill::too_many_fields`).
    #[test]
    fn set_all_refuses_the_fields_past_the_count() {
        let max = crate::error::MAX_FIELD_COUNT;
        let fields: IndexMap<String, FieldSchema> = (0..=max)
            .map(|i| {
                let name = format!("f{i}");
                (
                    name.clone(),
                    FieldSchema::new(
                        name,
                        FieldType::Text {
                            shape: crate::quill::Shape::Line,
                        },
                        None,
                    ),
                )
            })
            .collect();
        let config = QuillConfig::new(
            "memo".to_string(),
            "typst".to_string(),
            "1.0.0".to_string(),
            CardSchema::new("main".to_string(), fields),
        );

        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let errs = ed
            .set_all((0..=max).map(|i| (format!("f{i}"), "v")))
            .unwrap_err();
        assert_eq!(
            errs.iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            [format!("f{max}")]
        );
        assert_eq!(errs[0].1.code(), "edit::invalid_payload");
        assert!(
            doc.main().payload().is_empty(),
            "the batch applied none of itself"
        );
    }

    #[test]
    fn add_card_fuses_new_commit_push() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let added = ed
            .add_card("note", [("prose", "**hi**")], Some("card body"), None)
            .unwrap();
        assert_eq!(doc.cards().len(), 1);
        assert_eq!(doc.cards()[0].id(), Some(added.id.as_str()));
        assert_eq!(doc.cards()[0].kind(), Some("note"));
        assert_eq!(
            doc.cards()[0]
                .field_text("prose", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "**hi**"
        );
        assert_eq!(doc.cards()[0].body_markdown(), "card body");
    }

    #[test]
    fn add_card_at_inserts_and_remove_card_returns() {
        let config = config();
        let mut doc = blank_doc();
        {
            let mut ed = TypedWriter::new(&config, &mut doc);
            ed.add_card("note", [("prose", "a")], None, None).unwrap();
            ed.add_card("note", [("prose", "c")], None, None).unwrap();
            ed.add_card("note", [("prose", "b")], None, Some(1))
                .unwrap();
        }
        let bodies: Vec<String> = doc
            .cards()
            .iter()
            .map(|c| c.field_text("prose", Codec::Richtext).unwrap().unwrap())
            .collect();
        assert_eq!(bodies, ["a", "b", "c"]);

        // Out-of-range insert is transactional.
        {
            let mut ed = TypedWriter::new(&config, &mut doc);
            let errs = ed
                .add_card("note", [("prose", "x")], None, Some(9))
                .unwrap_err();
            assert_eq!(errs[0].0, "$kind");
        }
        assert_eq!(doc.cards().len(), 3);

        {
            let mut ed = TypedWriter::new(&config, &mut doc);
            let removed = ed.remove_card(1).unwrap();
            assert_eq!(
                removed
                    .field_text("prose", Codec::Richtext)
                    .unwrap()
                    .unwrap(),
                "b"
            );
            assert!(ed.remove_card(5).is_none());
        }
        assert_eq!(doc.cards().len(), 2);
    }

    #[test]
    fn add_card_is_transactional_on_bad_field() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let errs = ed
            .add_card("note", [("stray", "x")], None, None)
            .unwrap_err();
        assert_eq!(errs[0].0, "stray");
        assert_eq!(errs[0].1.code(), "edit::unknown_field");
        assert_eq!(doc.cards().len(), 0);
    }

    #[test]
    fn card_writer_resolves_card_kind_schema() {
        let config = config();
        let mut doc = blank_doc();
        doc.unchecked()
            .insert_card(None, Card::new("note").unwrap())
            .unwrap();

        let mut ed = TypedWriter::new(&config, &mut doc);
        let mut card_ed = ed.card(0).unwrap();
        card_ed.set("prose", "**hi**").unwrap();
        let err = card_ed.set("stray", "v").unwrap_err();
        assert_eq!(err.code(), "edit::unknown_field");

        assert_eq!(
            doc.cards()[0]
                .field_text("prose", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "**hi**"
        );

        let mut ed = TypedWriter::new(&config, &mut doc);
        assert!(matches!(ed.card(9), Err(EditError::IndexOutOfRange { .. })));
    }

    #[test]
    fn revise_field_is_typed_and_rejects_unknown_and_non_single_line() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let _delta = ed
            .revise(crate::document::Target::from("subject"), "Hello", None)
            .unwrap();
        assert_eq!(
            doc.main()
                .field_text("subject", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "Hello"
        );

        let mut ed = TypedWriter::new(&config, &mut doc);
        assert_eq!(
            ed.revise(crate::document::Target::from("nope"), "x", None)
                .unwrap_err()
                .code(),
            "edit::unknown_field"
        );
        // A type that holds no content is refused, and nothing is written.
        for field in ["tags", "sender", "qty"] {
            assert_eq!(
                ed.revise(crate::document::Target::from(field), "x", None)
                    .unwrap_err()
                    .code(),
                "edit::field_not_content",
                "{field}"
            );
        }
        // A one-line `richtext` rejects a multi-block result.
        let err = ed
            .revise(crate::document::Target::from("subject"), "a\n\nb", None)
            .unwrap_err();
        assert_eq!(err.code(), "edit::field_not_single_line");
        assert_eq!(
            doc.main()
                .field_text("subject", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "Hello"
        );
        assert!(doc.main().payload().get("tags").is_none());
        assert!(doc.main().payload().get("sender").is_none());
    }

    /// An absent `text` field hashes alike off the document, which holds no
    /// schema, and off the writer.
    #[test]
    fn a_base_read_off_the_document_revises_an_absent_text_field() {
        let config = config();
        let mut doc = blank_doc();
        let about = crate::document::Target::from("about");
        let base = doc.main().hash_of(about).unwrap();
        TypedWriter::new(&config, &mut doc)
            .revise(about, "new", Some(&base))
            .unwrap();
    }

    /// A `richtext` of lines keeps each newline as a line and reads the
    /// syntax of a block as its characters, at a set, a field revise and a
    /// whole-document revise alike.
    #[test]
    fn a_field_of_lines_keeps_its_lines_and_reads_block_syntax_as_text() {
        let config = QuillConfig::from_yaml(&QUILL_YAML.replace(
            "      qty:\n",
            "      memo_for:\n        type: richtext\n        shape: lines\n      qty:\n",
        ))
        .unwrap();
        let memo_for = |doc: &Document| {
            let content = doc
                .main()
                .field_content("memo_for", Codec::Richtext)
                .unwrap()
                .unwrap();
            assert!(content.is_lines());
            quillmark_content::view::plaintext(&content)
        };
        let typed = "1. 123 OG/CC\n- *123* MXG/CC\n\n# 123 MSG/CC";
        let read = "1. 123 OG/CC\n- 123 MXG/CC\n# 123 MSG/CC";

        let mut doc = blank_doc();
        TypedWriter::new(&config, &mut doc)
            .set("memo_for", typed)
            .unwrap();
        assert_eq!(memo_for(&doc), read);

        let mut doc = blank_doc();
        TypedWriter::new(&config, &mut doc)
            .set("memo_for", "123 WG/CC")
            .unwrap();
        let _ = TypedWriter::new(&config, &mut doc)
            .revise(crate::document::Target::from("memo_for"), typed, None)
            .unwrap();
        assert_eq!(memo_for(&doc), read);

        let mut doc = blank_doc();
        TypedWriter::new(&config, &mut doc)
            .set("memo_for", "123 WG/CC")
            .unwrap();
        let _ = TypedWriter::new(&config, &mut doc)
            .revise_document(
                "~~~\n$quill: memo@1.0.0\nmemo_for: |-\n  1. 123 OG/CC\n  - *123* MXG/CC\n\n  \
                 # 123 MSG/CC\n~~~\n",
            )
            .unwrap();
        assert_eq!(memo_for(&doc), read);

        let markdown = doc.to_markdown();
        let mut back = Document::parse(&markdown).unwrap().document;
        config.conform(&mut back).unwrap();
        assert_eq!(memo_for(&back), read, "{markdown}");
    }

    /// A one-line `richtext` reads block syntax as its characters and a
    /// newline as a space; a break its markdown spells out is still refused.
    #[test]
    fn a_one_line_field_reads_block_syntax_as_text() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        ed.set("subject", "1. Annual\nReview").unwrap();
        assert_eq!(
            doc.main()
                .field_text("subject", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "1\\. Annual Review"
        );
        let mut ed = TypedWriter::new(&config, &mut doc);
        let err = ed.set("subject", "one\\\ntwo").unwrap_err();
        assert_eq!(err.code(), "edit::field_not_single_line");
    }

    /// A string for an integer field is read by the YAML 1.2.2 core schema:
    /// its decimal, `0o` and `0x` forms land, and YAML 1.1's do not.
    #[test]
    fn an_integer_field_reads_a_string_by_the_core_schema() {
        let config = config();
        for (text, n) in [("0012", 12), ("+5", 5), ("0o17", 15), ("0x1F", 31)] {
            let mut doc = blank_doc();
            TypedWriter::new(&config, &mut doc)
                .set("qty", text)
                .unwrap();
            assert_eq!(
                doc.main().payload().get("qty").map(|v| v.as_json().clone()),
                Some(serde_json::json!(n)),
                "{text}"
            );
        }
        for text in ["0b11", "1_000", "0X1F", "-0x1F", "0x1_F"] {
            let mut doc = blank_doc();
            let err = TypedWriter::new(&config, &mut doc)
                .set("qty", text)
                .unwrap_err();
            assert_eq!(err.code(), "edit::field_coercion_failed", "{text}");
        }
    }

    /// A content value holding a list is refused where the field holds lines.
    #[test]
    fn a_field_of_lines_refuses_a_stored_block() {
        let config = QuillConfig::from_yaml(&QUILL_YAML.replace(
            "      qty:\n",
            "      memo_for:\n        type: richtext\n        shape: lines\n      qty:\n",
        ))
        .unwrap();
        let list = quillmark_content::markdown::from_markdown("- one\n- two")
            .unwrap()
            .content;
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let err = ed
            .set("memo_for", QuillValue::from_json(list.to_value()))
            .unwrap_err();
        assert_eq!(err.code(), "edit::field_coercion_failed");
        doc.unchecked()
            .store_field(None, "memo_for", QuillValue::from_json(list.to_value()))
            .unwrap();
        let codes: Vec<_> = config
            .validate_document(&doc)
            .unwrap_err()
            .iter()
            .map(|e| e.code())
            .collect();
        assert_eq!(codes, ["validation::not_lines"]);
    }

    #[test]
    fn set_drops_a_single_line_text_value_s_trailing_whitespace() {
        let config = QuillConfig::from_yaml(&QUILL_YAML.replace(
            "      qty:\n",
            "      pti:\n        type: text\n      qty:\n",
        ))
        .unwrap();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);

        ed.set("pti", QuillValue::from("x \t\n")).unwrap();
        assert_eq!(
            doc.main().field_text("pti", Codec::Text).unwrap().unwrap(),
            "x"
        );

        let mut ed = TypedWriter::new(&config, &mut doc);
        let err = ed.set("pti", QuillValue::from("x\ny")).unwrap_err();
        assert_eq!(err.code(), "edit::field_not_single_line");
    }

    #[test]
    fn card_writer_revise_field_resolves_card_schema() {
        let config = config();
        let mut doc = blank_doc();
        doc.unchecked()
            .insert_card(None, Card::new("note").unwrap())
            .unwrap();

        let mut ed = TypedWriter::new(&config, &mut doc);
        let _ = ed
            .card(0)
            .unwrap()
            .revise(crate::document::Target::from("prose"), "**hi**", None)
            .unwrap();
        assert_eq!(
            doc.cards()[0]
                .field_text("prose", Codec::Richtext)
                .unwrap()
                .unwrap(),
            "**hi**"
        );

        let mut ed = TypedWriter::new(&config, &mut doc);
        assert_eq!(
            ed.card(0)
                .unwrap()
                .revise(crate::document::Target::from("stray"), "x", None)
                .unwrap_err()
                .code(),
            "edit::unknown_field"
        );
    }

    /// Each verb that imports markdown returns the import's drops: a verb that
    /// answers diagnostics anchors them at the address it wrote, and a revise
    /// answers them in its receipt, as a content write does.
    #[test]
    fn markdown_writes_anchor_their_dropped_constructs() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        let anchors = |warnings: &[Diagnostic]| -> Vec<(Option<String>, Option<String>)> {
            warnings
                .iter()
                .map(|w| (w.code.clone(), w.path.clone()))
                .collect()
        };
        let dropped = |path: &str| {
            vec![(
                Some(crate::document::DROPPED_CONSTRUCT.to_string()),
                Some(path.to_string()),
            )]
        };
        let unanchored = vec![(Some(crate::document::DROPPED_CONSTRUCT.to_string()), None)];

        let added = ed
            .add_card("note", [("prose", "a")], Some("<span>x</span>"), None)
            .unwrap();
        assert_eq!(anchors(&added.warnings), dropped("cards.note[0].body"));
        let revised = ed
            .revise(crate::document::Target::Body, "<kbd>x</kbd>", None)
            .unwrap();
        assert_eq!(anchors(&revised.diagnostics(None)), unanchored);
        let revised = ed
            .revise(
                crate::document::Target::from("subject"),
                "<kbd>x</kbd>",
                None,
            )
            .unwrap();
        assert_eq!(anchors(&revised.diagnostics(None)), unanchored);
        let revised = ed
            .card(0)
            .unwrap()
            .revise(crate::document::Target::Body, "<kbd>x</kbd>", None)
            .unwrap();
        assert_eq!(anchors(&revised.diagnostics(None)), unanchored);
        let revised = ed
            .card(0)
            .unwrap()
            .revise(crate::document::Target::from("blurb"), "<kbd>x</kbd>", None)
            .unwrap();
        assert_eq!(anchors(&revised.diagnostics(None)), unanchored);
        let revised = ed
            .card(0)
            .unwrap()
            .revise(crate::document::Target::from("blurb"), "plain", None)
            .unwrap();
        assert!(revised.warnings.is_empty());
        let added = ed
            .add_card("note", [("prose", "b")], Some("<span>y</span>"), Some(0))
            .unwrap();
        assert_eq!(anchors(&added.warnings), dropped("cards.note[0].body"));
        let set = ed.set("subject", "<kbd>x</kbd>").unwrap();
        assert_eq!(anchors(&set.warnings), dropped("main.subject"));
        let set = ed
            .card(1)
            .unwrap()
            .set_all([("blurb", "<kbd>x</kbd>")])
            .unwrap();
        assert_eq!(anchors(&set.warnings), dropped("cards.note[1].blurb"));
        let added = ed
            .add_card("note", [("blurb", "<em>z</em>")], None, None)
            .unwrap();
        assert_eq!(anchors(&added.warnings), dropped("cards.note[2].blurb"));

        let revised = doc
            .card_mut(1)
            .unwrap()
            .revise(crate::document::Target::Body, "<kbd>x</kbd>", None)
            .unwrap();
        assert_eq!(anchors(&revised.diagnostics(None)), unanchored);
    }

    /// A whole-document revise warns the parse's drops in card order, then each
    /// revised content field's at the field, then the conform's.
    #[test]
    fn revise_document_warns_the_parse_then_each_revised_field_then_the_conform() {
        let config = config();
        let mut doc = blank_doc();
        let mut ed = TypedWriter::new(&config, &mut doc);
        ed.set("subject", "Hello").unwrap();
        let receipt = ed
            .revise_document(
                "~~~\n$quill: memo@1.0.0\nsubject: <kbd>Hello</kbd>\n~~~\n\n<span>Body</span>\n\n\
                 ~~~\n$kind: note\nblurb: [42]\n~~~\n\n<em>Note</em>\n",
            )
            .unwrap();
        let warnings: Vec<_> = receipt
            .warnings
            .iter()
            .map(|w| {
                let construct = w.args.get("construct").and_then(|c| c.as_str());
                (
                    w.code.as_deref().unwrap_or_default(),
                    w.path.as_deref(),
                    construct,
                )
            })
            .collect();
        assert_eq!(
            warnings,
            [
                ("parse::dropped_construct", Some("main.body"), Some("span")),
                (
                    "parse::dropped_construct",
                    Some("cards.note[0].body"),
                    Some("em")
                ),
                (
                    "parse::dropped_construct",
                    Some("main.subject"),
                    Some("kbd")
                ),
                ("conform::field_decode", Some("cards.note[0].blurb"), None),
            ]
        );
    }

    const MEMBERS_YAML: &str = "\
quill:
  name: memo
  backend: typst
  version: 1.0.0
  description: Member test quill
schema:
  main:
    fields:
      signer:
        type: object
        properties:
          name:
            type: text
          rank:
            type: text
      classification:
        type: enum
        values: [UNCLASSIFIED, CUI]
        variants:
          CUI:
            controlled_by:
              type: text
      signers:
        type: array
        items:
          type: object
          properties:
            name:
              type: text
";

    fn members() -> QuillConfig {
        QuillConfig::from_yaml(MEMBERS_YAML).expect("valid quill")
    }

    fn json(v: serde_json::Value) -> QuillValue {
        QuillValue::from_json(v)
    }

    fn unknown_at(err: &EditError) -> (&str, &[PathSegment]) {
        match err {
            EditError::UnknownField { field, at } => (field, at),
            other => panic!("expected edit::unknown_field, got {other:?}"),
        }
    }

    #[test]
    fn set_refuses_a_member_its_group_does_not_declare() {
        let config = members();
        let mut doc = blank_doc();
        let mut w = TypedWriter::new(&config, &mut doc);
        let err = w
            .set(
                "signer",
                json(serde_json::json!({"name": "J. Doe", "grade": "O-3"})),
            )
            .unwrap_err();
        assert_eq!(
            unknown_at(&err),
            ("signer", &[PathSegment::Key("grade".into())][..])
        );
        let err = w
            .set(
                "signers",
                json(serde_json::json!([{"name": "A"}, {"name": "B", "rank": "x"}])),
            )
            .unwrap_err();
        assert_eq!(
            unknown_at(&err),
            (
                "signers",
                &[PathSegment::Index(1), PathSegment::Key("rank".into())][..]
            )
        );
        assert!(doc.main().payload().get("signer").is_none());
        assert!(doc.main().payload().get("signers").is_none());
    }

    #[test]
    fn set_refuses_a_member_no_world_declares() {
        let config = members();
        let mut doc = blank_doc();
        let mut w = TypedWriter::new(&config, &mut doc);
        let err = w
            .set(
                "classification",
                json(serde_json::json!({"level": "CUI", "controlled_by": "123 CS"})),
            )
            .unwrap_err();
        assert_eq!(
            unknown_at(&err),
            ("classification", &[PathSegment::Key("level".into())][..])
        );
        w.set(
            "classification",
            json(serde_json::json!({"value": "UNCLASSIFIED", "controlled_by": "123 CS"})),
        )
        .expect("a dormant world's member is declared");
    }

    #[test]
    fn set_all_refuses_an_undeclared_member_with_the_batch() {
        let config = members();
        let mut doc = blank_doc();
        let mut w = TypedWriter::new(&config, &mut doc);
        let errs = w
            .set_all([
                ("signer", json(serde_json::json!({"name": "A"}))),
                (
                    "classification",
                    json(serde_json::json!({"value": "CUI", "poc": "x"})),
                ),
            ])
            .unwrap_err();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].0, "classification");
        assert!(doc.main().payload().get("signer").is_none());
    }

    #[test]
    fn set_carries_a_stored_unclaimed_member_forward_unchanged() {
        let config = members();
        let mut doc = blank_doc();
        doc.unchecked()
            .store_field(
                None,
                "signer",
                json(serde_json::json!({"name": "A", "grade": "O-3"})),
            )
            .unwrap();
        let mut w = TypedWriter::new(&config, &mut doc);
        w.set(
            "signer",
            json(serde_json::json!({"name": "B", "grade": "O-3"})),
        )
        .expect("the unclaimed member rides unchanged");
        let err = w
            .set(
                "signer",
                json(serde_json::json!({"name": "B", "grade": "O-4"})),
            )
            .unwrap_err();
        assert_eq!(
            unknown_at(&err),
            ("signer", &[PathSegment::Key("grade".into())][..])
        );
    }

    /// The canonical value of `md` with a comment on each `(id, quote)`.
    fn commented(md: &str, comments: &[(&str, &str)]) -> serde_json::Value {
        let mut content = from_markdown(md).unwrap().content;
        for (id, quote) in comments {
            let start = content.text[..content.text.find(quote).unwrap()]
                .chars()
                .count();
            let end = start + quote.chars().count();
            content.anchors.push(Anchor::new(*id, start, end));
        }
        content.normalize();
        content.to_value()
    }

    const SUBJECT: &str = "Budget **review**\n\n| a | b |\n| --- | --- |\n| 10 | 20 |";

    fn commented_config() -> QuillConfig {
        QuillConfig::from_yaml(
            "\
quill:
  name: memo
  backend: typst
  version: 1.0.0
  description: Commented fields
schema:
  main:
    fields:
      subject:
        type: richtext
        shape: blocks
      note:
        type: text
      points:
        type: array
        items:
          type: richtext
      signer:
        type: object
        properties:
          line:
            type: richtext
  card:
    fields:
      line:
        type: richtext
",
        )
        .expect("valid quill")
    }

    fn dropped(set: &FieldsSet) -> Vec<(&str, String)> {
        set.dropped_anchors
            .iter()
            .map(|a| (a.id.as_str(), a.path.to_string()))
            .collect()
    }

    /// The form that saves every field on submit, and then the edit: a string
    /// written over a commented value at any depth, a table's cell included,
    /// keeps the comment while its text is there, and the receipt names it,
    /// ready to place again, once it is not.
    #[test]
    fn a_string_set_over_a_commented_value_keeps_the_comment() {
        let config = commented_config();
        let mut doc = blank_doc();
        let mut plain = commented("a literal line", &[("c2", "line")]);
        plain["codec"] = "plain".into();
        let mut subject = commented(SUBJECT, &[("c1", "review")]);
        let table = &mut subject["islands"][0];
        table["id"] = "isl-7".into();
        let cell = table["slots"].as_object_mut().unwrap().values_mut().last();
        cell.unwrap()["anchors"] = serde_json::json!([{ "id": "c6", "start": 0, "end": 2 }]);
        let mut w = TypedWriter::new(&config, &mut doc);
        let landed = w
            .set_all([
                ("subject", subject),
                ("note", plain),
                (
                    "points",
                    serde_json::json!([
                        commented("first point", &[("c3", "first")]),
                        commented("second point", &[("c4", "second")]),
                    ]),
                ),
                (
                    "signer",
                    serde_json::json!({ "line": commented("Pam, chair", &[("c5", "chair")]) }),
                ),
            ])
            .unwrap();
        assert_eq!(landed, FieldsSet::default());

        let submitted = [
            ("subject", serde_json::json!(SUBJECT)),
            ("note", serde_json::json!("a literal line")),
            ("points", serde_json::json!(["first point", "second point"])),
            ("signer", serde_json::json!({ "line": "Pam, chair" })),
        ];
        let before = w.doc.clone();
        assert_eq!(w.set_all(submitted).unwrap(), FieldsSet::default());
        assert_eq!(*w.doc, before);

        let set = w
            .set_all([
                ("subject", serde_json::json!(format!("New.\n\n{SUBJECT}"))),
                ("note", serde_json::json!("a line")),
                ("points", serde_json::json!(["new", "the second point"])),
                ("signer", serde_json::json!({ "line": "Pam" })),
            ])
            .unwrap();
        assert_eq!(
            dropped(&set),
            [
                ("c3", "main.points[0]".to_string()),
                ("c5", "main.signer.line".to_string())
            ]
        );
        w.set("signer", serde_json::json!({ "line": "Pam, chair" }))
            .unwrap();
        let placed = w.doc.reattach(&set.dropped_anchors, &Default::default());
        assert_eq!(
            placed.reattached.iter().map(|a| &*a.id).collect::<Vec<_>>(),
            ["c5"]
        );
    }

    /// An editor that writes a commented value back without the comments it
    /// cannot show loses none of them, and an anchor the batch moves to
    /// another field is not dropped. One that goes is named under its card.
    #[test]
    fn a_content_object_set_over_a_commented_value_keeps_the_comment() {
        let config = commented_config();
        let mut doc = blank_doc();
        let mut w = TypedWriter::new(&config, &mut doc);
        let stored = commented("one two", &[("c1", "two")]);
        let id = w
            .add_card("card", [("line", stored)], None, None)
            .unwrap()
            .id;
        let mut card = w.card(0).unwrap();
        let set = card.set("line", commented("one two three", &[])).unwrap();
        assert_eq!(set, FieldsSet::default());
        let line = card.card().payload().get("line").unwrap().as_json();
        assert_eq!(*line, commented("one two three", &[("c1", "two")]));
        let set = card.set("line", commented("one", &[])).unwrap();
        assert_eq!(dropped(&set), [("c1", "cards.card[0].line".to_string())]);
        assert_eq!(set.dropped_anchors[0].card_id.as_deref(), Some(&*id));

        let moved = commented("moved", &[("c2", "moved")]);
        w.set("subject", moved.clone()).unwrap();
        let moved = [
            ("subject", commented("", &[])),
            ("points", serde_json::json!([moved])),
        ];
        assert!(w.set_all(moved).unwrap().dropped_anchors.is_empty());
    }

    /// A writer that leaves out an `x-` island may never have seen it.
    #[test]
    fn a_value_set_without_a_stored_ext_island_is_refused() {
        let config = commented_config();
        let mut doc = blank_doc();
        let mut stored = from_markdown("before").unwrap().content;
        let island = Island::new("isl-x", IslandType::Ext("x-chart".into()));
        let insert = Change::new(vec![Step::Island(IslandStep::Insert {
            at: 6,
            island,
            block: None,
        })]);
        stored = apply(&stored, &insert).unwrap().content;
        let mut w = TypedWriter::new(&config, &mut doc);
        w.set("subject", stored.to_value()).unwrap();
        let before = w.doc.clone();
        for value in ["before".into(), commented("before", &[])] {
            let refused = w.set("subject", value).unwrap_err();
            assert_eq!(refused.code(), "edit::drops_ext_island");
        }
        assert_eq!(*w.doc, before);
        w.set("subject", serde_json::Value::Null).unwrap();
    }
}
