//! What a backend reads: a document typed by its quill.
//!
//! A [`Plate`] holds the value of everything a quill declares and nothing else.
//! An undeclared key and a card of an undeclared kind stay in the document.
//! Each value comes with its type, its schema and its two addresses: the plate
//! address a template and a region name it by, and the [`DocPath`] a diagnostic
//! does.

use indexmap::IndexMap;
use serde_json::Value as Json;

use crate::Content;
use crate::document::{BIBLIOGRAPHY_KEY, Card, Codec, Document, LABEL_KEY};
use crate::error::RenderError;
use crate::normalize::normalize_document;
use crate::path::DocPath;
use crate::quill::compose::{image_sources, ladder_sourced};
use crate::quill::validation::document_type_mismatch;
use crate::quill::{
    CalendarDate, CalendarDateTime, CardSchema, FieldSchema, FieldType, ImageRef, MATRIX_TITLE_KEY,
    Quill, QuillConfig, TITLE_KEY, VARIANT_DISCRIMINANT_KEY, image_ref,
};

/// A document typed by the quill it is rendered with, blank-filled: every
/// declared field is present.
#[derive(Debug, Clone, PartialEq)]
pub struct Plate<'q> {
    /// The document's `$quill`.
    pub quill: String,
    pub document: PlateCard<'q>,
    /// The cards of declared kinds, in document order.
    pub cards: Vec<PlateCard<'q>>,
    /// `Some` where the quill declares the slot, `""` where the document cites
    /// nothing.
    pub bibliography: Option<String>,
    /// Every card's kind, declared or not, which a [`DocPath`]'s card index
    /// counts over.
    kinds: Vec<Option<String>>,
}

/// The document card, or a card of a declared kind.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateCard<'q> {
    pub schema: &'q CardSchema,
    /// `""` for the document card, else `$cards.<kind>.<n>`, `n` counting the
    /// cards of that kind.
    pub address: String,
    pub path: DocPath,
    /// What a reference names the card by. `None` on the document card.
    pub label: Option<String>,
    /// `Some` where the kind declares `title:`. A kind with a field named
    /// `title` has it in [`fields`](Self::fields).
    pub title: Option<Slot>,
    /// Each declared field: the ones the document writes in its order, then the
    /// rest in declaration order.
    pub fields: Vec<Field<'q>>,
    /// `Some` where the kind declares `body:`.
    pub body: Option<Slot>,
}

/// A card's title or body.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub address: String,
    pub path: DocPath,
    pub content: Content,
}

/// A declared field's value, at any depth: a card's, a property, a variant's
/// field, a matrix column or an array's element.
#[derive(Debug, Clone, PartialEq)]
pub struct Field<'q> {
    /// The last segment of [`address`](Self::address): the field's name, or an
    /// element's index.
    pub name: String,
    /// `subject`, `rows.0.org`, `$cards.note.1.on`.
    pub address: String,
    pub path: DocPath,
    pub schema: &'q FieldSchema,
    pub value: Value<'q>,
}

/// A value by its declared type. Exhaustive, so a type added here stops every
/// backend that does not answer for it from building.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'q> {
    /// An optional field nobody answered, whatever its type.
    None,
    Text(Content),
    RichText(Content),
    Integer(serde_json::Number),
    Number(serde_json::Number),
    Boolean(bool),
    /// A member, or `""` for the blank.
    Enum(String),
    /// An enum with `variants:`: the member, or `""`, and the fields it brings.
    /// The member's address is the field's with `.value` after it.
    Variant {
        chosen: String,
        fields: Vec<Field<'q>>,
    },
    /// `None` is the blank.
    Date(Option<CalendarDate>),
    DateTime(Option<CalendarDateTime>),
    Image(Option<ImageRef>),
    Array(Vec<Field<'q>>),
    Object(Vec<Field<'q>>),
    /// Every member of the roster in its order, held or not, then each item the
    /// document adds, in id order.
    Matrix(Vec<Member<'q>>),
}

/// A matrix's roster member, or an item the document adds to an open one.
#[derive(Debug, Clone, PartialEq)]
pub struct Member<'q> {
    pub id: String,
    /// The roster's title, or an added item's own.
    pub title: String,
    /// Whether the document holds it. An added item is held.
    pub held: bool,
    pub added: bool,
    pub address: String,
    pub path: DocPath,
    /// The columns, an added item's `title` before them. Empty where the member
    /// is not held.
    pub fields: Vec<Field<'q>>,
}

/// What a plate address below a card names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Node<'p, 'q> {
    Field(&'p Field<'q>),
    /// A variant's member, addressed as the field's `.value`.
    Chosen(&'p str),
    Member(&'p Member<'q>),
}

/// A content value and where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentAt<'p> {
    pub address: &'p str,
    pub path: &'p DocPath,
    pub content: &'p Content,
}

