//! Canonical **live** wire form of a [`Card`] for language-binding APIs.
//!
//! [`CardWire`] is the single, core-owned translation between a [`Card`] and the
//! flat `{ kind, payloadItems, … }` shape the WASM and Python bindings exchange,
//! so the field/comment/`$`-entry mapping lives in one place. Separate from the
//! versioned storage DTO (`document::dto`): `CardWire` is the current API shape
//! and evolves with the bindings, and coupling the two would chain their change
//! cadences.
//!
//! Nested comments are not represented here: they survive the Markdown and
//! storage round-trips, not this editable projection.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value as JsonValue};

use super::payload::{MetaKey, Payload, PayloadItem, TITLE_FIELD, trim_comment_text};
use super::{Card, EditError};
use crate::error::diag_args;
use crate::error::{Diagnostic, Severity};
use crate::value::QuillValue;
use crate::version::QuillReference;

/// One entry in a [`CardWire`]'s `payload_items`: a user field or a comment.
/// The `$` system entries are hoisted onto [`CardWire`] itself, never here.
/// `deny_unknown_fields` refuses a stale `fill` rather than commit the
/// placeholder beside it as an answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PayloadItemWire {
    /// A user-defined field.
    Field { key: String, value: JsonValue },
    /// A YAML comment line (text excludes the leading `#`).
    Comment {
        text: String,
        /// `true` for a trailing inline comment (`field: value # text`).
        #[serde(default)]
        inline: bool,
    },
}

/// Canonical live wire form of a [`Card`]. See the module docs.
///
/// Serializes to JS-facing camelCase (`payloadItems`); the snake_case
/// `payload_items` is also accepted on input for the Python binding.
/// `deny_unknown_fields` makes a stale flat `{ kind, fields }` shape fail
/// loudly rather than deserialize into an empty card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CardWire {
    /// The card's kind (e.g. `"endorsement"`); empty string when it has
    /// none. Kept non-optional to match the binding read shape.
    #[serde(default)]
    pub kind: String,
    /// A composable card's `$id`. Omitted on the document card, and on input for
    /// a card that mints one where it is placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The block's `$quill` reference string (`name@version`), present on the
    /// document card only. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quill: Option<String>,
    /// The card's title, one line of canonical Content-JSON. A markdown string
    /// is read as one. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<JsonValue>,
    /// The label a reference names the card by. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The block's opaque `$ext` map, if declared. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext: Option<JsonMap<String, JsonValue>>,
    /// The block's `$seed` map (keyed by card-kind), if declared. Present on
    /// the document card only. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<JsonMap<String, JsonValue>>,
    /// User fields and comments, in source order.
    #[serde(default, alias = "payload_items")]
    pub payload_items: Vec<PayloadItemWire>,
    /// The card body as canonical Content-JSON: the source-of-truth content
    /// model (a content object, `{text, blocks, containers, marks, anchors,
    /// islands, codec}`). The empty content when absent. A markdown string is
    /// also accepted on input (imported), so an LLM/markdown writer can hand a
    /// string here.
    ///
    /// The canonical form ([`Content::to_value`](quillmark_content::model::Content::to_value)),
    /// every empty key omitted. `payload_items` carries the stored bytes
    /// verbatim, which is its contract and why the binding types it `unknown`.
    ///
    /// No `body_markdown` projection rides this wire: delimiter safety makes
    /// `to_markdown` re-parse every rendered line, so the `exportMarkdown(body)`
    /// codec at the binding boundary does it on demand instead.
    #[serde(default)]
    pub body: JsonValue,
}

impl CardWire {
    /// A card block with no `$`-prefixed system metadata. `kind` is the empty
    /// string for a block declaring none. `body` is canonical Content-JSON, or
    /// a markdown string the reader imports.
    pub fn new(kind: String, body: JsonValue) -> Self {
        Self {
            kind,
            id: None,
            quill: None,
            title: None,
            label: None,
            ext: None,
            seed: None,
            payload_items: Vec::new(),
            body,
        }
    }
}

/// Failure converting a [`CardWire`] back into a [`Card`]. Building a card from
/// a wire is a mutator door, so a binding routes it as it routes the mutators.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum WireError {
    /// The `quill` string is not a valid `name@version` reference.
    #[error("invalid `quill` reference {value:?}: {reason}")]
    InvalidQuillReference { value: String, reason: String },
    /// A field, an `$ext`/`$seed` map, the body, or the item list as a whole
    /// violates an invariant the mutators enforce.
    #[error(transparent)]
    Edit(#[from] EditError),
}

impl WireError {
    /// The namespaced diagnostic `code`, one per violation and the same the
    /// addressed mutator onto it mints. Every code: `prose/references/diagnostic-codes.md`.
    pub fn code(&self) -> &'static str {
        match self {
            WireError::InvalidQuillReference { .. } => "parse::invalid_quill_reference",
            WireError::Edit(err) => err.code(),
        }
    }

    /// The [`Diagnostic`] a binding raises for this refusal, carrying
    /// [`code`](Self::code) and the facts its message interpolates. The card is
    /// not placed yet, so nothing anchors it: no `path` rides here.
    pub fn to_diagnostic(&self) -> Diagnostic {
        let diag =
            Diagnostic::new(Severity::Error, self.to_string()).with_code(self.code().to_string());
        match self {
            WireError::InvalidQuillReference { value, .. } => diag
                .with_args(diag_args! { "value" => value })
                .with_hint(crate::version::quill_ref_hint().to_string()),
            WireError::Edit(err) => diag.with_args(err.args()),
        }
    }
}

