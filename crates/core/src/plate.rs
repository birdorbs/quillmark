//! What a backend reads of a document: [`PlateData`], every declared field with
//! its value typed by the quill's schema and the addresses that name it.
//!
//! ```
//! use quillmark_core::plate::{PlateField, PlateValue};
//!
//! fn print(field: &PlateField<'_>, out: &mut String) {
//!     match &field.value {
//!         PlateValue::Unanswered => {}
//!         PlateValue::Content(content) => out.push_str(&content.text),
//!         PlateValue::Number(n) => out.push_str(&n.to_string()),
//!         PlateValue::Boolean(b) => out.push_str(if *b { "yes" } else { "no" }),
//!         PlateValue::Enum(member) => out.push_str(member),
//!         PlateValue::Date(date) => out.extend(date.map(|d| d.to_string())),
//!         PlateValue::DateTime(at) => out.extend(at.map(|t| t.date.to_string())),
//!         PlateValue::Image(image) => out.extend(image.as_ref().map(|i| i.alt.clone())),
//!         PlateValue::Bibliography(_) => {}
//!         PlateValue::Array(fields) | PlateValue::Object(fields) => {
//!             fields.iter().for_each(|f| print(f, out))
//!         }
//!         PlateValue::Variant { member, fields } => {
//!             print(member, out);
//!             fields.iter().for_each(|f| print(f, out));
//!         }
//!         PlateValue::Matrix(members) => {
//!             for member in members.iter().filter(|m| m.held) {
//!                 out.push_str(&member.title);
//!             }
//!         }
//!     }
//! }
//! ```

use serde_json::Value;

use crate::document::Codec;
use crate::error::{Diagnostic, RenderError, Severity};
use crate::path::DocPath;
use crate::quill::{
    BlockConstruct, CalendarDate, CalendarDateTime, CardSchema, FieldSchema, FieldType, ImageRef,
    MATRIX_TITLE_KEY, QuillConfig, VARIANT_DISCRIMINANT_KEY, image_ref,
};
use quillmark_content::model::{Content, IMAGE_SRC, IslandType};

/// One document as its quill's schema reads it: coerced, validated, and every
/// field nobody answered filled by its `default:` or its blank.
///
/// It holds what the quill declares and nothing else. A key or a card kind the
/// quill does not declare stays in the document, where
/// [`Quill::validate`](crate::quill::Quill::validate) warns of it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlateData<'a> {
    /// The document's `$quill` reference.
    pub quill: String,
    pub main: PlateCard<'a>,
    /// The cards of declared kinds, in document order.
    pub cards: Vec<PlateCard<'a>>,
    /// Every card's kind, an undeclared one's too: what an ordinal counts by.
    kinds: Vec<Option<String>>,
}

/// The main card, or one card of a declared kind.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlateCard<'a> {
    pub schema: &'a CardSchema,
    /// The plate address its fields extend: `""` for the main card, else
    /// `$cards.<kind>.<n>`, `n` counting the cards of its kind.
    pub address: String,
    pub path: DocPath,
    /// The fields the document wrote, in its order, then the rest of the
    /// declared ones.
    pub fields: Vec<PlateField<'a>>,
    /// `None` where the kind declares no `body:`.
    pub body: Option<PlateBody>,
}

/// A card's body.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlateBody {
    pub address: String,
    pub path: DocPath,
    pub content: Content,
}

/// One declared field, or one element of an array, and its value.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlateField<'a> {
    /// The address a plate names it by, and the one a
    /// [`RenderedRegion`](crate::region::RenderedRegion) placing it carries:
    /// `subject`, `rows.0.org`, `$cards.note.1.on`.
    pub address: String,
    /// The address a diagnostic about it carries.
    pub path: DocPath,
    pub schema: &'a FieldSchema,
    pub value: PlateValue<'a>,
}