/// An attachment's name and the field, title or body that names it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageAt<'p> {
    pub address: &'p str,
    pub path: &'p DocPath,
    /// As written, which may be no key
    /// ([`is_key`](crate::attachment::is_key)).
    pub key: &'p str,
}

impl Quill {
    /// [`QuillConfig::plate`] on this quill's config.
    pub fn plate(&self, doc: &Document, today: CalendarDate) -> Result<Plate<'_>, RenderError> {
        self.config().plate(doc, today)
    }

    /// [`QuillConfig::plate_checked`] on this quill's config.
    pub fn plate_checked(
        &self,
        doc: &Document,
        today: CalendarDate,
    ) -> Result<Plate<'_>, RenderError> {
        self.config().plate_checked(doc, today)
    }
}

impl QuillConfig {
    /// Type `doc` by this quill: coerce, validate and normalize it, then fill
    /// each declared cell by the commitment ladder (`prose/INVARIANTS.md` § "The
    /// schema and the render"). An unanswered cell types fine; a value that will
    /// not coerce or validate is an error.
    ///
    /// `today` is the render date a [`TODAY`](crate::quill::TODAY) date reads as.
    pub fn plate(&self, doc: &Document, today: CalendarDate) -> Result<Plate<'_>, RenderError> {
        let normalized = normalize_document(self.coerce_and_validate(doc)?);
        let kinds: Vec<Option<String>> = normalized
            .cards()
            .iter()
            .map(|card| card.kind().map(str::to_string))
            .collect();

        let mut cards = Vec::new();
        for (index, card) in normalized.cards().iter().enumerate() {
            let Some(schema) = card.kind().and_then(|kind| self.card_kind(kind)) else {
                continue;
            };
            let kind = schema.name.as_str();
            let ordinal = kinds[..index]
                .iter()
                .filter(|k| k.as_deref() == Some(kind))
                .count();
            cards.push(plate_card(
                schema,
                card,
                today,
                format!("$cards.{kind}.{ordinal}"),
                DocPath::card(Some(kind), index),
            )?);
        }

        Ok(Plate {
            quill: normalized.quill_reference().to_string(),
            document: plate_card(
                &self.document,
                normalized.document_card(),
                today,
                String::new(),
                DocPath::document(),
            )?,
            cards,
            bibliography: self
                .bibliography
                .is_some()
                .then(|| normalized.bibliography().unwrap_or_default().to_string()),
            kinds,
        })
    }

    /// [`plate`](Self::plate) behind the `$quill` pairing check, which a
    /// session's first compile and each edit go through alike. `plate` stays
    /// for where no render follows and the pairing is the caller's to assert.
    pub fn plate_checked(
        &self,
        doc: &Document,
        today: CalendarDate,
    ) -> Result<Plate<'_>, RenderError> {
        self.check_quill_reference(doc)?;
        self.plate(doc, today)
    }
}

