//! The whole-document revise: a markdown write that keeps what markdown cannot
//! spell.

use quillmark_content::carry::carry_anchors;
use quillmark_content::change::{ApplyError, apply};
use quillmark_content::diff;
use quillmark_content::model::Content;
use serde_json::Value as JsonValue;
use std::collections::{HashMap, HashSet};

use super::align::{Pairing, Slot, align};
use super::anchors::{AnchorSelector, content_of};
use super::assemble::{CardSource, title_of_heading};
use super::card_id::{self, is_card_id, reminted_warning};
use super::edit::EditError;
use super::emit::{canonical_content, emit_payload_fields};
use super::write::keeps_ext_islands;
use super::{Card, Codec, Document, Parsed, Revising, TITLE_FIELD, dropped_constructs};
use crate::error::{Diagnostic, ParseError, Severity};
use crate::path::DocPath;
use crate::value::QuillValue;
use quillmark_content::anchors::anchor_contexts;
use quillmark_content::model::Content as ContentModel;

impl Revising {
    /// The parse with each markdown string a `richtext` field of `config`
    /// holds rewritten as the field's shape reads it
    /// ([`admitting`](quillmark_content::markdown::admitting)), so the revise
    /// imports what the conform after it would.
    pub(crate) fn admitting(mut self, config: &crate::quill::QuillConfig) -> Self {
        let document = &mut self.parsed.document;
        admit_card(&mut document.main, Some(&config.main));
        for card in &mut document.cards {
            let schema = card.kind().and_then(|kind| config.card_kind(kind));
            admit_card(card, schema);
        }
        self
    }
}

fn admit_card(card: &mut Card, schema: Option<&crate::quill::CardSchema>) {
    let Some(schema) = schema else {
        return;
    };
    for (name, value) in card.payload_mut().fields_mut() {
        let Some(schema) = schema.fields.get(name) else {
            continue;
        };
        let mut json = value.as_json().clone();
        if admit_value(schema, &mut json) {
            *value = QuillValue::from_json(json);
        }
    }
}

/// Rewrite the markdown strings under `value` as `schema` shapes them, and
/// whether any changed.
fn admit_value(schema: &crate::quill::FieldSchema, value: &mut JsonValue) -> bool {
    use crate::quill::FieldType;
    match (&schema.r#type, value) {
        (FieldType::RichText { shape }, JsonValue::String(text)) => {
            match quillmark_content::markdown::admitting(text, shape.admit()) {
                std::borrow::Cow::Owned(read) if read != *text => {
                    *text = read;
                    true
                }
                _ => false,
            }
        }
        (_, JsonValue::Array(items)) => schema.items.as_deref().is_some_and(|item| {
            items
                .iter_mut()
                .fold(false, |changed, value| admit_value(item, value) | changed)
        }),
        (_, JsonValue::Object(map)) => {
            let cells = schema.properties.iter().flatten().chain(
                schema
                    .variants
                    .iter()
                    .flat_map(|variants| variants.values())
                    .flatten(),
            );
            cells.fold(false, |changed, (name, cell)| {
                map.get_mut(name)
                    .is_some_and(|value| admit_value(cell, value))
                    | changed
            })
        }
        _ => false,
    }
}

/// The receipt of [`Document::revise`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
#[must_use = "names the anchors the write dropped; read `.dropped_anchors` or bind it"]
pub struct DocumentRevised {
    /// Every anchor a stored card's body or content value holds that the card
    /// the revise aligned it to no longer holds at the same address, and every
    /// anchor of a card the revise removed, each as the selector
    /// [`Document::reattach`] takes, read off the stored value.
    pub dropped_anchors: Vec<AnchorSelector>,
    /// The parse warnings, then one `parse::dropped_construct` per construct
    /// dropped from a field revising a stored content value, each at its
    /// address in the revised document, and an `edit::content_apply` warning
    /// at each body or content value the revise leaves as stored because what
    /// the markdown spells for it does not validate.
    pub warnings: Vec<Diagnostic>,
    /// For each composable card of the revised document, the index of the
    /// stored card it revises, or `None` for an inserted card. A stored card no
    /// entry names was removed. Only cards of one kind pair, and a card
    /// revising a stored one holds its `$id`.
    pub from: Vec<Option<usize>>,
}