/// A field's value.
///
/// Exhaustive on purpose: a backend that matches every variant stops compiling
/// when a field type is added, where a wildcard would print the new type wrong.
#[derive(Debug, Clone, PartialEq)]
pub enum PlateValue<'a> {
    /// An optional field (`type: <token>?`) nobody answered. The field's
    /// `schema` says which type it declares.
    Unanswered,
    /// `text` and `richtext`: [`FieldType`] carries the shape each declares.
    Content(Content),
    /// `integer` and `number`.
    Number(serde_json::Number),
    Boolean(bool),
    /// A member of the enum's `values:`, or `""`, its blank.
    Enum(String),
    /// `None` is the blank.
    Date(Option<CalendarDate>),
    /// `None` is the blank.
    DateTime(Option<CalendarDateTime>),
    /// `None` is the blank.
    Image(Option<ImageRef>),
    /// BibTeX source.
    Bibliography(String),
    /// The elements, addressed `<array>.<n>`.
    Array(Vec<PlateField<'a>>),
    /// A typed dictionary's properties.
    Object(Vec<PlateField<'a>>),
    /// An enum declaring `variants:`: the member chosen, a
    /// [`PlateValue::Enum`] at `<field>.value`, and the fields that member owns.
    Variant {
        member: Box<PlateField<'a>>,
        fields: Vec<PlateField<'a>>,
    },
    /// Every member of the roster in its order, held or not, then the items an
    /// open matrix's document added, in id order.
    Matrix(Vec<PlateMember<'a>>),
}

/// One member of a matrix.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlateMember<'a> {
    pub id: String,
    /// The roster's title, or the one an added item carries.
    pub title: String,
    /// Whether the document ticks it.
    pub held: bool,
    /// Whether the document added it beside the roster.
    pub added: bool,
    pub address: String,
    pub path: DocPath,
    /// A held member's columns, and an added item's `title`. Empty where the
    /// member is not held.
    pub fields: Vec<PlateField<'a>>,
}

/// A content value of a [`PlateData`], a field's or a body's.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct PlateContent<'p> {
    pub address: &'p str,
    pub path: &'p DocPath,
    pub content: &'p Content,
}

impl<'a> PlateData<'a> {
    /// The main card, then each other.
    pub fn all_cards(&self) -> impl Iterator<Item = &PlateCard<'a>> {
        std::iter::once(&self.main).chain(&self.cards)
    }

    /// Call `each` on every field of every card, a container ahead of the
    /// fields inside it.
    pub fn each_field<'p>(&'p self, each: &mut dyn FnMut(&'p PlateField<'a>)) {
        for card in self.all_cards() {
            each_in(&card.fields, each);
        }
    }

    /// The field at the plate address `address`. `None` for an address that
    /// names no field, a matrix member's and a body's included, and for one
    /// this document does not fill, such as an array index past its end.
    pub fn field(&self, address: &str) -> Option<&PlateField<'a>> {
        let mut found = None;
        self.each_field(&mut |field| {
            if field.address == address {
                found = Some(field);
            }
        });
        found
    }

    /// Every content value in document order, a card's fields ahead of its
    /// body.
    pub fn contents(&self) -> Vec<PlateContent<'_>> {
        let mut out = Vec::new();
        for card in self.all_cards() {
            each_in(&card.fields, &mut |field| {
                if let PlateValue::Content(content) = &field.value {
                    out.push(PlateContent {
                        address: &field.address,
                        path: &field.path,
                        content,
                    });
                }
            });
            out.extend(card.body.as_ref().map(|body| PlateContent {
                address: &body.address,
                path: &body.path,
                content: &body.content,
            }));
        }
        out
    }

    /// Every attachment key the document names, in document order, with the
    /// path of the field naming it: an `image` field's, and each image's inside
    /// a content value. What
    /// [`Attachments::resolve`](crate::attachment::Attachments::resolve) takes.
    pub fn images(&self) -> Vec<(&DocPath, &str)> {
        let mut out = Vec::new();
        for card in self.all_cards() {
            each_in(&card.fields, &mut |field| match &field.value {
                PlateValue::Image(Some(image)) => out.push((&field.path, image.src.as_str())),
                PlateValue::Content(content) => content_images(&field.path, content, &mut out),
                _ => {}
            });
            if let Some(body) = &card.body {
                content_images(&body.path, &body.content, &mut out);
            }
        }
        out
    }

    /// Every `bibliography` value that is not blank, in document order.
    pub fn bibliographies(&self) -> Vec<(&DocPath, &str)> {
        let mut out = Vec::new();
        self.each_field(&mut |field| {
            if let PlateValue::Bibliography(source) = &field.value
                && !source.trim().is_empty()
            {
                out.push((&field.path, source.as_str()));
            }
        });
        out
    }

    /// Every card's kind in document order, an undeclared one's too: what
    /// [`plate_addr_to_doc_path`](crate::region::plate_addr_to_doc_path) places
    /// a card address by.
    pub fn card_kinds(&self) -> Vec<Option<&str>> {
        self.kinds.iter().map(Option::as_deref).collect()
    }

    /// One [`backend::declined_construct`](crate::backend::declined_construct)
    /// per content value and construct of `declined`, what `backend` typesets
    /// nothing for.
    pub(crate) fn declined(&self, backend: &str, declined: &[BlockConstruct]) -> Vec<Diagnostic> {
        let mut diags = Vec::new();
        if declined.is_empty() {
            return diags;
        }
        for held in self.contents() {
            let counts = BlockConstruct::tally(held.content);
            for &construct in declined {
                let count = counts[construct as usize];
                if count > 0 {
                    diags.push(crate::backend::declined_construct(
                        backend, construct, count, held.path,
                    ));
                }
            }
        }
        diags
    }
}