fn plate_card<'q>(
    schema: &'q CardSchema,
    card: &Card,
    today: CalendarDate,
    address: String,
    path: DocPath,
) -> Result<PlateCard<'q>, RenderError> {
    let below = |key: &str| match address.as_str() {
        "" => key.to_string(),
        card => format!("{card}.{key}"),
    };
    let mut title = None;
    let mut fields = Vec::new();
    for (name, (value, _)) in ladder_sourced(schema, &card.payload().to_index_map(), today) {
        let Some(field) = schema.declared_cell(&name) else {
            continue;
        };
        let key = schema.plate_key(&name);
        let (address, path, json) = (below(key), path.field(&name), value.as_json());
        if key == TITLE_KEY {
            title = Some(Slot {
                content: content(Codec::Richtext, json)
                    .ok_or_else(|| contradiction(field, json, &path))?,
                address,
                path,
            });
        } else {
            fields.push(typed(field, &name, address, path, json)?);
        }
    }
    let body = schema.body_enabled().then(|| Slot {
        address: below("$body"),
        path: path.body(),
        content: card.body().clone(),
    });
    Ok(PlateCard {
        schema,
        label: card.label().map(str::to_string),
        title,
        fields,
        body,
        address,
        path,
    })
}

fn typed<'q>(
    schema: &'q FieldSchema,
    name: &str,
    address: String,
    path: DocPath,
    json: &Json,
) -> Result<Field<'q>, RenderError> {
    Ok(Field {
        name: name.to_string(),
        value: typed_value(schema, &address, &path, json)?,
        address,
        path,
        schema,
    })
}

/// `json`, what the ladder holds for a value `schema` declares, by its type.
fn typed_value<'q>(
    schema: &'q FieldSchema,
    address: &str,
    path: &DocPath,
    json: &Json,
) -> Result<Value<'q>, RenderError> {
    if schema.optional && json.is_null() {
        return Ok(Value::None);
    }
    let contradicts = || contradiction(schema, json, path);
    if schema.is_variant_bearing() {
        let object = json.as_object().ok_or_else(contradicts)?;
        let chosen = object
            .get(VARIANT_DISCRIMINANT_KEY)
            .and_then(Json::as_str)
            .ok_or_else(contradicts)?;
        return Ok(Value::Variant {
            chosen: chosen.to_string(),
            fields: match schema.variant_fields(chosen) {
                Some(live) => typed_members(live, address, path, object)?,
                None => Vec::new(),
            },
        });
    }
    let value = match &schema.r#type {
        FieldType::Text { .. } => content(Codec::Text, json).map(Value::Text),
        FieldType::RichText { .. } => content(Codec::Richtext, json).map(Value::RichText),
        FieldType::Integer => json
            .as_number()
            .filter(|n| n.is_i64())
            .cloned()
            .map(Value::Integer),
        FieldType::Number => json.as_number().cloned().map(Value::Number),
        FieldType::Boolean => json.as_bool().map(Value::Boolean),
        FieldType::Enum { .. } => json.as_str().map(|s| Value::Enum(s.to_string())),
        FieldType::Date => match json.as_str() {
            Some("") => Some(Value::Date(None)),
            Some(s) => s.parse().ok().map(|date| Value::Date(Some(date))),
            None => None,
        },
        FieldType::DateTime => match json.as_str() {
            Some("") => Some(Value::DateTime(None)),
            Some(s) => CalendarDateTime::parse(s).map(|at| Value::DateTime(Some(at))),
            None => None,
        },
        FieldType::Image => match json.as_str() {
            Some("") => Some(Value::Image(None)),
            _ => image_ref(json).map(|image| Value::Image(Some(image))),
        },
        FieldType::Array => match (json.as_array(), &schema.items) {
            (Some(elements), Some(items)) => {
                let elements = elements.iter().enumerate().map(|(index, element)| {
                    typed(
                        items,
                        &index.to_string(),
                        format!("{address}.{index}"),
                        path.index(index),
                        element,
                    )
                });
                Some(Value::Array(elements.collect::<Result<_, _>>()?))
            }
            _ => None,
        },
        FieldType::Object => match (json.as_object(), &schema.properties) {
            (Some(object), Some(props)) => {
                Some(Value::Object(typed_members(props, address, path, object)?))
            }
            _ => None,
        },
        FieldType::Matrix { roster, .. } => match json.as_object() {
            Some(held) => Some(Value::Matrix(typed_matrix(
                schema, roster, address, path, held,
            )?)),
            None => None,
        },
    };
    value.ok_or_else(contradicts)
}

