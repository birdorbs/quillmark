//! Schema-bound typed reader: the read twin of
//! [`TypedWriter`](crate::writer::TypedWriter).
//!
//! The verbatim [`payload().get`](crate::document::Card::payload) is
//! *transport*: the stored value, schema-free and round-trippable. Projecting a
//! field to markdown is *interpretation*, a question a schema-free `Document`
//! cannot answer without guessing which fields are richtext, so the projection
//! binds the schema.
//!
//! Every read here answers in the **values form**: the stored value with each
//! content leaf decoded to its codec's text (`richtext` markdown, `text`
//! literal), at every depth the field's type tree reaches, and everything else
//! verbatim. [`get`](TypedReader::get) reads one field in it. Scalars are
//! never coerced by a read: `qty: "3"` reads `"3"` here and `3` in
//! [`resolve`](TypedReader::resolve), the render view.
//!
//! **Absence returns; mismatch raises; an unknown name is a typo**, as
//! [`TypedWriter::set`](crate::writer::TypedWriter::set) does on the write
//! side.
//!
//! [`get_content`](TypedReader::get_content) is the same read at the other end
//! of the codec, and is total over the storage form. It binds the quill too: a
//! `richtext` string is markdown and a `text` string is literal text, so
//! the same bytes decode two ways. Each read takes a [`Target`]: a field by
//! name, or the body, which is `richtext` by format rather than by schema.
//!
//! Like [`TypedWriter`](crate::writer::TypedWriter), a bound reader holds
//! `&Document` and `&QuillConfig`, so it cannot cross a lifetime-free binding
//! boundary; those surfaces construct one per call from the quill handle.

use quillmark_content::markdown::{
    ImportWarning, from_markdown_admitting, from_markdown_from_one, to_markdown,
};
use quillmark_content::model::{Block, BlockKind, Content};

use crate::document::edit::field_decode;
use crate::document::{Card, Codec, ContentDecodeError, Document, EditError, TITLE_FIELD, Target};
use crate::quill::{
    CalendarDate, CardSchema, FieldSchema, FieldType, QuillConfig, Resolved, cell, resolve_document,
};
use crate::value::{PathSegment, QuillValue};

/// A [`Document`] bound to its [`QuillConfig`] for typed reads. Construct with
/// [`Quill::reader`](crate::quill::Quill::reader). Reads target the main card;
/// use [`card`](Self::card) for a composable card. The read twin of
/// [`TypedWriter`](crate::writer::TypedWriter).
pub struct TypedReader<'a> {
    config: &'a QuillConfig,
    doc: &'a Document,
}

impl<'a> TypedReader<'a> {
    /// Bind `doc` to `config`. Prefer
    /// [`Quill::reader`](crate::quill::Quill::reader).
    pub fn new(config: &'a QuillConfig, doc: &'a Document) -> Self {
        Self { config, doc }
    }