impl Document {
    /// Replace this document with `markdown`, keeping what the markdown cannot
    /// spell where it can be matched.
    ///
    /// An incoming composable card spelling a stored card's `$id` revises it,
    /// when both are of one kind; of several spelling one id, the one whose
    /// text most resembles the stored card's. The rest align to the stored
    /// cards left by kind and text similarity. A card revising a stored one
    /// holds its id whatever it spells. An inserted card keeps a valid `$id`
    /// no stored card holds, and mints one otherwise, with a
    /// `parse::card_id_reminted` warning where it spelled one. An aligned
    /// card's body, and each
    /// markdown string in a field where the stored field holds a content
    /// object, at any depth, by key in an object and by index in an array,
    /// revise as [`Card::revise`] does, so
    /// surviving anchors carry. A body or value whose revise does not
    /// validate keeps its stored value, with a warning. Everything else
    /// lands as the markdown spells it: scalars, `$quill`, `$seed`, YAML
    /// comments, inserted cards, and removed cards dropped.
    ///
    /// `$ext` lands as spelled. A card that omits it keeps the stored one when
    /// it is the main card, when it aligned by id or text, or when it aligned by
    /// position and the two documents' composable kind sequences are
    /// identical, so a card that merely sits where another was never takes
    /// that card's durable key.
    ///
    /// Schema-free: nothing conforms. A string that meets no stored content
    /// object rests as authored, and an over-nested one lands as given with
    /// its anchors reported dropped. The bound door is
    /// [`TypedWriter::revise_document`](crate::writer::TypedWriter::revise_document).
    ///
    /// Errors as [`Document::parse`] does, and then leaves `self` unchanged.
    pub fn revise(&mut self, markdown: &str) -> Result<DocumentRevised, ParseError> {
        let revising = Document::parse_revising(markdown)?;
        Ok(self.revise_parsed(revising))
    }

    /// [`revise`](Self::revise) from `revising`, whose cards hold the `$id`
    /// each spells or none, as [`Document::parse_revising`] leaves them.
    pub(crate) fn revise_parsed(&mut self, revising: Revising) -> DocumentRevised {
        let Revising {
            parsed:
                Parsed {
                    document: incoming,
                    mut warnings,
                },
            sources,
        } = revising;
        let Document { main, cards, .. } = incoming;
        let mut sources = sources.into_iter();

        let pairs = align_cards(&self.cards, &cards);
        let same_kinds = self
            .cards
            .iter()
            .map(Card::kind)
            .eq(cards.iter().map(Card::kind));

        let mut dropped_anchors = Vec::new();
        let mut moves = Moves::new();

        let main = revise_card(
            &self.main,
            main,
            &sources.next().unwrap_or_default(),
            (&DocPath::main(), &DocPath::main()),
            true,
            &mut warnings,
            &mut moves,
        );
        drop_report(
            &self.main,
            Some(&main),
            &DocPath::main(),
            &moves,
            &mut dropped_anchors,
        );

        let stored_ids: HashSet<String> = self
            .cards
            .iter()
            .filter_map(Card::id)
            .map(str::to_string)
            .collect();
        let mut revised_cards = Vec::with_capacity(cards.len());
        let mut kept = vec![None; self.cards.len()];
        for (j, mut card) in cards.into_iter().enumerate() {
            let at = DocPath::card(card.kind(), j);
            let source = sources.next().unwrap_or_default();
            let card = match pairs[j] {
                Some((i, pairing)) => {
                    kept[i] = Some(j);
                    let stored = &self.cards[i];
                    match stored.id() {
                        Some(id) => card.payload_mut().set_id(id),
                        None => card.payload_mut().remove_id(),
                    }
                    let carry_ext = matches!(pairing, Pairing::Id | Pairing::Text) || same_kinds;
                    let from = DocPath::card(stored.kind(), i);
                    let places = (&at, &from);
                    revise_card(
                        stored,
                        card,
                        &source,
                        places,
                        carry_ext,
                        &mut warnings,
                        &mut moves,
                    )
                }
                None => {
                    let nothing = Content::empty();
                    if let Some(title) = &source.title {
                        let _ = revise_body(&nothing, title, &at.title(), &mut warnings);
                    }
                    let _ = revise_body(&nothing, &source.body, &at.body(), &mut warnings);
                    if let Some(spelled) = card.id().map(str::to_string) {
                        if !is_card_id(&spelled) || stored_ids.contains(&spelled) {
                            warnings.push(reminted_warning(&spelled).with_path(at.to_string()));
                            card.payload_mut().remove_id();
                        }
                    }
                    card
                }
            };
            revised_cards.push(card);
        }
        let reminted = card_id::settle_written(&mut revised_cards, &stored_ids);
        card_id::report(&revised_cards, &reminted, &mut warnings);
        for (i, stored) in self.cards.iter().enumerate() {
            let at = DocPath::card(stored.kind(), i);
            let revised = kept[i].map(|j| &revised_cards[j]);
            drop_report(stored, revised, &at, &moves, &mut dropped_anchors);
        }
        for anchor in &mut dropped_anchors {
            anchor.card_id = self.card_id_at(&anchor.path).map(str::to_string);
        }

        self.main = main;
        self.cards = revised_cards;
        DocumentRevised {
            dropped_anchors,
            warnings,
            from: pairs.into_iter().map(|pair| pair.map(|(i, _)| i)).collect(),
        }
    }
}