fn each_in<'p, 'a>(fields: &'p [PlateField<'a>], each: &mut dyn FnMut(&'p PlateField<'a>)) {
    for field in fields {
        each(field);
        match &field.value {
            PlateValue::Array(fields) | PlateValue::Object(fields) => each_in(fields, each),
            PlateValue::Variant { member, fields } => {
                each(member);
                each_in(fields, each);
            }
            PlateValue::Matrix(members) => {
                for member in members {
                    each_in(&member.fields, each);
                }
            }
            PlateValue::Unanswered
            | PlateValue::Content(_)
            | PlateValue::Number(_)
            | PlateValue::Boolean(_)
            | PlateValue::Enum(_)
            | PlateValue::Date(_)
            | PlateValue::DateTime(_)
            | PlateValue::Image(_)
            | PlateValue::Bibliography(_) => {}
        }
    }
}

fn content_images<'p>(
    path: &'p DocPath,
    content: &'p Content,
    out: &mut Vec<(&'p DocPath, &'p str)>,
) {
    for island in &content.islands {
        if island.island_type == IslandType::Image
            && let Some(src) = island.props.get(IMAGE_SRC).and_then(Value::as_str)
            && !src.is_empty()
        {
            out.push((path, src));
        }
    }
}

type Object = serde_json::Map<String, Value>;

/// Type the plate JSON `data`, as
/// [`compile_data`](QuillConfig::compile_data) builds it under `config`. A
/// field `data` leaves out is left out, and a value of another shape than its
/// field declares is refused under `validation::type_mismatch`; the compile
/// builds neither.
pub(crate) fn read<'a>(
    config: &'a QuillConfig,
    data: &Value,
) -> Result<PlateData<'a>, RenderError> {
    let empty = Object::new();
    let data = data.as_object().unwrap_or(&empty);
    let mut kinds: Vec<Option<String>> = Vec::new();
    let mut cards = Vec::new();
    let held = data.get("$cards").and_then(Value::as_array);
    for (index, card) in held.into_iter().flatten().enumerate() {
        let kind = card.get("$kind").and_then(Value::as_str);
        if let (Some(kind), Some(card)) = (kind, card.as_object())
            && let Some(schema) = config.card_kind(kind)
        {
            let ordinal = kinds.iter().filter(|k| k.as_deref() == Some(kind)).count();
            cards.push(read_card(
                schema,
                card,
                format!("$cards.{kind}.{ordinal}"),
                DocPath::card(Some(kind), index),
            )?);
        }
        kinds.push(kind.map(str::to_string));
    }
    Ok(PlateData {
        quill: data
            .get("$quill")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        main: read_card(&config.main, data, String::new(), DocPath::main())?,
        cards,
        kinds,
    })
}

