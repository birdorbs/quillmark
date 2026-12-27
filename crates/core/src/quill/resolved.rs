//! The resolved-value view: [`Quill::resolve`].
//!
//! For every declared field, the value the render projection would use and the
//! [`FieldSource`] it came from, cut through the same producer
//! (`super::compose::resolve_card_sourced`) the render plate cuts.

use indexmap::IndexMap;
use serde::Serialize;

use super::compose::resolve_card_sourced;
use super::{CalendarDate, CardSchema, Quill, QuillConfig};
use crate::{
    document::{Card, Document, TITLE_FIELD},
    value::QuillValue,
};

/// The source of the commitment ladder that produced a [`ResolvedField::value`].
/// Serializes lowercase (`"authored" | "default" | "blank"`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldSource {
    /// The authored value: the document's own content.
    Authored,
    /// The schema `default:` (or its content form for a content field).
    Default,
    /// The field's [`blank`](crate::quill::blank): its spelling of
    /// "explicitly nothing", and the render floor.
    Blank,
}

impl FieldSource {
    /// Height on the ladder: how strongly the value claims to be the real
    /// answer. Private, so [`join`](Self::join) is the ladder's only order — a
    /// consumer reads a source, it never compares two.
    fn commitment(self) -> u8 {
        match self {
            Self::Blank => 0,
            Self::Default => 1,
            Self::Authored => 2,
        }
    }

    /// The more committed of two sources. A namespace has no source of its own, so
    /// it reports the strongest one that contributed to it.
    pub(crate) fn join(self, other: Self) -> Self {
        if other.commitment() > self.commitment() {
            other
        } else {
            self
        }
    }
}

/// One resolved row: its `name`, the value the render projection would use, and
/// the [`FieldSource`] that value came from. A row carries its own name, so
/// declaration order is structural: an ordered array, not JSON key order. The
/// title a kind describes and the card body are siblings of the rows
/// ([`ResolvedDocumentCard::title`], [`ResolvedDocumentCard::body`]), never one of them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedField {
    pub name: String,
    pub value: QuillValue,
    pub source: FieldSource,
}

/// The document card's resolved rows in declaration order, plus its title row when
/// the document card describes a title and its body row when it enables a body.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedDocumentCard {
    pub title: Option<ResolvedField>,
    pub fields: Vec<ResolvedField>,
    pub body: Option<ResolvedField>,
}

/// One composable card's resolved rows, with its authored `kind` (an undeclared
/// one included, whose card carries its fields verbatim), its document-array
/// `index`, its title row when the kind describes a title, and its body row
/// when the kind enables a body.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedCard {
    pub kind: String,
    pub index: usize,
    pub title: Option<ResolvedField>,
    pub fields: Vec<ResolvedField>,
    pub body: Option<ResolvedField>,
}

/// The whole resolved-value view: the document card and every composable card.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resolved {
    #[serde(rename = "documentCard")]
    pub document_card: ResolvedDocumentCard,
    pub cards: Vec<ResolvedCard>,
}

impl Quill {
    /// The resolved-value view of `doc` against this quill's schema.
    ///
    /// For every declared field, the value [`compile_data`] emits into the plate:
    /// the two cut the *same* sourced ladder (`ladder_sourced`) over equal
    /// coerced input, so the value is the plate's by construction: tagged with
    /// the [`FieldSource`] it came from. Diagnostics stay
    /// [`Quill::validate`]'s; this view carries none.
    ///
    /// `today` is the render date, as [`compile_data`] takes it.
    ///
    /// [`compile_data`]: Quill::compile_data
    pub fn resolve(&self, doc: &Document, today: CalendarDate) -> Resolved {
        resolve_document(self.config(), doc, today)
    }
}

/// The producer behind [`Quill::resolve`] and
/// [`TypedReader::resolve`](crate::reader::TypedReader::resolve).
pub(crate) fn resolve_document(
    config: &QuillConfig,
    doc: &Document,
    today: CalendarDate,
) -> Resolved {
    let (title, fields, body) = resolve_card_fields(&config.document, doc.document_card(), today);
    let document_card = ResolvedDocumentCard {
        title,
        fields,
        body,
    };
    let cards = doc
        .cards()
        .iter()
        .enumerate()
        .map(|(index, card)| card_states(config, card, index, today))
        .collect();
    Resolved {
        document_card: document_card,
        cards,
    }
}