    /// Read the main card's body or a field in the values form: every content
    /// leaf in its type tree as its codec's text (`richtext` markdown, `text`
    /// literal), everything else as stored. The body reads its markdown and is
    /// never absent. A present-null field reads `Some(null)`.
    /// `Ok(None)` when the field is absent;
    /// [`EditError::UnknownField`] for a name the schema does not declare (a typo,
    /// as on the write side); [`EditError::FieldDecode`], anchored at the leaf,
    /// when a content leaf holds a value that does not decode (a scalar an
    /// opaque [`store_field`](crate::document::Card::store_field) wrote).
    pub fn get<'t>(&self, target: impl Into<Target<'t>>) -> Result<Option<QuillValue>, EditError> {
        self.main().get(target)
    }

    /// Read the main card's body or a content field as its [`Content`], a
    /// field decoded through the codec its declared type names: the
    /// [`Content`] twin of [`get`](Self::get).
    /// Total over the storage form, so a canonical content object and an
    /// authored string both read back as a [`Content`].
    ///
    /// `Ok(None)` when the field is absent;
    /// [`EditError::UnknownField`] for a name the schema does not declare;
    /// [`EditError::FieldNotContent`] for a declared type that is not a content
    /// leaf (an `integer` has no [`Content`] even when it holds a string, and an
    /// `array<richtext>` carries content without having one [`Content`]);
    /// [`EditError::FieldDecode`] when the stored value decodes under
    /// neither encoding.
    pub fn get_content<'t>(
        &self,
        target: impl Into<Target<'t>>,
    ) -> Result<Option<Content>, EditError> {
        self.main().get_content(target)
    }

    /// Read the [`Content`] *nested inside* a composite field at `at`: an
    /// `array<richtext>` element, an `object`'s content property, a leaf under
    /// both (`cells[1].notes`), or a variant's cell.
    /// [`get_content`](Self::get_content) is the empty path.
    ///
    /// The codec is the leaf's, resolved by the same schema walk `conform` and
    /// rest enforcement take, so a leaf reads back at the codec it was conformed
    /// at whatever its resting form.
    ///
    /// `Ok(None)` for an absent field **and for a path that names nothing in
    /// the stored value**: an editor's row index goes stale between derive and
    /// read, so absence on the axis a repeater mutates is a read, not a fault.
    /// A cell of a variant world that is not live reads the same way, the schema
    /// walk unioning the worlds. A bad *card* index still raises,
    /// [`card`](Self::card) being guarded by a count the caller holds.
    ///
    /// [`EditError::UnknownField`] for a name at any depth the schema does not
    /// declare, anchored at that name (`main.letterhead.nope`);
    /// [`EditError::FieldNotContent`] when `at` resolves to no content leaf;
    /// [`EditError::FieldDecode`], anchored at the addressed path, when the
    /// value there decodes under neither encoding.
    pub fn get_content_at(
        &self,
        name: &str,
        at: &[PathSegment],
    ) -> Result<Option<Content>, EditError> {
        self.main().get_content_at(name, at)
    }

    /// The resolved view: for every declared field, the value the render
    /// projection would use and the source it came from. The one read that
    /// blank-fills and coerces; see
    /// [`Quill::resolve`](crate::quill::Quill::resolve), which takes `today` as
    /// this does.
    pub fn resolve(&self, today: CalendarDate) -> Resolved {
        resolve_document(self.config, self.doc, today)
    }

    /// A schema-bound reader for the composable card at `index`. The card's
    /// kind resolves its [`CardSchema`]; an unknown kind carries no schema, so
    /// every field name on it but the title reads with
    /// [`EditError::UnknownField`] (read such a card verbatim through
    /// [`Card::payload`]).
    /// [`EditError::IndexOutOfRange`] when `index` is out of range.
    pub fn card(&self, index: usize) -> Result<CardReader<'_>, EditError> {
        let len = self.doc.cards().len();
        let card = self
            .doc
            .card(index)
            .ok_or(EditError::IndexOutOfRange { index, len })?;
        let schema = card.kind().and_then(|k| self.config.card_kind(k));
        Ok(CardReader { schema, card })
    }

    /// The main card (`None`) or the composable card at `index`, as one
    /// [`CardReader`]: the dispatch a binding addressing "main or card" takes.
    /// [`EditError::IndexOutOfRange`] as [`card`](Self::card).
    pub fn at(&self, index: Option<usize>) -> Result<CardReader<'_>, EditError> {
        match index {
            None => Ok(self.main()),
            Some(index) => self.card(index),
        }
    }

    fn main(&self) -> CardReader<'a> {
        CardReader {
            schema: Some(&self.config.main),
            card: self.doc.main(),
        }
    }
}

/// A single card bound to its [`CardSchema`], from [`TypedReader::card`] or
/// [`TypedReader::at`]. Same verbs as [`TypedReader`], reading the card it
/// binds.
pub struct CardReader<'a> {
    schema: Option<&'a CardSchema>,
    card: &'a Card,
}