/// Each of `members` over its value in `object`. The ladder is total, so each
/// has one.
fn typed_members<'q>(
    members: &'q IndexMap<String, Box<FieldSchema>>,
    address: &str,
    path: &DocPath,
    object: &serde_json::Map<String, Json>,
) -> Result<Vec<Field<'q>>, RenderError> {
    members
        .iter()
        .map(|(name, schema)| {
            typed(
                schema,
                name,
                format!("{address}.{name}"),
                path.field(name),
                object.get(name).unwrap_or(&Json::Null),
            )
        })
        .collect()
}

fn typed_matrix<'q>(
    schema: &'q FieldSchema,
    roster: &'q IndexMap<String, String>,
    address: &str,
    path: &DocPath,
    held: &serde_json::Map<String, Json>,
) -> Result<Vec<Member<'q>>, RenderError> {
    let fields = |id: &str, cells: &Json| match (schema.matrix_member(id, cells), cells) {
        (Some(member), Json::Object(cells)) => typed_members(
            member.namespace_props().unwrap_or(schema.matrix_columns()),
            &format!("{address}.{id}"),
            &path.field(id),
            cells,
        ),
        _ => Err(contradiction(schema, cells, &path.field(id))),
    };
    let mut members = Vec::with_capacity(roster.len());
    for (id, title) in roster {
        let cells = held.get(id);
        members.push(Member {
            id: id.clone(),
            title: title.clone(),
            held: cells.is_some(),
            added: false,
            address: format!("{address}.{id}"),
            path: path.field(id),
            fields: cells.map_or(Ok(Vec::new()), |cells| fields(id, cells))?,
        });
    }
    for (id, cells) in held.iter().filter(|(id, _)| !roster.contains_key(*id)) {
        let fields = fields(id, cells)?;
        let title = fields.iter().find_map(|field| match &field.value {
            Value::Text(title) if field.name == MATRIX_TITLE_KEY => {
                Some(quillmark_content::markdown::to_plaintext(title))
            }
            _ => None,
        });
        members.push(Member {
            id: id.clone(),
            title: title.unwrap_or_default(),
            held: true,
            added: true,
            address: format!("{address}.{id}"),
            path: path.field(id),
            fields,
        });
    }
    Ok(members)
}

fn content(codec: Codec, json: &Json) -> Option<Content> {
    Some(codec.decode_value(json)?.ok()?.content)
}

/// The failure of a value validation admits and `schema` does not type, which
/// no document reaches.
fn contradiction(schema: &FieldSchema, json: &Json, path: &DocPath) -> RenderError {
    if cfg!(debug_assertions) {
        panic!(
            "`{path}` passed validation as {}: {json}",
            schema.r#type.as_str()
        );
    }
    RenderError::from_diag(document_type_mismatch(schema, json, path).to_diagnostic())
}