/// Resolve one card (document card or a schema-declared kind) into its ordered
/// [`ResolvedField`] rows, its title row (present iff the kind describes a
/// title) and its body row (present iff the kind enables a body). A title the
/// kind neither describes nor declares as a field has no row, since the plate
/// carries none.
///
/// Value and source come from the one shared resolver [`resolve_card_sourced`],
/// the same producer [`compile_data`] cuts for the plate. This layer only
/// re-cuts the **presentation order**: declared fields first in declaration
/// order, then undeclared authored fields in authored order.
///
/// [`compile_data`]: crate::quill::Quill::compile_data
fn resolve_card_fields(
    schema: &CardSchema,
    card: &Card,
    today: CalendarDate,
) -> (
    Option<ResolvedField>,
    Vec<ResolvedField>,
    Option<ResolvedField>,
) {
    let mut sourced: IndexMap<String, (QuillValue, FieldSource)> =
        resolve_card_sourced(schema, card, today);
    let title = match schema.fields.contains_key(TITLE_FIELD) {
        true => None,
        false => sourced.shift_remove(TITLE_FIELD),
    };
    let title = title
        .filter(|_| schema.title.is_some())
        .map(|(value, source)| ResolvedField {
            name: TITLE_FIELD.to_string(),
            value,
            source,
        });
    let mut fields = Vec::new();

    // Declared rows in schema declaration order. Every declared field is present
    // in the map (the resolver's ladder inserts each one) so the lookup holds.
    for (name, _field_schema) in &schema.fields {
        let (value, source) = sourced
            .get(name)
            .cloned()
            .expect("resolve_card_sourced emits every declared field");
        fields.push(ResolvedField {
            name: name.clone(),
            value,
            source,
        });
    }

    // Undeclared authored fields, under their NFC keys: the schema is a floor,
    // not an allowlist.
    for (name, (value, source)) in &sourced {
        if !schema.fields.contains_key(name) {
            fields.push(ResolvedField {
                name: name.clone(),
                value: value.clone(),
                source: *source,
            });
        }
    }

    let body = schema.body_enabled().then(|| body_state(card));
    (title, fields, body)
}

/// Resolve one composable card. A card whose kind names a schema resolves
/// through the ladder; a card whose kind names none carries its authored
/// fields verbatim: no coercion, no ladder, no `$body` row.
fn card_states(
    config: &QuillConfig,
    card: &Card,
    index: usize,
    today: CalendarDate,
) -> ResolvedCard {
    // The raw authored kind rides the entry even when it names no schema: the
    // card reports what it *claimed* to be.
    let kind = card.kind().unwrap_or_default().to_string();
    match card.kind().and_then(|k| config.card_kind(k)) {
        Some(schema) => {
            let (title, fields, body) = resolve_card_fields(schema, card, today);
            ResolvedCard {
                kind,
                index,
                title,
                fields,
                body,
            }
        }
        None => {
            // `to_index_map` drops `$` keys, so no body row either.
            let fields = card
                .payload()
                .to_index_map()
                .into_iter()
                .filter(|(name, _)| name != TITLE_FIELD)
                .map(|(name, value)| ResolvedField {
                    name,
                    value,
                    source: FieldSource::Authored,
                })
                .collect();
            ResolvedCard {
                kind,
                index,
                title: None,
                fields,
                body: None,
            }
        }
    }
}

/// The body row (`name: "body"`). The value is byte-identical to the plate's
/// `$body` (canonical Content-JSON of the card body). A body has no `default:`
/// value, so its source is only ever [`Authored`](FieldSource::Authored)
/// (non-blank) or [`Blank`](FieldSource::Blank) (blank).
fn body_state(card: &Card) -> ResolvedField {
    let value = QuillValue::from_json(card.body().to_value());
    let source = if card.body().is_blank() {
        FieldSource::Blank
    } else {
        FieldSource::Authored
    };
    ResolvedField {
        name: "body".to_string(),
        value,
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::quill::{quill_from_yaml, test_date, text};

    fn parse(md: &str) -> Document {
        Document::parse(md).expect("document should parse").document
    }

    /// Look up a resolved row by name: rows are an ordered array.
    fn row<'a>(fields: &'a [ResolvedField], name: &str) -> &'a ResolvedField {
        fields
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no row `{name}`"))
    }

    const QUILL: &str = r#"