impl CardReader<'_> {
    /// The card's kind, if any.
    pub fn kind(&self) -> Option<&str> {
        self.card.kind()
    }

    /// Read a field on this card in the values form: the card twin of
    /// [`TypedReader::get`]. Resolves the field against the card's
    /// [`CardSchema`]; a name the schema does not declare (or any but the title when the
    /// card kind is unknown) reads with [`EditError::UnknownField`].
    pub fn get<'t>(&self, target: impl Into<Target<'t>>) -> Result<Option<QuillValue>, EditError> {
        read_field(self.card, self.schema, target.into())
    }

    /// Read a content field on this card as its [`Content`]: the card twin
    /// of [`TypedReader::get_content`], carrying the same outcomes.
    pub fn get_content<'t>(
        &self,
        target: impl Into<Target<'t>>,
    ) -> Result<Option<Content>, EditError> {
        match target.into() {
            Target::Body => Ok(Some(self.card.body().clone())),
            Target::Title => self.get_content_at(TITLE_FIELD, &[]),
            Target::Field(name) => self.get_content_at(name, &[]),
        }
    }

    /// The card twin of [`TypedReader::get_content_at`], carrying the same
    /// outcomes.
    pub fn get_content_at(
        &self,
        name: &str,
        at: &[PathSegment],
    ) -> Result<Option<Content>, EditError> {
        read_content(self.card, self.schema, name, at)
    }
}

/// The shared read dispatch behind [`TypedReader::get`] and [`CardReader::get`].
/// A `None` schema is an unknown card kind: every name on it but the title is
/// undeclared.
fn read_field(
    card: &Card,
    schema: Option<&CardSchema>,
    target: Target<'_>,
) -> Result<Option<QuillValue>, EditError> {
    let name = match target {
        Target::Body => {
            return Ok(Some(QuillValue::from_json(serde_json::Value::String(
                card.body_markdown(),
            ))));
        }
        Target::Title => TITLE_FIELD,
        Target::Field(name) => name,
    };
    let schema = cell(schema, name).ok_or_else(|| EditError::unknown_field(name))?;
    let Some(value) = card.payload().get_as(name, schema) else {
        return Ok(None);
    };
    let projected = project_value(
        name,
        value.as_json(),
        schema,
        Leaves::Decode,
        &mut Vec::new(),
    )?;
    Ok(Some(QuillValue::from_json(projected)))
}

/// The shared [`Content`] dispatch behind every `get_content` /
/// `get_content_at`, the whole-field read being the empty `at`.
/// [`EditError::FieldNotContent`] is answered from the schema before the payload
/// is read: whether an address has a [`Content`] is a declared-type fact, so a
/// `enum` holding markdown-looking text is not content, and an
/// `array<richtext>` has no single [`Content`] while each of its elements does.
fn read_content(
    card: &Card,
    schema: Option<&CardSchema>,
    name: &str,
    at: &[PathSegment],
) -> Result<Option<Content>, EditError> {
    let field = cell(schema, name).ok_or_else(|| EditError::unknown_field(name))?;
    let leaf = schema_at(field, name, at)?;
    // The codec rides out of the dispatch: it is the declared type's, not the
    // stored shape's.
    let codec = leaf
        .r#type
        .codec()
        .ok_or_else(|| EditError::FieldNotContent {
            field: name.to_string(),
            at: at.to_vec(),
            declared: leaf.r#type.as_str().to_string(),
        })?;
    let stored = card.payload().get_as(name, field);
    let Some(value) = stored.as_ref().and_then(|v| value_at(v.as_json(), at)) else {
        return Ok(None);
    };
    read_leaf(codec, value, leaf)
        .map(Some)
        .map_err(|e| field_decode(name, at, codec, e))
}

