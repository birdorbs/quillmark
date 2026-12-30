//! The authoring document: the values form lifted to the whole document, the
//! JSON a model reads and writes.

use serde_json::{Map as JsonMap, Value as JsonValue};

use super::schema::{AUTHORING_KIND_KEY, SchemaCodec, build_transform_schema};
use super::seed::own_reference;
use super::{CardSchema, FieldSchema, Quill, QuillConfig};
use crate::document::edit::{checked_label, resolve_field_write};
use crate::document::{
    BIBLIOGRAPHY_FIELD, Card, Document, EditError, LABEL_FIELD, Parsed, TITLE_FIELD,
    import_body_at, payload::as_title,
};
use crate::error::{Diagnostic, Severity};
use crate::path::DocPath;
use crate::reader::{Leaves, project_value};
use crate::value::QuillValue;

/// The code every structural refusal of [`Quill::from_authoring`] carries: a
/// value whose shape is not the authoring document's.
pub const AUTHORING_INVALID_SHAPE: &str = "authoring::invalid_shape";

impl QuillConfig {
    /// The JSON Schema of the authoring document:
    /// [`build_transform_schema`] under [`SchemaCodec::Text`].
    pub fn authoring_schema(&self) -> JsonValue {
        build_transform_schema(self, SchemaCodec::Text).into_json()
    }
}

impl Quill {
    /// `doc` as an authoring document: `{title, fields, body, bibliography, cards:
    /// [{kind, title, label, fields, body}]}`, every field in the values form
    /// ([`TypedReader::get`](crate::reader::TypedReader::get)) and every title
    /// and body as Markdown, a title under `fields` where the kind declares a
    /// field of that name. Sparse, as the values form is: an absent field stays absent, and a
    /// field stored as `null` exports absent.
    /// A field the schema does not declare, or any field of a card whose kind
    /// it does not declare, rides verbatim. `body` is present where the kind
    /// enables one or the card carries one; `cards` where the document has any.
    /// `$quill`, `$ext` and `$seed` never appear.
    ///
    /// A content leaf stored as a string passes as written, and one that
    /// decodes under neither encoding passes verbatim, so every document
    /// exports and importing the export stores the same values.
    pub fn to_authoring(&self, doc: &Document) -> JsonValue {
        let mut root = authoring_card(doc.document_card(), Some(&self.config.document));
        if let Some(text) = doc.bibliography() {
            root.insert(BIBLIOGRAPHY_FIELD.to_string(), text.into());
        }
        if !doc.cards().is_empty() {
            let cards = doc
                .cards()
                .iter()
                .map(|card| {
                    let kind = card.kind().unwrap_or_default();
                    let mut envelope = JsonMap::new();
                    envelope.insert(AUTHORING_KIND_KEY.to_string(), kind.into());
                    if let Some(label) = card.label() {
                        envelope.insert(LABEL_FIELD.to_string(), label.into());
                    }
                    envelope.extend(authoring_card(card, self.config.card_kind(kind)));
                    JsonValue::Object(envelope)
                })
                .collect();
            root.insert("cards".to_string(), JsonValue::Array(cards));
        }
        JsonValue::Object(root)
    }