quill:
  name: fs_test
  version: "1.0.0"
  backend: typst
  description: Field-state tests
schema:
  document:
    body:
    fields:
      title:
        type: text
      status:
        type: text
        default: draft
      notes:
        type: text
      intro:
        type: richtext
        shape: blocks
        default: "**hi**"
      recipients:
        type: array
        items:
          type: object
          properties:
            name: { type: text }
  note:
    body:
    fields:
      author:
        type: text
      tag:
        type: text
"#;

    #[test]
    fn sources_are_authored_default_or_blank_and_a_null_is_absent() {
        let quill = quill_from_yaml(QUILL);
        for status in ["", "status:\n"] {
            let doc = parse(&format!(
                "# Hello\n\n~~~yaml\n$quill: fs_test@1.0\n{status}~~~\n"
            ));
            let states = quill.resolve(&doc, test_date());
            for (name, source, value) in [
                ("title", FieldSource::Authored, "Hello"),
                ("status", FieldSource::Default, "draft"),
                ("notes", FieldSource::Blank, ""),
            ] {
                let r = row(&states.document_card.fields, name);
                assert_eq!(r.source, source, "{name}");
                assert_eq!(r.value.as_json(), &text(value), "{name}");
            }

            // A richtext default is its content, as the plate carries it, not
            // the markdown it was declared as.
            let intro = row(&states.document_card.fields, "intro");
            let plate = quill.compile_data(&doc, test_date()).expect("compile");
            assert_eq!(intro.source, FieldSource::Default);
            assert!(intro.value.as_json().is_object());
            assert_eq!(intro.value.as_json(), &plate["intro"]);
        }
    }

    // Both projections cut the one shared ladder (`ladder_sourced`), but over
    // separately-conformed input: the render gate's fallible conform vs the
    // view's keep-raw `conform_card_render`. This pins that those two conform
    // paths agree on a gated document, plus the plate-build wiring (order, meta,
    // body) against the row view.

    #[test]
    fn every_row_is_byte_for_byte_with_compile_data() {
        let quill = quill_from_yaml(QUILL);
        let md = "~~~yaml\n$quill: fs_test@1.0\nintro: \"**bold**\"\nrecipients:\n  - name: Alice\n~~~\n\n\
                  Body prose here.\n\n\
                  # note ::\n\n~~~yaml\nauthor: Zed\n~~~\nNote body.\n";
        let doc = parse(md);
        let states = quill.resolve(&doc, test_date());
        let plate = quill.compile_data(&doc, test_date()).expect("compile");

        // Every declared document-card row equals its plate field; the body equals plate `$body`.
        for name in ["title", "status", "notes", "intro", "recipients"] {
            assert_eq!(
                row(&states.document_card.fields, name).value.as_json(),
                &plate[name],
                "main row `{name}` must be byte-for-byte with the plate"
            );
        }
        assert_eq!(
            states.document_card.body.as_ref().unwrap().value.as_json(),
            &plate["$body"]
        );

        // The card's declared rows equal its plate card; the body equals plate `$body`.
        let plate_card = &plate["$cards"][0];
        let card = &states.cards[0];
        for name in ["author", "tag"] {
            assert_eq!(
                row(&card.fields, name).value.as_json(),
                &plate_card[name],
                "card row `{name}` must be byte-for-byte with the plate"
            );
        }
        assert_eq!(
            card.body.as_ref().unwrap().value.as_json(),
            &plate_card["$body"]
        );
    }

    /// The wire consumers route on: `Quill.resolve` exposes it through the Wasm
    /// surface, whose TS union carries the same three source spellings.
    #[test]
    fn a_row_serializes_as_its_name_value_and_source_token() {
        for (source, token) in [
            (FieldSource::Authored, "authored"),
            (FieldSource::Default, "default"),
            (FieldSource::Blank, "blank"),
        ] {
            let state = ResolvedField {
                name: "x".to_string(),
                value: QuillValue::from_json(serde_json::json!("v")),
                source,
            };
            assert_eq!(
                serde_json::to_value(&state).unwrap(),
                serde_json::json!({ "name": "x", "value": "v", "source": token })
            );
        }
    }
}