fn read_card<'a>(
    schema: &'a CardSchema,
    card: &Object,
    address: String,
    path: DocPath,
) -> Result<PlateCard<'a>, RenderError> {
    let at = |key: &str| match address.as_str() {
        "" => key.to_string(),
        card => format!("{card}.{key}"),
    };
    let fields = card
        .iter()
        .filter_map(|(key, value)| Some((key, schema.fields.get(key)?, value)))
        .map(|(key, field, value)| read_field(field, value, at(key), path.field(key)))
        .collect::<Result<_, _>>()?;
    let body = card
        .get("$body")
        .filter(|_| schema.body_enabled())
        .map(|body| {
            Ok::<_, RenderError>(PlateBody {
                address: at("$body"),
                path: path.body(),
                content: read_content(Codec::Richtext, body)
                    .ok_or_else(|| mismatch(&path.body(), "richtext"))?,
            })
        })
        .transpose()?;
    Ok(PlateCard {
        schema,
        address,
        path,
        fields,
        body,
    })
}

fn read_content(codec: Codec, value: &Value) -> Option<Content> {
    Some(codec.decode_value(value)?.ok()?.content)
}

fn read_field<'a>(
    schema: &'a FieldSchema,
    value: &Value,
    address: String,
    path: DocPath,
) -> Result<PlateField<'a>, RenderError> {
    let typed = if value.is_null() {
        PlateValue::Unanswered
    } else {
        read_value(schema, value, &address, &path)?
            .ok_or_else(|| mismatch(&path, schema.r#type.as_str()))?
    };
    Ok(PlateField {
        address,
        path,
        schema,
        value: typed,
    })
}

/// `None` where `value` does not read as `schema` declares.
fn read_value<'a>(
    schema: &'a FieldSchema,
    value: &Value,
    address: &str,
    path: &DocPath,
) -> Result<Option<PlateValue<'a>>, RenderError> {
    let read_all = |declared: &'a indexmap::IndexMap<String, Box<FieldSchema>>, held: &Object| {
        read_members(declared, held, address, path)
    };
    if schema.is_variant_bearing() {
        let Some(held) = value.as_object() else {
            return Ok(None);
        };
        let member = held
            .get(VARIANT_DISCRIMINANT_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default();
        let fields = match schema.variant_fields(member) {
            Some(declared) => read_all(declared, held)?,
            None => Vec::new(),
        };
        return Ok(Some(PlateValue::Variant {
            member: Box::new(PlateField {
                address: format!("{address}.{VARIANT_DISCRIMINANT_KEY}"),
                path: path.field(VARIANT_DISCRIMINANT_KEY),
                schema,
                value: PlateValue::Enum(member.to_string()),
            }),
            fields,
        }));
    }
    // A date's blank is `""`; any other string parses or is refused.
    fn dated<T: std::str::FromStr>(value: &Value) -> Option<Option<T>> {
        match value.as_str()? {
            "" => Some(None),
            s => s.parse().ok().map(Some),
        }
    }
    Ok(match &schema.r#type {
        FieldType::Text { .. } => read_content(Codec::Text, value).map(PlateValue::Content),
        FieldType::RichText { .. } => read_content(Codec::Richtext, value).map(PlateValue::Content),
        FieldType::Number | FieldType::Integer => {
            value.as_number().cloned().map(PlateValue::Number)
        }
        FieldType::Boolean => value.as_bool().map(PlateValue::Boolean),
        FieldType::Enum { .. } => value.as_str().map(|s| PlateValue::Enum(s.to_string())),
        FieldType::Date => dated(value).map(PlateValue::Date),
        FieldType::DateTime => dated(value).map(PlateValue::DateTime),
        FieldType::Image => match value.as_str() {
            Some("") => Some(PlateValue::Image(None)),
            _ => image_ref(value).map(|image| PlateValue::Image(Some(image))),
        },
        FieldType::Bibliography => value
            .as_str()
            .map(|s| PlateValue::Bibliography(s.to_string())),
        FieldType::Array => match (value.as_array(), &schema.items) {
            (Some(elements), Some(items)) => Some(PlateValue::Array(
                elements
                    .iter()
                    .enumerate()
                    .map(|(n, element)| {
                        read_field(items, element, format!("{address}.{n}"), path.index(n))
                    })
                    .collect::<Result<_, _>>()?,
            )),
            _ => None,
        },
        FieldType::Object => match (value.as_object(), schema.namespace_props()) {
            (Some(held), Some(declared)) => Some(PlateValue::Object(read_all(declared, held)?)),
            _ => None,
        },
        FieldType::Matrix { .. } => match value.as_object() {
            Some(held) => Some(PlateValue::Matrix(read_matrix(
                schema, held, address, path,
            )?)),
            None => None,
        },
    })
}