impl From<&Card> for CardWire {
    fn from(card: &Card) -> Self {
        let kind = card.kind().unwrap_or_default().to_string();
        let mut wire = CardWire::new(kind, card.body().to_value());
        wire.title = card.payload().title_value().map(|t| t.as_json().clone());
        wire.label = card.label().map(str::to_string);
        for item in card.payload().items() {
            match item {
                PayloadItem::Quill { reference } => wire.quill = Some(reference.to_string()),
                PayloadItem::Id { value } => wire.id = Some(value.clone()),
                PayloadItem::Meta {
                    key: MetaKey::Ext,
                    value,
                    ..
                } => wire.ext = Some(value.clone()),
                PayloadItem::Meta {
                    key: MetaKey::Seed,
                    value,
                    ..
                } => wire.seed = Some(value.clone()),
                PayloadItem::Field { key, value } => {
                    wire.payload_items.push(PayloadItemWire::Field {
                        key: key.clone(),
                        value: value.as_json().clone(),
                    })
                }
                PayloadItem::Comment { text, inline } => {
                    wire.payload_items.push(PayloadItemWire::Comment {
                        text: text.clone(),
                        inline: *inline,
                    })
                }
            }
        }
        wire
    }
}

impl TryFrom<CardWire> for Card {
    type Error = WireError;

    fn try_from(wire: CardWire) -> Result<Self, Self::Error> {
        let items = wire
            .payload_items
            .into_iter()
            .map(|item| match item {
                PayloadItemWire::Field { key, value } => {
                    super::edit::validate_field(&key, &value).map_err(|v| {
                        WireError::Edit(super::edit::edit_error_from_violation(&key, v))
                    })?;
                    let value = super::edit::canonical_field(&key, value)?;
                    Ok(PayloadItem::Field {
                        key,
                        value: QuillValue::from_json(value),
                    })
                }
                PayloadItemWire::Comment { text, inline } => Ok(PayloadItem::Comment {
                    text: trim_comment_text(text),
                    inline,
                }),
            })
            .collect::<Result<Vec<_>, WireError>>()?;

        // Applying each `$` entry through its setter keeps the canonical
        // `$quill < $id < $ext < $seed` ordering regardless of input order.
        let mut payload = Payload::from_items(items);
        payload.lift_title();
        if let Some(title) = wire.title.filter(|title| !title.is_null()) {
            if payload.get(TITLE_FIELD).is_some() {
                return Err(WireError::Edit(EditError::InvalidPayload(
                    super::edit::PayloadViolation::DuplicateField {
                        key: TITLE_FIELD.to_string(),
                    },
                )));
            }
            let title = title_from_wire(title)?;
            payload
                .insert(TITLE_FIELD, title)
                .map_err(|v| WireError::Edit(EditError::InvalidPayload(v)))?;
        }
        if let Some(value) = wire.quill {
            let reference = QuillReference::from_str(&value)
                .map_err(|reason| WireError::InvalidQuillReference { value, reason })?;
            payload.set_quill(reference);
        }
        payload.set_label(wire.label.map(super::edit::checked_label).transpose()?);
        // No check of the kind, and none on `$quill`/`$seed` above: all three are
        // positional and belong to `Unchecked::insert_card`
        // (`check_composable_placement`).
        if !wire.kind.is_empty() {
            payload.set_kind(wire.kind);
        }
        if let Some(id) = wire.id {
            payload.set_id(id);
        }
        let too_deep = |max| WireError::Edit(EditError::ValueTooDeep { max });
        if let Some(ext) = wire.ext {
            payload.set_ext(crate::value::depth_check_meta_map(ext, too_deep)?);
        }
        if let Some(seed) = wire.seed {
            payload.set_seed(crate::value::depth_check_meta_map(seed, too_deep)?);
        }
        super::edit::validate_payload(&payload)
            .map_err(|v| WireError::Edit(EditError::InvalidPayload(v)))?;
        let body = body_from_wire(&wire.body)?;
        Ok(Card::from_parts(payload, body))
    }
}

/// Check that a title can hold `title`, a [`CardWire::title`], and refuse it as
/// the typed write does. A string is markdown of one line.
fn title_from_wire(title: JsonValue) -> Result<QuillValue, WireError> {
    let title = QuillValue::from_json(title);
    let (title, _) = super::edit::resolve_field_write(
        TITLE_FIELD,
        &title,
        crate::quill::TitleCardSchema::plain(),
        &crate::path::DocPath::new(),
    )?;
    Ok(title)
}