/// For each of `incoming`'s composable cards, the card of `stored` it revises
/// and how they paired, or `None` for an inserted card.
pub(crate) fn align_cards(stored: &[Card], incoming: &[Card]) -> Vec<Option<(usize, Pairing)>> {
    let stored_texts: Vec<String> = stored.iter().map(card_text).collect();
    let incoming_texts: Vec<String> = incoming.iter().map(card_text).collect();
    align(
        &slots(stored, &stored_texts),
        &slots(incoming, &incoming_texts),
    )
}

fn slots<'a>(cards: &'a [Card], texts: &'a [String]) -> Vec<Slot<'a>> {
    cards
        .iter()
        .zip(texts)
        .map(|(card, text)| Slot {
            kind: card.kind().unwrap_or_default(),
            id: card.id(),
            text,
        })
        .collect()
}

/// The text alignment measures a card by: its title, fields and body as emitted. Its
/// `$` keys stay out, so a writer that omits `$ext` still spells the card the
/// stored one did.
fn card_text(card: &Card) -> String {
    let mut out = String::new();
    emit_payload_fields(&mut out, card.payload());
    out.push_str(&card.body_markdown());
    out
}

/// For each array a revise aligned, by its address in the stored document,
/// the index each stored item landed at, or `None` for a removed one.
type Moves = HashMap<DocPath, Vec<Option<usize>>>;