/// `value`, held at a leaf `schema` declares, as content: a markdown string
/// reads as conform reads it, so `1. One` in a one-line field is that line.
fn read_leaf(
    codec: Codec,
    value: &serde_json::Value,
    schema: &FieldSchema,
) -> Result<Content, ContentDecodeError> {
    match (&schema.r#type, value.as_str()) {
        (FieldType::RichText { shape }, Some(text)) => from_markdown_admitting(text, shape.admit())
            .map(|imported| imported.content)
            .map_err(|e| ContentDecodeError::BadMarkdown(e.to_string())),
        _ => codec.read_content(value),
    }
}

/// How [`project_value`] treats a content leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leaves {
    /// Decode and re-project every leaf; one that decodes under neither
    /// encoding fails the projection.
    Decode,
    /// The authoring export: a stored string is already its text form and
    /// passes as written, as does a leaf that decodes under neither encoding,
    /// so importing the projection stores the same value.
    Preserve,
}

/// What a walk of a value makes of one content leaf, at its path from the
/// field.
type OnLeaf<'a> = dyn FnMut(&serde_json::Value, &FieldSchema, &[PathSegment]) -> Result<serde_json::Value, EditError>
    + 'a;

/// Project `value` through `schema`'s type tree into the values form: every
/// content leaf to its codec's text, every other node verbatim, descending
/// `items` / `properties` / `variants`. `at` is the path from the field to
/// `value`, extended on descent and read only to anchor an
/// [`EditError::FieldDecode`] at the leaf that raised it.
///
/// The descent is over the schema, so a node whose shape the schema cannot take
/// stops there and passes verbatim: a value is never reshaped to match a
/// declaration it does not fit. A null rides as null at every type, so the form
/// keeps present-null apart from authored-empty; blank-filling is the render
/// view's.
pub(crate) fn project_value(
    name: &str,
    value: &serde_json::Value,
    schema: &FieldSchema,
    leaves: Leaves,
    at: &mut Vec<PathSegment>,
) -> Result<serde_json::Value, EditError> {
    map_leaves(value, schema, at, &mut |value, schema, at| {
        let Some(codec) = schema.r#type.codec() else {
            return Ok(value.clone());
        };
        if leaves == Leaves::Preserve && value.is_string() {
            return Ok(value.clone());
        }
        match read_leaf(codec, value, schema) {
            Ok(content) => Ok(serde_json::Value::String(codec.project(&content))),
            Err(_) if leaves == Leaves::Preserve => Ok(value.clone()),
            Err(e) => Err(field_decode(name, at, codec, e)),
        }
    })
}

/// `value`, a field's in a row older than
/// [`STORAGE_V0_155_0`](crate::document::STORAGE_V0_155_0), with each markdown
/// string the content it is where its heading levels count from `#`. Pushes
/// each construct a string drops with its path from the field.
pub(crate) fn read_from_one(
    value: &serde_json::Value,
    schema: &FieldSchema,
    drops: &mut Vec<(Vec<PathSegment>, ImportWarning)>,
) -> serde_json::Value {
    let read = map_leaves(value, schema, &mut Vec::new(), &mut |value, schema, at| {
        let (FieldType::RichText { shape }, Some(text)) = (&schema.r#type, value.as_str()) else {
            return Ok(value.clone());
        };
        // One that does not import stays the string whose read says why.
        let Ok(read) = from_markdown_from_one(text, shape.admit()) else {
            return Ok(value.clone());
        };
        drops.extend(read.warnings.into_iter().map(|w| (at.to_vec(), w)));
        Ok(read.content.to_value())
    });
    read.expect("no leaf is refused")
}

/// `value`, as [`read_from_one`] takes one, with each markdown string that holds
/// a heading spelled to count from `##`, and every other left as it stands.
pub(crate) fn respell_from_one(
    value: &serde_json::Value,
    schema: &FieldSchema,
    drops: &mut Vec<(Vec<PathSegment>, ImportWarning)>,
) -> serde_json::Value {
    let read = map_leaves(value, schema, &mut Vec::new(), &mut |value, schema, at| {
        let (FieldType::RichText { shape }, Some(text)) = (&schema.r#type, value.as_str()) else {
            return Ok(value.clone());
        };
        let heading = |b: &Block| matches!(b.kind, BlockKind::Heading { .. });
        match from_markdown_from_one(text, shape.admit()) {
            Ok(read) if read.content.blocks.iter().any(heading) => {
                drops.extend(read.warnings.into_iter().map(|w| (at.to_vec(), w)));
                Ok(to_markdown(&read.content).into())
            }
            _ => Ok(value.clone()),
        }
    });
    read.expect("no leaf is refused")
}