impl<'q> Plate<'q> {
    /// The document card, then each card.
    pub fn every_card(&self) -> impl Iterator<Item = &PlateCard<'q>> {
        std::iter::once(&self.document).chain(&self.cards)
    }

    /// Each card's kind as the document orders them, undeclared kinds included:
    /// what [`plate_addr_to_doc_path`](crate::region::plate_addr_to_doc_path)
    /// and its inverse count over.
    pub fn card_kinds(&self) -> Vec<Option<&str>> {
        self.kinds.iter().map(Option::as_deref).collect()
    }

    /// Every field at every depth, a container before what it holds.
    pub fn fields(&self) -> Vec<&Field<'q>> {
        let mut out = Vec::new();
        for card in self.every_card() {
            each_field(&card.fields, &mut |field| out.push(field));
        }
        out
    }

    /// Every content value, a blank one included: a card's title, its fields',
    /// then its body.
    pub fn contents(&self) -> Vec<ContentAt<'_>> {
        self.every_card().flat_map(PlateCard::contents).collect()
    }

    /// Every image reference: the ones a card's title draws, each field's, then
    /// the body's. Inside one field its `image` values come before the images
    /// its content draws.
    pub fn images(&self) -> Vec<ImageAt<'_>> {
        fn drawn<'p>(at: ContentAt<'p>, out: &mut Vec<ImageAt<'p>>) {
            out.extend(image_sources(at.content).map(|key| ImageAt {
                address: at.address,
                path: at.path,
                key,
            }));
        }
        let mut out = Vec::new();
        for card in self.every_card() {
            if let Some(title) = &card.title {
                drawn(title.at(), &mut out);
            }
            for field in &card.fields {
                let field = std::slice::from_ref(field);
                each_field(field, &mut |field| {
                    if let Value::Image(Some(image)) = &field.value {
                        out.push(ImageAt {
                            address: &field.address,
                            path: &field.path,
                            key: &image.src,
                        });
                    }
                });
                each_field(field, &mut |field| {
                    if let (Value::RichText(_), Some(at)) = (&field.value, field.content()) {
                        drawn(at, &mut out);
                    }
                });
            }
            if let Some(body) = &card.body {
                drawn(body.at(), &mut out);
            }
        }
        out
    }

    /// What the plate address `address` names below a card. `None` for a slot
    /// (`$title`, `$body`, `$bibliography`), and for an address this document
    /// does not fill: a card or element past the last, or a variant's field
    /// while another member is chosen.
    pub fn node(&self, address: &str) -> Option<Node<'_, 'q>> {
        self.every_card()
            .find_map(|card| node_in(&card.fields, address))
    }

    /// The plate as JSON, which [`compile_data`](QuillConfig::compile_data)
    /// answers. Each field sits at its name beside `$`-prefixed keys no field
    /// name can spell:
    ///
    /// ```json
    /// {
    ///   "$quill": "<ref>",
    ///   "$body": <content>,
    ///   "$cards": [{ "$kind": "<kind>", "$body": <content>, "$label": "<label>",
    ///                "$title": <content>, "<field>": <value>, ... }],
    ///   "$title": <content>,
    ///   "<field>": <value>, ...,
    ///   "$bibliography": "<BibTeX>"
    /// }
    /// ```
    ///
    /// A content is Content-JSON, a date its string, an enum with `variants:` its
    /// `value` beside the fields it brings, a matrix the members it holds, and an
    /// optional field nobody answered `null`.
    pub fn to_json(&self) -> Json {
        let mut map = serde_json::Map::new();
        map.insert("$quill".to_string(), self.quill.clone().into());
        if let Some(body) = &self.document.body {
            map.insert("$body".to_string(), body.content.to_value());
        }
        let cards = self.cards.iter().map(|card| {
            let mut map = serde_json::Map::new();
            map.insert("$kind".to_string(), card.schema.name.clone().into());
            if let Some(body) = &card.body {
                map.insert("$body".to_string(), body.content.to_value());
            }
            if let Some(label) = &card.label {
                map.insert(LABEL_KEY.to_string(), label.clone().into());
            }
            card.write_fields(&mut map);
            Json::Object(map)
        });
        map.insert("$cards".to_string(), cards.collect());
        self.document.write_fields(&mut map);
        if let Some(bibliography) = &self.bibliography {
            let works = Some(bibliography.as_str()).filter(|works| !works.is_empty());
            map.insert(BIBLIOGRAPHY_KEY.to_string(), works.into());
        }
        Json::Object(map)
    }
}

impl PlateCard<'_> {
    /// This card's share of [`Plate::contents`].
    pub fn contents(&self) -> Vec<ContentAt<'_>> {
        let mut out = Vec::new();
        out.extend(self.title.as_ref().map(Slot::at));
        each_field(&self.fields, &mut |field| out.extend(field.content()));
        out.extend(self.body.as_ref().map(Slot::at));
        out
    }

    fn write_fields(&self, map: &mut serde_json::Map<String, Json>) {
        if let Some(title) = &self.title {
            map.insert(TITLE_KEY.to_string(), title.content.to_value());
        }
        write_fields(&self.fields, map);
    }
}

impl Slot {
    fn at(&self) -> ContentAt<'_> {
        ContentAt {
            address: &self.address,
            path: &self.path,
            content: &self.content,
        }
    }
}