    /// A document from an authoring document, conformed against this quill:
    /// the JSON twin of [`parse`](Self::parse). The document carries this
    /// quill's `$quill`; a `null` anywhere a value goes is absent. A title is
    /// read from `title` or from a field of that name, and one written as both
    /// is refused.
    ///
    /// Field values are stored as written and then conformed, so a value the
    /// schema refuses lands with a `conform::*` warning rather than failing
    /// the import, and [`validate`](Self::validate) reports the rest at its
    /// document-model path. The `warnings` carry a body's or a `richtext`
    /// field's dropped constructs and the conform diagnostics.
    ///
    /// Refused, with every error found, when the value is not the authoring
    /// document's shape ([`AUTHORING_INVALID_SHAPE`]), or when a name or kind
    /// cannot be stored (`edit::*`, as [`Card::store_field`] and
    /// [`Card::new`] refuse it).
    pub fn from_authoring(&self, value: &JsonValue) -> Result<Parsed, Vec<Diagnostic>> {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut document = Document::new(own_reference(&self.config));

        let Some(root) = expect_object(value, "", &mut errors) else {
            return Err(errors);
        };
        for key in root.keys() {
            if !matches!(
                key.as_str(),
                "title" | "fields" | "body" | BIBLIOGRAPHY_FIELD | "cards"
            ) {
                errors.push(shape_error(
                    &pointer("", key),
                    "is not an authoring document key; expected `title`, `fields`, `body`, \
                     `bibliography` or `cards`",
                ));
            }
        }
        let document_card = document.root_mut();
        let base = DocPath::document();
        let schema = Some(&self.config().document);
        fill_card(
            document_card,
            schema,
            root,
            &base,
            "",
            &mut errors,
            &mut warnings,
        );

        match root.get(BIBLIOGRAPHY_FIELD) {
            None | Some(JsonValue::Null) => {}
            Some(JsonValue::String(text)) => document
                .set_bibliography(Some(text), None)
                .expect("a write with no base is not refused"),
            Some(_) => errors.push(shape_error(
                &pointer("", BIBLIOGRAPHY_FIELD),
                "must be a string of BibTeX",
            )),
        }

        let cards = match root.get("cards") {
            None | Some(JsonValue::Null) => &[][..],
            Some(JsonValue::Array(cards)) => cards.as_slice(),
            Some(_) => {
                errors.push(shape_error("/cards", "must be an array of cards"));
                &[][..]
            }
        };
        for (index, value) in cards.iter().enumerate() {
            let at = format!("/cards/{index}");
            let Some(envelope) = expect_object(value, &at, &mut errors) else {
                continue;
            };
            for key in envelope.keys() {
                if !matches!(
                    key.as_str(),
                    AUTHORING_KIND_KEY | "title" | LABEL_FIELD | "fields" | "body"
                ) {
                    errors.push(shape_error(
                        &pointer(&at, key),
                        "is not a card key; expected `kind`, `title`, `label`, `fields` or \
                         `body`",
                    ));
                }
            }
            let Some(kind) = envelope.get(AUTHORING_KIND_KEY).and_then(JsonValue::as_str) else {
                errors.push(shape_error(
                    &pointer(&at, AUTHORING_KIND_KEY),
                    "must name the card's kind",
                ));
                continue;
            };
            let mut card = match Card::new(kind) {
                Ok(card) => card,
                Err(e) => {
                    errors.push(edit_error(&e, &DocPath::card(None, index)));
                    continue;
                }
            };
            match envelope.get(LABEL_FIELD) {
                None | Some(JsonValue::Null) => {}
                Some(JsonValue::String(label)) if label.is_empty() => {}
                Some(JsonValue::String(label)) => match checked_label(label.clone()) {
                    Ok(label) => card.payload_mut().set_label(Some(label)),
                    Err(e) => errors.push(edit_error(&e, &DocPath::card(Some(kind), index))),
                },
                Some(_) => errors.push(shape_error(&pointer(&at, LABEL_FIELD), "must be a string")),
            }
            let base = DocPath::card(Some(kind), index);
            let schema = self.config().card_kind(kind);
            fill_card(
                &mut card,
                schema,
                envelope,
                &base,
                &at,
                &mut errors,
                &mut warnings,
            );
            if let Err(e) = document.push_read_card(card) {
                errors.push(edit_error(&e, &base));
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }
        crate::document::card_id::settle(document.cards_vec_mut());
        let conformed = self
            .conform(&mut document)
            .map_err(|e| e.diagnostics().to_vec())?;
        warnings.extend(conformed);
        Ok(Parsed { document, warnings })
    }
}

/// One card's `title`, `fields` and `body` in the authoring form.
fn authoring_card(card: &Card, schema: Option<&CardSchema>) -> JsonMap<String, JsonValue> {
    let mut envelope = JsonMap::new();
    let mut fields = JsonMap::new();
    let own_title = schema.is_none_or(|s| !s.fields.contains_key(TITLE_FIELD));
    if own_title && let Some(title) = card.title_markdown() {
        envelope.insert(TITLE_FIELD.to_string(), title.into());
    }
    let authored = card.payload().fields_as(schema);
    for (name, value) in authored.iter().filter(|(_, v)| !v.as_json().is_null()) {
        if own_title && name == TITLE_FIELD && card.payload().title_value().is_some() {
            continue;
        }
        let value = match schema.and_then(|s| s.fields.get(name)) {
            Some(field) => project_value(
                name,
                value.as_json(),
                field,
                Leaves::Preserve,
                &mut Vec::new(),
            )
            .unwrap_or_else(|_| value.as_json().clone()),
            None => value.as_json().clone(),
        };
        fields.insert(name.clone(), value);
    }
    envelope.insert("fields".to_string(), JsonValue::Object(fields));
    let body = card.body_markdown();
    if schema.is_some_and(CardSchema::body_enabled) || !body.is_empty() {
        envelope.insert("body".to_string(), body.into());
    }
    envelope
}

/// Store an envelope's `title`, `fields` and `body` on `card`. `at` prefixes
/// the envelope's own keys in a shape error. A `title` among the fields is read
/// by `schema`, whose field may take its words literally, and the envelope's own
/// as markdown.
fn fill_card(
    card: &mut Card,
    schema: Option<&CardSchema>,
    envelope: &JsonMap<String, JsonValue>,
    base: &DocPath,
    at: &str,
    errors: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) {
    let fields_at = pointer(at, "fields");
    let fields = envelope.get("fields").filter(|v| !v.is_null());
    if let Some(fields) = fields.and_then(|f| expect_object(f, &fields_at, errors)) {
        for (name, value) in fields.iter().filter(|(_, v)| !v.is_null()) {
            if name.is_empty() {
                errors.push(shape_error(
                    &pointer(&fields_at, name),
                    "is an empty field name",
                ));
                continue;
            }
            let value = match super::cell(schema, name) {
                Some(field) if name == TITLE_FIELD => read_title(value, field, base, warnings),
                _ => QuillValue::from_json(value.clone()),
            };
            if let Err(e) = card.store_field(name, value) {
                errors.push(edit_error(&e, base));
            }
        }
    }
    match envelope.get(TITLE_FIELD) {
        None | Some(JsonValue::Null) => {}
        Some(_) if card.payload().get(TITLE_FIELD).is_some() => errors.push(shape_error(
            &pointer(at, TITLE_FIELD),
            "is written under `fields` too; keep one",
        )),
        Some(value @ JsonValue::String(_)) if as_title(value).is_some() => {
            let field = super::TitleCardSchema::plain();
            if let Err(e) = card.store_field(TITLE_FIELD, read_title(value, field, base, warnings))
            {
                errors.push(edit_error(&e, base));
            }
        }
        Some(_) => errors.push(shape_error(
            &pointer(at, TITLE_FIELD),
            "must be one line of Markdown",
        )),
    }
    match envelope.get("body") {
        None | Some(JsonValue::Null) => {}
        Some(JsonValue::String(markdown)) => {
            match import_body_at(markdown, &base.body(), warnings) {
                Ok(body) => card.set_body(body),
                Err(e) => errors.push(
                    Diagnostic::new(Severity::Error, e.to_string())
                        .with_code("edit::import".to_string())
                        .with_path(base.body().to_string()),
                ),
            }
        }
        Some(_) => errors.push(shape_error(
            &pointer(at, "body"),
            "must be a Markdown string",
        )),
    }
}

/// `value` as `field` reads a title, what it drops warned of. One the field
/// refuses stays as written, for conform to report.
fn read_title(
    value: &JsonValue,
    field: &FieldSchema,
    base: &DocPath,
    warnings: &mut Vec<Diagnostic>,
) -> QuillValue {
    let value = QuillValue::from_json(value.clone());
    match resolve_field_write(TITLE_FIELD, &value, field, base) {
        Ok((title, drops)) => {
            warnings.extend(drops);
            title
        }
        Err(_) => value,
    }
}

fn expect_object<'v>(
    value: &'v JsonValue,
    at: &str,
    errors: &mut Vec<Diagnostic>,
) -> Option<&'v JsonMap<String, JsonValue>> {
    let object = value.as_object();
    if object.is_none() {
        errors.push(shape_error(at, "must be an object"));
    }
    object
}

/// A shape refusal. The value it names never reached the document model, so
/// it carries no document-model path: its JSON Pointer into the authoring
/// document rides in `args.pointer`.
fn shape_error(at: &str, message: &str) -> Diagnostic {
    let message = if at.is_empty() {
        format!("The authoring document {message}")
    } else {
        format!("`{at}` {message}")
    };
    Diagnostic::new(Severity::Error, message)
        .with_code(AUTHORING_INVALID_SHAPE.to_string())
        .with_args([("pointer".to_string(), JsonValue::from(at))].into())
}

/// `parent` extended by `key`, escaped as RFC 6901 requires.
fn pointer(parent: &str, key: &str) -> String {
    format!("{parent}/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn edit_error(e: &EditError, base: &DocPath) -> Diagnostic {
    let diag = Diagnostic::new(Severity::Error, e.to_string())
        .with_code(e.code().to_string())
        .with_args(e.args());
    match e.doc_path(base) {
        Some(path) => diag.with_path(path.to_string()),
        None => diag,
    }
}