/// `value` with `on` run over each content leaf of `schema`'s type tree, a null
/// aside: the descent of [`project_value`].
fn map_leaves(
    value: &serde_json::Value,
    schema: &FieldSchema,
    at: &mut Vec<PathSegment>,
    on: &mut OnLeaf<'_>,
) -> Result<serde_json::Value, EditError> {
    if value.is_null() {
        return Ok(serde_json::Value::Null);
    }
    if schema.r#type.codec().is_some() {
        return on(value, schema, at);
    }
    match (&schema.r#type, value) {
        (FieldType::Array, serde_json::Value::Array(items)) => {
            let Some(item_schema) = schema.items.as_deref() else {
                return Ok(value.clone());
            };
            let mut out = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                at.push(PathSegment::Index(index));
                let projected = map_leaves(item, item_schema, at, on);
                at.pop();
                out.push(projected?);
            }
            Ok(serde_json::Value::Array(out))
        }
        (FieldType::Object, serde_json::Value::Object(map)) => {
            let props = schema.namespace_props();
            project_map(map, at, on, |key| {
                props.and_then(|p| p.get(key)).map(|s| &**s)
            })
        }
        (FieldType::Matrix { .. }, serde_json::Value::Object(map)) => {
            project_map(map, at, on, |key| {
                map.get(key)
                    .and_then(|stored| schema.matrix_member(key, stored))
            })
        }
        // Which world is live is a value-time fact, so the walk unions the
        // worlds: a cell of a dormant world projects at its own codec, as the
        // document carries it. The discriminant declares no cell and rides
        // verbatim.
        (FieldType::Enum { .. }, serde_json::Value::Object(map)) if schema.is_variant_bearing() => {
            project_map(map, at, on, |key| schema.variant_field(key))
        }
        _ => Ok(value.clone()),
    }
}

/// The shared object arm of [`map_leaves`]: every entry projected through the
/// schema `cell` resolves for its key, and verbatim where it resolves none (the
/// schema is a floor, not an allowlist).
fn project_map<'a>(
    map: &serde_json::Map<String, serde_json::Value>,
    at: &mut Vec<PathSegment>,
    on: &mut OnLeaf<'_>,
    cell: impl Fn(&str) -> Option<&'a FieldSchema>,
) -> Result<serde_json::Value, EditError> {
    let mut out = serde_json::Map::with_capacity(map.len());
    for (key, child) in map {
        let projected = match cell(key) {
            None => child.clone(),
            Some(child_schema) => {
                at.push(PathSegment::Key(key.clone()));
                let projected = map_leaves(child, child_schema, at, on);
                at.pop();
                projected?
            }
        };
        out.insert(key.clone(), projected);
    }
    Ok(serde_json::Value::Object(out))
}