/// `incoming` with `stored`'s anchors carried onto its body and the content
/// in its fields, and `stored`'s `$ext` when `incoming` omits it and
/// `carry_ext`. The title and the body revise from `source`, their markdown.
/// `at` is the card's address in the revised document, `from` the stored card's.
fn revise_card(
    stored: &Card,
    mut incoming: Card,
    source: &CardSource,
    (at, from): (&DocPath, &DocPath),
    carry_ext: bool,
    warnings: &mut Vec<Diagnostic>,
    moves: &mut Moves,
) -> Card {
    if let (Some(markdown), Some(mut title)) = (&source.title, stored.title()) {
        let at = at.title();
        // A `#` line is markdown, whatever its title was read as before. The
        // kind that read it as plain still does where its words stand.
        let codec = title.codec;
        title.codec = quillmark_content::model::Codec::Rich;
        match revise_body(&title, markdown, &at, warnings) {
            Ok(Some(revised)) => {
                let mut revised = title_of_heading(revised).title;
                if revised.text == title.text && revised.is_plain() {
                    revised.codec = codec;
                }
                incoming.payload_mut().set_title(Some(&revised));
            }
            Ok(None) => {}
            Err(e) => {
                warnings.push(kept_warning(e, &at));
                incoming.payload_mut().set_title(Some(&title));
            }
        }
    } else if let (Some(held), Some(title)) = (
        stored.payload().title_value(),
        incoming.payload().title_value(),
    ) {
        let mut title = title.as_json().clone();
        if let JsonValue::String(text) = &mut title
            && held.as_json().is_object()
            && Codec::of_object(held.as_json()) == Codec::Richtext
        {
            let line = crate::quill::Shape::Line.admit();
            *text = quillmark_content::markdown::admitting(text, line).into_owned();
        }
        let places = (&at.title(), &from.title());
        revise_value(held.as_json(), &mut title, places, warnings, moves);
        incoming
            .payload_mut()
            .insert(TITLE_FIELD, QuillValue::from_json(title))
            .expect("the title was held");
    }

    let revised = revise_body(stored.body(), &source.body, &at.body(), warnings);
    let body = revised.and_then(|revised| match revised {
        Some(revised) => Ok(revised),
        None => {
            let carried = carry_anchors(stored.body(), incoming.body().clone());
            let mut lifted = quillmark_content::diff::align(stored.body(), carried);
            lifted.codec = stored.body().codec;
            lifted
                .validate()
                .map(|()| lifted)
                .map_err(ApplyError::Invalid)
        }
    });
    match body {
        Ok(body) => incoming.set_body(body),
        Err(e) => {
            warnings.push(kept_warning(e, &at.body()));
            incoming.set_body(stored.body().clone());
        }
    }

    for (name, value) in incoming.payload_mut().fields_mut() {
        if let Some(stored) = stored.payload().get(name) {
            let places = (&at.field(name), &from.field(name));
            revise_value(
                stored.as_json(),
                value.as_json_mut(),
                places,
                warnings,
                moves,
            );
        }
    }

    let from_one: Vec<String> = stored
        .payload()
        .from_one()
        .iter()
        .filter(|name| {
            let held = |card: &Card| card.payload().from_one_value(name).cloned();
            held(stored) == held(&incoming)
        })
        .cloned()
        .collect();
    incoming.payload_mut().set_from_one(from_one);

    if carry_ext && incoming.ext().is_none() {
        if let Some(ext) = stored.ext() {
            incoming.payload_mut().set_ext(ext.clone());
        }
    }
    incoming
}

/// `markdown` revising `stored` as [`Card::revise`] revises a value with no
/// base. `None` on an over-nested input, and the refusal where the markdown
/// imports to a value that does not validate.
fn revised(
    stored: &Content,
    markdown: &str,
) -> Result<Option<quillmark_content::diff::Revision>, ApplyError> {
    use quillmark_content::diff::{ReviseError, revise};
    match revise(stored, markdown) {
        Ok(revision) => Ok(Some(revision)),
        Err(ReviseError::Refused(e)) => Err(e),
        Err(ReviseError::Import(_)) => Ok(None),
    }
}

/// The warning for a value a revise leaves as stored because what the
/// markdown spells for it does not validate.
fn kept_warning(e: ApplyError, at: &DocPath) -> Diagnostic {
    let mut warning = EditError::change(e).to_diagnostic(Some(at.clone()));
    warning.severity = Severity::Warning;
    warning
}

/// `source`, a title or body the parse read with its tokens unresolved, revising
/// `stored`: [`revised`], and a `parse::dropped_construct` at `at` for each
/// tag the parse did not report.
fn revise_body(
    stored: &Content,
    source: &str,
    at: &DocPath,
    warnings: &mut Vec<Diagnostic>,
) -> Result<Option<Content>, ApplyError> {
    let Some(revision) = revised(stored, source)? else {
        return Ok(None);
    };
    let tags = revision
        .warnings
        .into_iter()
        .filter(|w| w.construct.is_held_tag())
        .collect();
    warnings.extend(dropped_constructs(tags, Some(at)));
    Ok(Some(revision.content))
}