fn read_members<'a>(
    declared: &'a indexmap::IndexMap<String, Box<FieldSchema>>,
    held: &Object,
    address: &str,
    path: &DocPath,
) -> Result<Vec<PlateField<'a>>, RenderError> {
    declared
        .iter()
        .filter_map(|(name, field)| Some((name, field, held.get(name)?)))
        .map(|(name, field, value)| {
            read_field(field, value, format!("{address}.{name}"), path.field(name))
        })
        .collect()
}

fn read_matrix<'a>(
    schema: &'a FieldSchema,
    held: &Object,
    address: &str,
    path: &DocPath,
) -> Result<Vec<PlateMember<'a>>, RenderError> {
    let roster = schema.r#type.matrix_roster();
    let member = |id: &str, title: Option<&str>| {
        let (address, path) = (format!("{address}.{id}"), path.field(id));
        let fields = match held.get(id) {
            None => Vec::new(),
            Some(cells) => {
                let declared = schema
                    .matrix_member_at(id)
                    .and_then(FieldSchema::namespace_props);
                match (declared, cells.as_object()) {
                    (Some(declared), Some(cells)) => {
                        read_members(declared, cells, &address, &path)?
                    }
                    _ => return Err(mismatch(&path, "matrix")),
                }
            }
        };
        let own_title = fields.iter().find_map(|field| match &field.value {
            PlateValue::Content(c) if field.path == path.field(MATRIX_TITLE_KEY) => Some(&c.text),
            _ => None,
        });
        Ok(PlateMember {
            id: id.to_string(),
            title: match (title, own_title) {
                (Some(title), _) => title.to_string(),
                (None, own) => own.cloned().unwrap_or_default(),
            },
            held: held.contains_key(id),
            added: title.is_none(),
            address,
            path,
            fields,
        })
    };
    let mut added: Vec<&String> = held.keys().filter(|id| !roster.contains_key(*id)).collect();
    added.sort();
    roster
        .iter()
        .map(|(id, title)| member(id, Some(title)))
        .chain(added.into_iter().map(|id| member(id, None)))
        .collect()
}