/// Walk `at` through a field's schema to the type declared at that address. A
/// step the schema cannot take is [`EditError::FieldNotContent`] naming the type
/// that blocked it; a property an `object` does not declare is the same
/// [`EditError::UnknownField`] an undeclared field name is, one level down.
fn schema_at<'a>(
    field: &'a FieldSchema,
    name: &str,
    at: &[PathSegment],
) -> Result<&'a FieldSchema, EditError> {
    let mut cursor = field;
    for (depth, seg) in at.iter().enumerate() {
        let blocked = || EditError::FieldNotContent {
            field: name.to_string(),
            at: at[..depth].to_vec(),
            declared: cursor.r#type.as_str().to_string(),
        };
        // Through the failed step, not up to it: the anchor names the
        // undeclared property, not the object holding it.
        let unknown = || EditError::UnknownField {
            field: name.to_string(),
            at: at[..=depth].to_vec(),
        };
        cursor = match (&cursor.r#type, seg) {
            (FieldType::Array, PathSegment::Index(_)) => {
                cursor.items.as_deref().ok_or_else(blocked)?
            }
            (FieldType::Object, PathSegment::Key(key)) => match cursor.namespace_props() {
                None => return Err(blocked()),
                Some(props) => props.get(key).map(Box::as_ref).ok_or_else(unknown)?,
            },
            // An open matrix's id past its roster is an added item's, whose
            // stored `title` this schema walk does not read.
            (FieldType::Matrix { .. }, PathSegment::Key(key)) => {
                cursor.matrix_member_at(key).ok_or_else(unknown)?
            }
            // Which world is live is a value-time fact, so the walk unions the
            // worlds: a dormant cell resolves here and reads absent at
            // `value_at`. The guard holds a variantless enum to a scalar, which
            // `variant_field` alone would answer as an unknown cell.
            (FieldType::Enum { .. }, PathSegment::Key(key)) if cursor.is_variant_bearing() => {
                cursor.variant_field(key).ok_or_else(unknown)?
            }
            _ => return Err(blocked()),
        };
    }
    Ok(cursor)
}