/// Revise each string in `incoming` that sits where `stored` holds a content
/// object, by key in an object and by [aligned](align_items) item in an array,
/// into the content it imports under that object's codec with `stored`'s
/// anchors carried.
fn revise_value(
    stored: &JsonValue,
    incoming: &mut JsonValue,
    (at, from): (&DocPath, &DocPath),
    warnings: &mut Vec<Diagnostic>,
    moves: &mut Moves,
) {
    if canonical_content(stored).is_some() {
        let JsonValue::String(text) = incoming else {
            return;
        };
        let Some(base) = Content::from_value_lenient(stored)
            .ok()
            .map(|read| read.content)
        else {
            return;
        };
        let revision = match revised(&base, text) {
            Ok(Some(revision)) => revision,
            Ok(None) => return,
            Err(e) => {
                warnings.push(kept_warning(e, at));
                *incoming = stored.clone();
                return;
            }
        };
        warnings.extend(dropped_constructs(revision.warnings, Some(at)));
        *incoming = revision.content.to_value();
        return;
    }
    match (stored, incoming) {
        (JsonValue::Object(stored), JsonValue::Object(incoming)) => {
            for (key, value) in incoming.iter_mut() {
                if let Some(stored) = stored.get(key) {
                    revise_value(
                        stored,
                        value,
                        (&at.field(key), &from.field(key)),
                        warnings,
                        moves,
                    );
                }
            }
        }
        (JsonValue::Array(stored), JsonValue::Array(incoming)) => {
            let pairs = align_items(stored, incoming);
            let mut landed = vec![None; stored.len()];
            for (j, value) in incoming.iter_mut().enumerate() {
                if let Some(i) = pairs[j] {
                    landed[i] = Some(j);
                    revise_value(
                        &stored[i],
                        value,
                        (&at.index(j), &from.index(i)),
                        warnings,
                        moves,
                    );
                }
            }
            moves.insert(from.clone(), landed);
        }
        _ => {}
    }
}