fn mismatch(path: &DocPath, declared: &str) -> RenderError {
    RenderError::from_diag(
        Diagnostic::new(
            Severity::Error,
            format!("Field `{path}` does not read as its declared type, `{declared}`."),
        )
        .with_code("validation::type_mismatch".to_string())
        .with_path(path.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::quill::test_date;

    const QUILL: &str = "\
quill: { name: t, version: 0.1.0, backend: typst, description: t }
schema:
  main:
    body: {}
    fields:
      subject: { type: text }
      count: { type: integer }
      late: { type: boolean? }
      signed: { type: date }
      at: { type: datetime }
      seal: { type: image }
      rows:
        type: array
        items:
          type: object
          properties:
            org: { type: text }
            on: { type: date }
      ship:
        type: enum
        values: [air, sea]
        variants:
          air: { flight: { type: text } }
      quals:
        type: matrix
        open: true
        members: { cc: Flight CC, dco: DCO }
        properties: { detail: { type: text } }
  note:
    body: {}
    fields:
      on: { type: date }
";

    const DOC: &str = "\
~~~
$quill: t
$kind: main
nope: undeclared
signed: 2026-07-03
seal: seal.png
rows:
  - { org: A, on: 2026-01-02 }
  - { org: B }
ship: { value: air, flight: KE1 }
quals:
  extra: { title: Extra, detail: x }
  dco: { detail: y }
~~~

Body ![dot](dot.png).

~~~
$kind: note
on: 2026-02-03
~~~

~~~
$kind: ghost
~~~

~~~
$kind: note
~~~
";

    fn over<T>(read: impl FnOnce(&PlateData<'_>) -> T) -> T {
        let (config, _) = QuillConfig::from_yaml_with_warnings(QUILL).expect("loads");
        let doc = Document::parse(DOC).expect("parses").document;
        read(&config.plate_data(&doc, test_date()).expect("compiles"))
    }

    fn date(field: &PlateField<'_>) -> Option<String> {
        match &field.value {
            PlateValue::Date(date) => date.map(|d| d.to_string()),
            other => panic!("{}: {other:?}", field.address),
        }
    }

    #[test]
    fn every_declared_field_is_typed_and_named_by_both_addresses() {
        over(|data| {
            let at = |address: &str| data.field(address).unwrap_or_else(|| panic!("{address}"));
            for (address, path) in [
                ("signed", "main.signed"),
                ("rows.1.on", "main.rows[1].on"),
                ("ship.value", "main.ship.value"),
                ("ship.flight", "main.ship.flight"),
                ("quals.dco.detail", "main.quals.dco.detail"),
                ("$cards.note.1.on", "cards.note[2].on"),
            ] {
                assert_eq!(at(address).path.to_string(), path);
            }
            assert_eq!(date(at("signed")).as_deref(), Some("2026-07-03"));
            assert_eq!(date(at("rows.1.on")), None, "a blank date");
            assert_eq!(at("late").value, PlateValue::Unanswered);
            assert_eq!(at("at").value, PlateValue::DateTime(None));
            assert!(matches!(&at("count").value, PlateValue::Number(n) if n.as_i64() == Some(0)));
            assert!(matches!(&at("ship.value").value, PlateValue::Enum(m) if m == "air"));
        });
    }

    #[test]
    fn what_the_quill_does_not_declare_is_left_out_and_still_counted() {
        over(|data| {
            assert!(data.field("nope").is_none());
            let addresses: Vec<_> = data.cards.iter().map(|c| c.address.as_str()).collect();
            assert_eq!(addresses, ["$cards.note.0", "$cards.note.1"]);
            assert_eq!(
                data.card_kinds(),
                [Some("note"), Some("ghost"), Some("note")]
            );
        });
    }

    #[test]
    fn a_matrix_lists_its_roster_then_the_added_items() {
        over(|data| {
            let Some(PlateValue::Matrix(members)) = data.field("quals").map(|f| &f.value) else {
                panic!("a matrix");
            };
            let read: Vec<_> = members
                .iter()
                .map(|m| (m.id.as_str(), m.title.as_str(), m.held, m.added))
                .collect();
            assert_eq!(
                read,
                [
                    ("cc", "Flight CC", false, false),
                    ("dco", "DCO", true, false),
                    ("extra", "Extra", true, true),
                ]
            );
            assert!(members[0].fields.is_empty());
        });
    }

    #[test]
    fn images_are_the_fields_and_the_ones_inside_content() {
        over(|data| {
            let images: Vec<_> = data
                .images()
                .into_iter()
                .map(|(path, key)| (path.to_string(), key))
                .collect();
            assert_eq!(
                images,
                [
                    ("main.seal".to_string(), "seal.png"),
                    ("main.body".to_string(), "dot.png"),
                ]
            );
        });
    }

    #[test]
    fn a_value_of_another_shape_is_refused_at_its_path() {
        let (config, _) = QuillConfig::from_yaml_with_warnings(QUILL).expect("loads");
        let data = serde_json::json!({ "rows": [{ "on": "2026-02-31" }] });
        let err = config.plate_data_from_json(&data).expect_err("no such day");
        assert_eq!(
            err.diagnostics()[0].path.as_deref(),
            Some("main.rows[0].on")
        );
    }
}