/// Walk `at` through a stored value. `None` when the path names nothing there,
/// which the read reports as absence rather than as a fault.
fn value_at<'a>(value: &'a serde_json::Value, at: &[PathSegment]) -> Option<&'a serde_json::Value> {
    let mut cursor = value;
    for seg in at {
        cursor = match seg {
            PathSegment::Key(key) => cursor.get(key)?,
            PathSegment::Index(index) => cursor.get(index)?,
        };
    }
    Some(cursor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::document::edit::CODEC_RICHTEXT;

    const QUILL_YAML: &str = "\
quill:
  name: memo
  backend: typst
  version: 1.0.0
  description: Reader test quill
schema:
  main:
    fields:
      subject:
        type: richtext
      note:
        type: text
        shape: lines
      qty:
        type: integer
      recipients:
        type: array
        items:
          type: text
          shape: lines
      paragraphs:
        type: array
        items:
          type: richtext
          shape: blocks
      tags:
        type: array
        items:
          type: enum
          values: [x, y]
      letterhead:
        type: object
        properties:
          motto:
            type: richtext
            shape: blocks
          code:
            type: integer
      rows:
        type: array
        items:
          type: object
          properties:
            notes:
              type: richtext
              shape: blocks
      plain_enum:
        type: enum
        values: [a, b]
      classification:
        type: enum
        values: [UNCLASSIFIED, CUI]
        variants:
          CUI:
            controlled_by:
              type: text
              shape: lines
            banner:
              type: richtext
              shape: blocks
            count:
              type: integer
            nest:
              type: object
              properties:
                deep:
                  type: richtext
                  shape: blocks
  note:
    fields:
      prose:
        type: richtext
        shape: blocks
      lines:
        type: array
        items:
          type: text
          shape: lines
";

    fn config() -> QuillConfig {
        QuillConfig::from_yaml(QUILL_YAML).expect("valid quill")
    }

    use crate::quill::blank_doc;

    fn seeded_doc(config: &QuillConfig) -> Document {
        let mut doc = blank_doc();
        {
            let mut w = crate::writer::TypedWriter::new(config, &mut doc);
            w.set("subject", "Hello **world**").unwrap();
            w.set("qty", "3").unwrap();
            w.add_card("note", [("prose", "a *card*")], None, None)
                .unwrap();
        }
        doc
    }

    fn json(value: serde_json::Value) -> Option<QuillValue> {
        Some(QuillValue::from_json(value))
    }

    #[test]
    fn scalar_field_reads_as_stored() {
        let config = config();
        let doc = seeded_doc(&config);
        let view = TypedReader::new(&config, &doc);
        assert_eq!(view.get("qty").unwrap(), json(serde_json::json!(3)));

        let mut authored = blank_doc();
        authored
            .unchecked()
            .store_field(None, "qty", QuillValue::from_json(serde_json::json!("3")))
            .unwrap();
        assert_eq!(
            TypedReader::new(&config, &authored).get("qty").unwrap(),
            json(serde_json::json!("3")),
            "a read never coerces: the shorthand stays until a write canonicalizes it"
        );
    }

    #[test]
    fn an_absent_field_reads_none_and_a_present_null_null_at_every_type() {
        let config = config();
        let mut doc = blank_doc();
        for name in ["subject", "note", "qty", "paragraphs"] {
            assert_eq!(TypedReader::new(&config, &doc).get(name).unwrap(), None);
            doc.unchecked()
                .store_field(None, name, QuillValue::from_json(serde_json::Value::Null))
                .unwrap();
            assert_eq!(
                TypedReader::new(&config, &doc).get(name).unwrap(),
                json(serde_json::Value::Null),
                "`{name}`"
            );
        }
    }

    #[test]
    fn richtext_field_holding_scalar_raises_mismatch() {
        let config = config();
        let mut doc = blank_doc();
        doc.unchecked()
            .store_field(None, "subject", QuillValue::from_json(serde_json::json!(3)))
            .unwrap();
        let err = TypedReader::new(&config, &doc).get("subject").unwrap_err();
        assert!(
            matches!(&err, EditError::FieldDecode { field, codec, .. }
                if field == "subject" && codec == CODEC_RICHTEXT),
            "got {err:?}"
        );
    }

    fn idx(i: usize) -> Vec<PathSegment> {
        vec![PathSegment::Index(i)]
    }

    fn key(k: &str) -> Vec<PathSegment> {
        vec![PathSegment::Key(k.to_string())]
    }

    /// The empty path is the whole field, as [`TypedReader::get_content`] reads
    /// it.
    #[test]
    fn a_content_read_decodes_at_the_declared_codec_from_either_rest() {
        let config = config();
        let text = serde_json::json!("a *literal* line");
        let fields = [
            ("subject", text.clone(), vec![], "a literal line"),
            ("note", text.clone(), vec![], "a *literal* line"),
            (
                "recipients",
                serde_json::json!([text]),
                idx(0),
                "a *literal* line",
            ),
            (
                "paragraphs",
                serde_json::json!([text]),
                idx(0),
                "a literal line",
            ),
        ];
        let mut doc = blank_doc();
        let mut committed = blank_doc();
        for (field, value, _, _) in &fields {
            doc.unchecked()
                .store_field(None, field, QuillValue::from_json(value.clone()))
                .unwrap();
            crate::writer::TypedWriter::new(&config, &mut committed)
                .set(field, value.clone())
                .unwrap();
        }

        for (field, value, path, text) in fields {
            let authored = TypedReader::new(&config, &doc);
            let rested = TypedReader::new(&config, &committed);
            let read = authored.get_content_at(field, &path).unwrap().unwrap();
            assert_eq!(read.text, text, "{field}");
            assert_eq!(
                rested.get_content_at(field, &path).unwrap().unwrap(),
                read,
                "{field}"
            );
            if path.is_empty() {
                assert_eq!(rested.get_content(field).unwrap().unwrap(), read, "{field}");
            }
            for view in [authored, rested] {
                assert_eq!(view.get(field).unwrap(), json(value.clone()), "{field}");
            }
        }
    }

    #[test]
    fn element_read_reaches_object_and_nested_shapes() {
        let config = config();
        let mut doc = blank_doc();
        {
            let card = doc.main_card_mut();
            card.store_field(
                "letterhead",
                QuillValue::from_json(serde_json::json!({"motto": "Fly **fight**", "code": "9"})),
            )
            .unwrap();
            card.store_field(
                "rows",
                QuillValue::from_json(serde_json::json!([{}, {"notes": "a *note*"}])),
            )
            .unwrap();
        }
        let view = TypedReader::new(&config, &doc);
        assert_eq!(
            view.get_content_at("letterhead", &key("motto"))
                .unwrap()
                .unwrap()
                .text,
            "Fly fight"
        );
        assert_eq!(
            view.get_content_at(
                "rows",
                &[PathSegment::Index(1), PathSegment::Key("notes".to_string())]
            )
            .unwrap()
            .unwrap()
            .text,
            "a note"
        );
        assert_eq!(
            view.get_content_at(
                "rows",
                &[PathSegment::Index(0), PathSegment::Key("notes".to_string())]
            )
            .unwrap(),
            None
        );
    }

    fn cui_doc() -> Document {
        let mut doc = blank_doc();
        doc.unchecked()
            .store_field(
                None,
                "classification",
                QuillValue::from_json(serde_json::json!({
                    "value": "CUI",
                    "controlled_by": "a *literal* line",
                    "banner": "Hello **world**",
                    "count": 3,
                    "nest": {"deep": "a *note*"},
                })),
            )
            .unwrap();
        doc
    }

    #[test]
    fn variant_cell_reads_at_its_declared_codec() {
        let config = config();
        let doc = cui_doc();
        let view = TypedReader::new(&config, &doc);
        assert_eq!(
            view.get_content_at("classification", &key("controlled_by"))
                .unwrap()
                .unwrap()
                .text,
            "a *literal* line",
            "a text cell decodes literally, as a card-level one does"
        );
        assert_eq!(
            view.get_content_at("classification", &key("banner"))
                .unwrap()
                .unwrap()
                .text,
            "Hello world"
        );
        assert_eq!(
            view.get_content_at(
                "classification",
                &[
                    PathSegment::Key("nest".into()),
                    PathSegment::Key("deep".into())
                ]
            )
            .unwrap()
            .unwrap()
            .text,
            "a note",
            "the walk continues past the cell into its own subtree"
        );
    }

    #[test]
    fn a_dormant_worlds_cell_reads_absent() {
        let config = config();
        let mut doc = blank_doc();
        doc.unchecked()
            .store_field(
                None,
                "classification",
                QuillValue::from_json(serde_json::json!("UNCLASSIFIED")),
            )
            .unwrap();
        assert_eq!(
            TypedReader::new(&config, &doc)
                .get_content_at("classification", &key("controlled_by"))
                .unwrap(),
            None
        );
    }

    #[test]
    fn unknown_property_anchors_at_the_property_it_names() {
        let config = config();
        let doc = blank_doc();
        let view = TypedReader::new(&config, &doc);

        let err = view.get_content_at("letterhead", &key("nope")).unwrap_err();
        assert!(
            matches!(&err, EditError::UnknownField { field, at }
                if field == "letterhead" && at == &key("nope")),
            "{err:?}"
        );
        assert_eq!(
            err.doc_path(&crate::path::DocPath::main())
                .unwrap()
                .to_string(),
            "main.letterhead.nope"
        );

        let deep = view
            .get_content_at(
                "rows",
                &[PathSegment::Index(0), PathSegment::Key("nope".into())],
            )
            .unwrap_err();
        assert_eq!(
            deep.doc_path(&crate::path::DocPath::main())
                .unwrap()
                .to_string(),
            "main.rows[0].nope"
        );
    }

    #[test]
    fn card_element_read_reaches_the_kind_schema() {
        let config = config();
        let mut doc = seeded_doc(&config);
        doc.unchecked()
            .store_field(
                Some(0),
                "lines",
                QuillValue::from_json(serde_json::json!(["a *b*"])),
            )
            .unwrap();
        let view = TypedReader::new(&config, &doc);
        assert_eq!(
            view.card(0)
                .unwrap()
                .get_content_at("lines", &idx(0))
                .unwrap()
                .unwrap()
                .text,
            "a *b*"
        );
        assert_eq!(
            view.card(0)
                .unwrap()
                .get_content_at("lines", &idx(4))
                .unwrap(),
            None
        );
    }
}