impl Field<'_> {
    fn content(&self) -> Option<ContentAt<'_>> {
        match &self.value {
            Value::Text(content) | Value::RichText(content) => Some(ContentAt {
                address: &self.address,
                path: &self.path,
                content,
            }),
            Value::None
            | Value::Integer(_)
            | Value::Number(_)
            | Value::Boolean(_)
            | Value::Enum(_)
            | Value::Variant { .. }
            | Value::Date(_)
            | Value::DateTime(_)
            | Value::Image(_)
            | Value::Array(_)
            | Value::Object(_)
            | Value::Matrix(_) => None,
        }
    }
}

impl Value<'_> {
    fn to_json(&self) -> Json {
        match self {
            Value::None => Json::Null,
            Value::Text(content) | Value::RichText(content) => content.to_value(),
            Value::Integer(n) | Value::Number(n) => n.clone().into(),
            Value::Boolean(b) => (*b).into(),
            Value::Enum(member) => member.clone().into(),
            Value::Variant { chosen, fields } => {
                let mut map = serde_json::Map::new();
                map.insert(VARIANT_DISCRIMINANT_KEY.to_string(), chosen.clone().into());
                write_fields(fields, &mut map);
                Json::Object(map)
            }
            Value::Date(date) => date.map(|d| d.to_string()).unwrap_or_default().into(),
            Value::DateTime(at) => at.map(|at| at.to_string()).unwrap_or_default().into(),
            Value::Image(None) => "".into(),
            Value::Image(Some(image)) => image.to_value(),
            Value::Array(elements) => elements.iter().map(|e| e.value.to_json()).collect(),
            Value::Object(fields) => fields_json(fields),
            Value::Matrix(members) => members
                .iter()
                .filter(|member| member.held)
                .map(|member| (member.id.clone(), fields_json(&member.fields)))
                .collect(),
        }
    }
}

fn fields_json(fields: &[Field<'_>]) -> Json {
    let mut map = serde_json::Map::new();
    write_fields(fields, &mut map);
    Json::Object(map)
}

fn write_fields(fields: &[Field<'_>], map: &mut serde_json::Map<String, Json>) {
    for field in fields {
        map.insert(field.name.clone(), field.value.to_json());
    }
}

fn each_field<'p, 'q>(fields: &'p [Field<'q>], f: &mut dyn FnMut(&'p Field<'q>)) {
    for field in fields {
        f(field);
        match &field.value {
            Value::Variant { fields, .. } | Value::Array(fields) | Value::Object(fields) => {
                each_field(fields, f)
            }
            Value::Matrix(members) => {
                for member in members {
                    each_field(&member.fields, f);
                }
            }
            Value::None
            | Value::Text(_)
            | Value::RichText(_)
            | Value::Integer(_)
            | Value::Number(_)
            | Value::Boolean(_)
            | Value::Enum(_)
            | Value::Date(_)
            | Value::DateTime(_)
            | Value::Image(_) => {}
        }
    }
}

fn node_in<'p, 'q>(fields: &'p [Field<'q>], address: &str) -> Option<Node<'p, 'q>> {
    /// What of `address` lies below `base`: `""` at `base` itself.
    fn below<'a>(base: &str, address: &'a str) -> Option<&'a str> {
        match address.strip_prefix(base)? {
            "" => Some(""),
            rest => rest.strip_prefix('.'),
        }
    }
    fields.iter().find_map(|field| {
        let rest = below(&field.address, address)?;
        if rest.is_empty() {
            return Some(Node::Field(field));
        }
        match &field.value {
            Value::Variant { chosen, .. } if rest == VARIANT_DISCRIMINANT_KEY => {
                Some(Node::Chosen(chosen))
            }
            Value::Variant { fields, .. } | Value::Array(fields) | Value::Object(fields) => {
                node_in(fields, address)
            }
            Value::Matrix(members) => {
                members
                    .iter()
                    .find_map(|member| match below(&member.address, address)? {
                        "" => Some(Node::Member(member)),
                        _ => node_in(&member.fields, address),
                    })
            }
            Value::None
            | Value::Text(_)
            | Value::RichText(_)
            | Value::Integer(_)
            | Value::Number(_)
            | Value::Boolean(_)
            | Value::Enum(_)
            | Value::Date(_)
            | Value::DateTime(_)
            | Value::Image(_) => None,
        }
    })
}