/// Land each content value of `landing`, what `given` commits, over the one
/// `stored` holds in its place, by key in an object and by
/// [aligned](align_items) item in an array: one `given` spells as a string as
/// [`Card::revise`] lands it, and one it spells as an object as
/// [`Edit::Replace`](super::Edit::Replace) does.
pub(crate) fn land_value(
    stored: &JsonValue,
    given: &JsonValue,
    landing: &mut JsonValue,
) -> Result<(), EditError> {
    if let Some(mut before) = content_of(stored) {
        let Some(after) = content_of(landing) else {
            return Ok(());
        };
        before.codec = after.codec;
        let landed = match given {
            JsonValue::String(_) => diff::revise_read(&before, after, &[]).map(|r| r.content),
            _ => diff::replace(&before, &after)
                .map_err(ApplyError::from)
                .and_then(|change| apply(&before, &change))
                .map(|applied| applied.content),
        }
        .map_err(EditError::change)?;
        keeps_ext_islands(&before, &landed)?;
        *landing = landed.to_value();
        return Ok(());
    }
    match (stored, landing) {
        (JsonValue::Object(stored), JsonValue::Object(landing)) => {
            for (key, landing) in landing {
                if let (Some(stored), Some(given)) = (stored.get(key), given.get(key)) {
                    land_value(stored, given, landing)?;
                }
            }
        }
        (JsonValue::Array(stored), JsonValue::Array(landing)) => {
            let pairs = align_items(stored, landing);
            for (j, (landing, pair)) in landing.iter_mut().zip(pairs).enumerate() {
                let given = given.as_array().map_or(Some(given), |items| items.get(j));
                if let (Some(i), Some(given)) = (pair, given) {
                    land_value(&stored[i], given, landing)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// For each item of `incoming`, the item of `stored` it revises, or `None` for
/// an inserted one: aligned by text as cards are, so an item inserted or
/// removed ahead of an edited one leaves it paired with its own stored item.
pub(crate) fn align_items(stored: &[JsonValue], incoming: &[JsonValue]) -> Vec<Option<usize>> {
    let stored_texts: Vec<String> = stored.iter().map(item_text).collect();
    let incoming_texts: Vec<String> = incoming.iter().map(item_text).collect();
    fn slots(texts: &[String]) -> Vec<Slot<'_>> {
        texts
            .iter()
            .map(|text| Slot {
                kind: "",
                id: None,
                text,
            })
            .collect()
    }
    align(&slots(&stored_texts), &slots(&incoming_texts))
        .into_iter()
        .map(|pair| pair.map(|(i, _)| i))
        .collect()
}

/// The text an item aligns by: a content object's projection, a string as
/// written, and every other value's leaves in order.
fn item_text(value: &JsonValue) -> String {
    fn walk(value: &JsonValue, out: &mut String) {
        if let Some(content) = canonical_content(value) {
            out.push_str(&super::Codec::of_object(value).project(&content));
            out.push('\n');
            return;
        }
        match value {
            JsonValue::String(text) => {
                out.push_str(text);
                out.push('\n');
            }
            JsonValue::Object(map) => {
                for (key, value) in map {
                    out.push_str(key);
                    out.push_str(": ");
                    walk(value, out);
                }
            }
            JsonValue::Array(items) => items.iter().for_each(|item| walk(item, out)),
            other => {
                out.push_str(&other.to_string());
                out.push('\n');
            }
        }
    }
    let mut out = String::new();
    walk(value, &mut out);
    out
}

/// Every anchor `stored` holds at `at` that `revised` does not hold there, in
/// the order [`Document::to_markdown_annotated`] lists anchors; all of them
/// when the card was removed.
fn drop_report(
    stored: &Card,
    revised: Option<&Card>,
    at: &DocPath,
    moves: &Moves,
    out: &mut Vec<AnchorSelector>,
) {
    for (name, value) in stored.payload().iter() {
        let revised = revised
            .and_then(|card| card.payload().get(name))
            .map(QuillValue::as_json);
        drop_value(value.as_json(), revised, &at.field(name), moves, out);
    }
    drop_content(stored.body(), revised.map(Card::body), &at.body(), out);
}

/// [`drop_report`] over a field's value: each content object in `stored`, at
/// any depth, against what `revised` holds at its place, an array item's
/// place the one `moves` names for it. A content object
/// stored out of canonical order counts too, though a revise lands over it as
/// authored rather than rebasing it.
fn drop_value(
    stored: &JsonValue,
    revised: Option<&JsonValue>,
    at: &DocPath,
    moves: &Moves,
    out: &mut Vec<AnchorSelector>,
) {
    if let Some(content) = content_of(stored) {
        if !anchor_contexts(&content).is_empty() {
            let revised = revised.and_then(content_of);
            drop_content(&content, revised.as_ref(), at, out);
        }
        return;
    }
    match stored {
        JsonValue::Object(map) => {
            for (key, value) in map {
                drop_value(
                    value,
                    revised.and_then(|r| r.get(key)),
                    &at.field(key),
                    moves,
                    out,
                );
            }
        }
        JsonValue::Array(items) => {
            let landed = moves.get(at);
            for (i, value) in items.iter().enumerate() {
                let place = landed.map_or(Some(i), |landed| landed[i]);
                let revised = place.and_then(|j| revised.and_then(|r| r.get(j)));
                drop_value(value, revised, &at.index(i), moves, out);
            }
        }
        _ => {}
    }
}

fn drop_content(
    stored: &ContentModel,
    revised: Option<&ContentModel>,
    at: &DocPath,
    out: &mut Vec<AnchorSelector>,
) {
    let held: HashSet<String> = revised.map_or_else(HashSet::new, |r| {
        anchor_contexts(r).into_iter().map(|c| c.id).collect()
    });
    out.extend(
        anchor_contexts(stored)
            .into_iter()
            .filter(|ctx| !held.contains(&ctx.id))
            .map(|ctx| AnchorSelector::new(ctx.id, at.clone(), ctx.quote, ctx.prefix, ctx.suffix)),
    );
}