/// Read a [`CardWire::body`] into a [`Content`](quillmark_content::model::Content) content. The body is the source
/// of truth and reads through the richtext codec whatever the schema declares,
/// so its accepted encodings are [`super::Codec::decode_field`]'s.
fn body_from_wire(body: &JsonValue) -> Result<quillmark_content::model::Content, WireError> {
    super::Codec::Richtext.decode_content(body).map_err(|e| {
        WireError::Edit(super::edit::field_decode(
            "$body",
            &[],
            super::Codec::Richtext,
            e,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    /// A content object rides the wire structurally and losslessly, so an
    /// `underline` with no markdown projection survives Card → wire → Card.
    #[test]
    fn card_wire_round_trips_content_field_losslessly() {
        let mut card = Card::new("note").unwrap();
        let mut content = quillmark_content::markdown::from_markdown("underlined intro")
            .unwrap()
            .content;
        content.marks.push(quillmark_content::model::Mark::new(
            0,
            10,
            quillmark_content::model::MarkKind::Underline,
        ));
        let json = content.to_value();
        let schema = crate::quill::FieldSchema::new(
            "intro".to_string(),
            crate::quill::FieldType::RichText {
                shape: crate::quill::Shape::Blocks,
            },
            None,
        );
        card.commit_field("intro", crate::value::QuillValue::from_json(json), &schema)
            .unwrap();

        let wire = CardWire::from(&card);
        let as_json = serde_json::to_value(&wire).unwrap();
        assert!(as_json["payloadItems"][0]["value"].is_object());

        let back = Card::try_from(wire).expect("wire → card");
        assert_eq!(back, card);
    }

    #[test]
    fn card_wire_round_trips_quill_fields_and_comment() {
        let mut payload = Payload::from_items(vec![
            PayloadItem::comment("a note"),
            PayloadItem::field("subject", QuillValue::from_json(json!("Hi"))),
            PayloadItem::field("count", QuillValue::from_json(json!(3))),
        ]);
        payload.set_quill("memo@1.2.3".parse().unwrap());
        payload.set_kind("document");
        let card = Card::from_parts(payload, crate::document::import_body("body text").unwrap());

        let wire = CardWire::from(&card);
        assert_eq!(wire.quill.as_deref(), Some("memo@1.2.3"));
        assert_eq!(wire.payload_items.len(), 3);

        let back = Card::try_from(wire).expect("wire → card");
        assert_eq!(back, card);
    }

    /// The wire JSON uses camelCase `payloadItems` and the `type`-tagged items.
    #[test]
    fn card_wire_json_shape() {
        let card = Card::try_from(CardWire {
            id: None,
            kind: "note".to_string(),
            quill: None,
            title: None,
            label: None,
            ext: None,
            seed: None,
            payload_items: vec![PayloadItemWire::Field {
                key: "x".to_string(),
                value: json!(1),
            }],
            body: JsonValue::Null,
        })
        .unwrap();
        let json = serde_json::to_value(CardWire::from(&card)).unwrap();
        assert_eq!(json["kind"], json!("note"));
        assert_eq!(json["payloadItems"][0]["type"], json!("field"));
        assert_eq!(json["payloadItems"][0]["key"], json!("x"));
        assert!(json.get("quill").is_none(), "absent quill is omitted");
    }

    /// A malformed `quill` string is a typed error, not a panic, and carries
    /// the code and grammar hint of every door that parses a reference.
    #[test]
    fn card_wire_rejects_bad_quill() {
        let err = Card::try_from(CardWire {
            id: None,
            kind: String::new(),
            quill: Some("@nope".to_string()),
            title: None,
            label: None,
            ext: None,
            seed: None,
            payload_items: Vec::new(),
            body: JsonValue::Null,
        })
        .unwrap_err();
        assert_eq!(err.code(), "parse::invalid_quill_reference");
        assert!(
            err.to_diagnostic().hint.is_some(),
            "every door that parses a `$quill` reference carries the grammar"
        );
    }

    #[test]
    fn card_wire_refuses_an_unknown_item_key() {
        let decode = |item: JsonValue| {
            serde_json::from_value::<CardWire>(json!({ "kind": "note", "payloadItems": [item] }))
        };
        let mut item = json!({ "type": "field", "key": "subject", "value": "Example" });
        assert!(decode(item.clone()).is_ok());
        item["fill"] = json!(true);
        assert!(decode(item).is_err());
    }

    /// The card wire is not an authored-lane door. Every `Card` a read hands
    /// back is a valid `CardInput`, so `body` takes the legacy payload spelling
    /// and decodes it as storage does.
    #[test]
    fn card_wire_body_decodes_storage_lane() {
        let legacy = json!({
            "islands": [],
            "lines": [{"containers": [], "kind": "heading", "level": 2}],
            "marks": [],
            "text": "hi",
        });
        let card = Card::try_from(CardWire::new(String::new(), legacy.clone()))
            .expect("the card wire decodes storage-lane");
        let storage = quillmark_content::model::Content::from_value_lenient(&legacy)
            .unwrap()
            .content;
        assert_eq!(card.body(), &storage);
    }
}
