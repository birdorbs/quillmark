//! Document seeding from a quill schema: one card per kind, carrying what the
//! kind's `seed:` names and nothing else, so the render layer supplies
//! `default`/blank. A card added to a document commits the document's `$seed`
//! overlay for its kind in place of the kind's own `seed:`.

use quillmark_content::model::Content;

use super::Quill;
use crate::document::{PayloadItem, TITLE_FIELD};
use crate::quill::{CardSchema, QuillConfig};
use crate::{
    document::{Card, Document, Payload, SeedOverlay},
    value::QuillValue,
    version::{QuillReference, Version, VersionSelector},
};

/// Build the seeded `(payload, body)` for one card schema under an optional
/// document [`SeedOverlay`], which replaces the kind's `seed:` whole. A field
/// commits that seed's value in declaration order, a present-null reading as
/// absent; the title commits its `$title`, whether or not the kind declares
/// one, into a field named `title` where the kind has it; the body commits its
/// `$body`, honored only when the kind enables bodies. A key naming no schema
/// field is never reached.
/// The `$quill` reference and the kind are attached by the caller.
///
/// Every seeded content field commits through [`seeded_rest`], the same strict
/// write the typed writer uses, so a seeded card is at rest from birth.
fn seed_parts(schema: &CardSchema, overlay: Option<&SeedOverlay>) -> (Payload, Content) {
    let seed = overlay.or(schema.seed.as_ref());
    let mut items: Vec<PayloadItem> = schema
        .fields
        .iter()
        .filter_map(|(name, field)| {
            let value = seed?.field_value(name)?;
            Some(PayloadItem::Field {
                key: name.clone(),
                value: seeded_rest(name, value, field),
            })
        })
        .collect();
    if !schema.fields.contains_key(TITLE_FIELD)
        && let Some(title) = schema.cell(TITLE_FIELD)
        && let Some(value) = seed.and_then(SeedOverlay::title_value)
    {
        items.push(PayloadItem::Field {
            key: TITLE_FIELD.to_string(),
            value: seeded_rest(TITLE_FIELD, value, title),
        });
    }

    let body = match seed.and_then(|seed| seed.body.as_ref()) {
        Some(seeded_body) if schema.body_enabled() => {
            crate::document::import_body(seeded_body).unwrap_or_else(|_| Content::empty())
        }
        _ => Content::empty(),
    };

    let mut payload = Payload::from_items(items);
    payload.lift_title();
    (payload, body)
}

/// The form a seeded value commits at: the strict write's, for a field whose
/// type tree bears a content leaf; verbatim for every other field (a scalar's
/// authored shorthand is the typed write's to canonicalize, and conform leaves
/// it alone). A value the strict write refuses stays authored, exactly as
/// conform leaves it.
fn seeded_rest(name: &str, value: &QuillValue, field: &crate::quill::FieldSchema) -> QuillValue {
    if !crate::quill::config::field_contains_content(field) {
        return value.clone();
    }
    crate::document::edit::resolve_field_write(name, value, field, &crate::path::DocPath::new())
        .map_or_else(|_| value.clone(), |(rest, _)| rest)
}

/// `$quill` reference for a document the quill creates: `name@MAJOR.MINOR`,
/// the series every later patch reads. Versionless if the configured version
/// is unparseable, which a loaded quill's never is.
pub(crate) fn own_reference(config: &QuillConfig) -> QuillReference {
    let selector = config
        .version
        .parse::<Version>()
        .map_or(VersionSelector::Any, |v| {
            VersionSelector::Minor(v.major, v.minor)
        });
    QuillReference::new(config.name.clone(), selector)
}

pub(crate) fn seed_document_card(quill: &Quill) -> Card {
    // The document card is never seeded: `$seed` keys range over composable
    // `card_kinds`, `document` is not one of them, and it declares no `seed:`.
    document_card_with(quill, None)
}

/// The document card committing `overlay`, as a kind's card commits its seed.
fn document_card_with(quill: &Quill, overlay: Option<&SeedOverlay>) -> Card {
    let (mut payload, body) = seed_parts(&quill.config().document, overlay);
    payload.set_quill(own_reference(quill.config()));
    // The root block carries the kind `document` alongside `$quill` (see the
    // markdown spec); set it so a seeded document card round-trips through
    // `to_markdown()` exactly as the parser emits it.
    payload.set_kind("document");
    Card::from_parts(payload, body)
}

pub(crate) fn seed_card_for_kind(
    quill: &Quill,
    card_kind: &str,
    overlay: Option<&SeedOverlay>,
) -> Option<Card> {
    let schema = quill.config().card_kind(card_kind)?;
    Some(new_card(schema, overlay))
}

/// [`seed_composable`], titled with the kind's label where the plate prints a
/// title and the seed names none. A blank `$title` names one, so it starts the
/// card untitled.
fn new_card(schema: &CardSchema, overlay: Option<&SeedOverlay>) -> Card {
    let mut card = seed_composable(schema, overlay);
    let seed = overlay.or(schema.seed.as_ref());
    let named = seed.is_some_and(|seed| seed.field_value(TITLE_FIELD).is_some());
    let label = schema.display_label();
    let fits = |field: &crate::quill::FieldSchema| {
        field
            .max
            .is_none_or(|max| label.chars().count() <= max as usize)
    };
    if !named && schema.declared_cell(TITLE_FIELD).is_some_and(fits) {
        card.payload_mut()
            .set_title(crate::document::payload::literal_title(&label).as_ref());
    }
    card
}

/// Seed a single composable card from its schema and an optional overlay (sets
/// its kind, never `$quill`).
fn seed_composable(schema: &CardSchema, overlay: Option<&SeedOverlay>) -> Card {
    let (mut payload, body) = seed_parts(schema, overlay);
    payload.set_kind(schema.name.clone());
    Card::from_parts(payload, body)
}

/// The empty document: [`Document::new`] under [`own_reference`], so no
/// caller spells `name@MAJOR.MINOR` to reach the document the authoring
/// contract binds.
pub(crate) fn empty_document(quill: &Quill) -> Document {
    Document::new(own_reference(quill.config()))
}

pub(crate) fn seed_document(quill: &Quill) -> Document {
    // A fresh document carries no `$seed`, so every kind seeds from its own.
    document_with(quill, |_| None)
}

/// The document card and one card per kind, each committing `overlay(schema)` in
/// place of its kind's `seed:`, else that seed, as [`seed_document`]'s do.
pub(crate) fn document_with(
    quill: &Quill,
    overlay: impl Fn(&CardSchema) -> Option<SeedOverlay>,
) -> Document {
    let document_card = document_card_with(quill, overlay(&quill.config().document).as_ref());
    let cards = quill
        .config()
        .card_kinds
        .iter()
        .map(|schema| match overlay(schema) {
            Some(overlay) => seed_composable(schema, Some(&overlay)),
            None => new_card(schema, None),
        })
        .collect();
    Document::from_parts(document_card, cards)
}

#[cfg(test)]
mod tests;
