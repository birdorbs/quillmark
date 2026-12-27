//! Quill configuration parsing and normalization.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use indexmap::IndexMap;

use serde::{Deserialize, Serialize};

use crate::document::BIBLIOGRAPHY_FIELD;
use crate::error::{Diagnostic, Severity, diag_args};
use crate::path::DocPath;
use crate::value::QuillValue;

use super::types::{
    BIBLIOGRAPHY_SCHEMA_KEYS, BODY_CARD_SCHEMA_KEYS, Shape, TITLE_CARD_SCHEMA_KEYS, TITLE_KEY,
    UI_CARD_SCHEMA_KEYS, VARIANT_DISCRIMINANT_KEY,
};
use super::{
    BibliographySchema, BodyCardSchema, CardSchema, FieldLayout, FieldSchema, FieldType,
    GroupRegistry, TitleCardSchema, UiCardSchema,
};

/// Where a field sits in the type tree. Every type nests at every depth; this
/// gates the two keys that do not — `ui.group`, which places card-level fields
/// only, and `variants:`, which opens a world only where the position's own live
/// shape is the schema's (`prose/INVARIANTS.md` § "The schema and the render").
#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldPosition {
    /// A card's own field.
    Card,
    /// A typed dictionary's property.
    Property,
    /// An array's element schema.
    Item,
    /// A matrix column.
    Column,
    /// A variant's own cell.
    VariantCell,
}

impl FieldPosition {
    /// The position a typed dictionary's property inherits. A dictionary
    /// reached from a world-opening position is one itself; below a banned
    /// position the ban is sticky, which is what keeps a variant out of an
    /// object that an element or another world holds.
    fn property(self) -> Self {
        match self {
            Self::Card | Self::Property => Self::Property,
            banned => banned,
        }
    }

    /// Why `variants:` may not open a world here, as the noun
    /// `quill::variant_placement` names — `None` where it may.
    fn variant_ban(self) -> Option<&'static str> {
        match self {
            Self::Card | Self::Property => None,
            Self::Item => Some("an array element"),
            Self::Column => Some("a matrix column"),
            Self::VariantCell => Some("another variant's field"),
        }
    }
}

/// The two literals a slot declares, checked at load by one walk and coded
/// under their own key (`quill::default_*`, `quill::example_*`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Default,
    Example,
}

impl Slot {
    fn literal(self, schema: &FieldSchema) -> Option<&QuillValue> {
        match self {
            Self::Default => schema.default.as_ref(),
            Self::Example => schema.example.as_ref(),
        }
    }

    /// The code for `default_code`'s class under this slot.
    fn code(self, default_code: &str) -> String {
        match self {
            Self::Default => default_code.to_string(),
            Self::Example => default_code.replacen("default_", "example_", 1),
        }
    }

    fn article(self) -> &'static str {
        match self {
            Self::Default => "a",
            Self::Example => "an",
        }
    }
}

impl std::fmt::Display for Slot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Default => "default",
            Self::Example => "example",
        })
    }
}

/// Canonical string text for a bare scalar unambiguously representable as a
/// string: a boolean (`true`/`false`) or number (`47`, `1.0`). `None` for
/// `null` (≡ absent), strings (already strings), and collections.
///
/// Shared by `QuillConfig::conform_value` (to adopt the value) and
/// `validation::validate_value` (to accept it), so coercion and validation
/// never disagree about which bare scalars a `text` field accepts.
pub(crate) fn scalar_as_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Bool(b) => Some(b.to_string()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Reduce a lenient value to its authored-string form: a bare string, the
/// sole element of a length-1 array when that element is a string (the
/// array-unwrap leniency), or a bare scalar's canonical text (via
/// [`scalar_as_string`]). `None` for anything else (a multi-element array, an
/// object, null), leaving the caller's own fallback to apply.
///
/// Shared by the `String` and `Content` coercion branches, which both reduce
/// a lenient value to a string before adopting it (as the field value itself,
/// or as markdown to import).
pub(super) fn lenient_string(value: &serde_json::Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        return Some(s.to_string());
    }
    if let Some(s) = value
        .as_array()
        .filter(|a| a.len() == 1)
        .and_then(|a| a[0].as_str())
    {
        return Some(s.to_string());
    }
    scalar_as_string(value)
}

/// Top-level configuration for a Quillmark project
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QuillConfig {
    pub name: String,
    /// `quill.description`: the quill itself, not `document.description`, which
    /// describes the document card's schema.
    pub description: String,
    /// The entry-point card schema: the `schema:` block's `document`.
    pub document: CardSchema,
    /// The document's bibliography, `document.bibliography`. A slot of the
    /// document that no card kind has, so no [`CardSchema`] holds it.
    pub bibliography: Option<BibliographySchema>,
    /// Named, composable card-kind schemas: every entry of the `schema:`
    /// block but `document`.
    pub card_kinds: Vec<CardSchema>,
    /// Names the backend that renders this quill: a registered
    /// [`Backend::id`](crate::backend::Backend::id).
    pub backend: String,
    /// The quill's own `MAJOR.MINOR.PATCH`, checked at render against the
    /// selector a document's `$quill` carries.
    pub version: String,
    pub author: String,
    /// `quill.license`: an SPDX license expression.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// `quill.homepage`: an absolute `http` or `https` URL where the quill's
    /// source or docs live.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// `quill.exclude`: gitignore patterns for what the quill's directory
    /// holds that is not the quill, as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// The top-level YAML section whose key matches `backend`.
    #[serde(default)]
    pub backend_config: HashMap<String, QuillValue>,
}

impl QuillConfig {
    /// The four fields `Quill.yaml` requires. `description`, `author`,
    /// `card_kinds`, `exclude` and `backend_config` start empty; `license` and `homepage`
    /// start absent.
    ///
    /// This bypasses [`Self::from_yaml_with_warnings`] and its validation, so a
    /// config built here can hold shapes the parser refuses. Loading a quill
    /// goes through that path; this one is for a caller assembling a schema in
    /// memory.
    pub fn new(name: String, backend: String, version: String, document: CardSchema) -> Self {
        Self {
            name,
            description: String::new(),
            document,
            bibliography: None,
            card_kinds: Vec::new(),
            backend,
            version,
            author: String::new(),
            license: None,
            homepage: None,
            exclude: Vec::new(),
            backend_config: HashMap::new(),
        }
    }
}

/// One card-schema block: an entry of the `schema:` block.
/// It fixes the key set and each block's outer shape; `title`, `fields`, `ui`,
/// `body`, `seed` and `bibliography` stay raw so their own parsers can report per-block
/// diagnostics.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CardSchemaDef {
    pub label: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub title: Option<serde_json::Value>,
    pub description: Option<String>,
    pub fields: Option<serde_json::Map<String, serde_json::Value>>,
    pub ui: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "present")]
    pub body: Option<serde_json::Value>,
    pub seed: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "present")]
    pub bibliography: Option<serde_json::Value>,
}

/// A key written with no value, `body:`, `title:` or `bibliography:`, is `Some(Null)`: declared, not absent.
fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum CoercionError {
    #[error("{}", uncoercible_message(.path, .value, .target, .reason))]
    Uncoercible {
        path: String,
        value: String,
        target: String,
        /// What is wrong with the value: the predicate of "is", such as `not an
        /// integer`, or at a `richtext` or `text` target a clause of its own.
        reason: String,
    },
}

/// A content target's `value` is a placeholder, so its message quotes none.
fn uncoercible_message(path: &str, value: &str, target: &str, reason: &str) -> String {
    match target {
        crate::document::edit::CODEC_RICHTEXT | crate::document::edit::CODEC_TEXT => {
            format!("`{path}` is not valid {target}: {reason}.")
        }
        TEXT_SINGLE_LINE_TARGET | RICHTEXT_SINGLE_LINE_TARGET | RICHTEXT_LINES_TARGET => {
            format!("`{path}` is {reason}.")
        }
        _ => format!("`{path}` is `{value}`, which is {reason}."),
    }
}

impl CoercionError {
    fn uncoercible(
        path: &DocPath,
        value: impl std::fmt::Display,
        target: &str,
        reason: impl Into<String>,
    ) -> Self {
        CoercionError::Uncoercible {
            path: path.to_string(),
            value: value.to_string(),
            target: target.to_string(),
            reason: reason.into(),
        }
    }

    /// The facts this error's message interpolates. See
    /// [`Diagnostic::args`](crate::error::Diagnostic::args).
    ///
    /// `path` stays behind: it is a schema-space anchor, and only a `DocPath`
    /// crosses (`prose/INVARIANTS.md` § "Diagnostics"). So does
    /// `reason`, English minted at ~20 coercion arms and sometimes wrapping a
    /// decode error's own prose, which a key would interpolate into a
    /// translated sentence.
    pub fn args(&self) -> BTreeMap<String, serde_json::Value> {
        match self {
            CoercionError::Uncoercible {
                path: _,
                value,
                target,
                reason: _,
            } => diag_args! {
                "value" => value,
                "target" => target,
            },
        }
    }
}

/// The sections of a `Quill.yaml`, as its author and the loader spell them. A
/// quill's backend section is named by its backend id, so none is an id.
const SECTION_NAMES: &[&str] = &["quill", "schema", "document", "main", "card_kinds"];

/// The keys the `quill:` section reads.
pub(crate) const QUILL_SECTION_KEYS: &[&str] = &[
    "name",
    "backend",
    "description",
    "version",
    "author",
    "license",
    "homepage",
    "ui",
    "requires",
    "exclude",
];

/// The keys of one card schema. A `schema:` entry carrying one of these names
/// is a card key written one level too high, so none is a card-kind name there,
/// but for a `label` that is no string: a released quill may name a kind so.
pub(crate) const SCHEMA_CARD_KEYS: &[&str] = &[
    "label",
    "title",
    "description",
    "fields",
    "ui",
    "body",
    "seed",
];

/// The coercion `target` a one-line `text` refusal names, distinct from the
/// codec's own decode target so the write surface keys on it.
pub(crate) const TEXT_SINGLE_LINE_TARGET: &str = "text(single_line)";

/// [`TEXT_SINGLE_LINE_TARGET`]'s `richtext` counterpart.
pub(crate) const RICHTEXT_SINGLE_LINE_TARGET: &str = "richtext(single_line)";

/// The coercion target of a `richtext` of `shape: lines` holding a block or
/// an island.
pub(crate) const RICHTEXT_LINES_TARGET: &str = "richtext(lines)";

/// Why a `richtext` of `shape: lines` refuses a value.
pub(crate) const RICHTEXT_LINES_REASON: &str = "a richtext of shape: lines holds paragraphs and line breaks, with no list, heading, \
     quote, code block, table, or island but an inline equation; declare shape: blocks to admit them";

/// The leniency [`QuillConfig::conform_value`] coerces under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Leniency {
    /// The render floor's forgiving cascade: a shape a type cannot adopt falls
    /// through unchanged for the validation layer to report.
    Render,
    /// The strict typed write
    /// ([`Card::commit_field`](crate::document::Card::commit_field)), and the
    /// resting form [`Quill::conform`](crate::quill::Quill::conform) lands a
    /// content field at.
    ///
    /// "Strict" is asymmetric by target, not absolute. `text` and `array` are
    /// universal sinks, so a scalar→`text` (`true` → `"true"`) and a
    /// scalar→singleton-`array` wrap stay lenient even here, and so does a
    /// string spelling a number or a boolean (`"5"` → `5`), each crossing being
    /// lossless and unambiguous; the lossy or ambiguous ones (scalar→`object`,
    /// `Boolean`↔`Number`) are rejected.
    Write,
}

impl QuillConfig {
    pub fn card_kind(&self, name: &str) -> Option<&CardSchema> {
        self.card_kinds.iter().find(|card| card.name == name)
    }

    /// The leaf [`FieldSchema`] a schema address resolves to, or the segment
    /// where the walk fails. This is the Rust side of the one address grammar
    /// both backends bind by (`prose/INVARIANTS.md` § "One address grammar, two
    /// implementations").
    ///
    /// The root segment resolves in `document.fields`, or is the reserved `$cards`:
    /// `$cards.<kind>.<i>.<field>…` addresses a card field. An absolute index
    /// (`$cards.<i>.…`) is rejected, since only the kind names which schema
    /// field the slot binds.
    ///
    /// A variant container is addressed through its resting shape:
    /// `classification.value` is the discriminant, which resolves to the
    /// container's own enum, and `classification.<cell>` a variant field,
    /// active world or not. A matrix member's own address is its tick, the
    /// presence a checkbox shows ([`FieldSchema::matrix_tick`]); its columns
    /// resolve one step further down.
    pub fn field_at<'a, 'p>(&'a self, path: &'p str) -> Result<&'a FieldSchema, &'p str> {
        let mut parts = path.split('.');
        let root = parts.next().unwrap_or("");

        let mut cur: &FieldSchema = if root == "$cards" {
            let kind = parts.next().ok_or(root)?;
            let card = self.card_kind(kind).ok_or(kind)?;
            let idx = parts.next().ok_or(kind)?;
            // All instances of a kind share one schema, so the index is
            // validated but does not descend.
            idx.parse::<usize>().map_err(|_| idx)?;
            let card_field = parts.next().ok_or(idx)?;
            card.plate_cell(card_field).ok_or(card_field)?.1
        } else {
            self.document.plate_cell(root).ok_or(root)?.1
        };

        let mut member = false;
        for seg in parts.by_ref() {
            // The discriminant is the container's own enum, so the step selects
            // a value rather than a child schema: the walk stops on it, and the
            // trailing check below rejects anything that follows.
            if cur.is_variant_bearing() && seg == VARIANT_DISCRIMINANT_KEY {
                break;
            }
            member = matches!(cur.r#type, FieldType::Matrix { .. });
            cur = Self::descend(cur, seg).ok_or(seg)?;
        }
        match parts.next() {
            Some(seg) => Err(seg),
            None if member => Ok(FieldSchema::matrix_tick()),
            None => Ok(cur),
        }
    }

    fn descend<'a>(cur: &'a FieldSchema, seg: &str) -> Option<&'a FieldSchema> {
        match seg.parse::<usize>() {
            Ok(_) => match cur.r#type {
                FieldType::Array => cur.items.as_deref(),
                _ => None,
            },
            Err(_) => match cur.r#type {
                FieldType::Object => cur.namespace_props()?.get(seg).map(Box::as_ref),
                FieldType::Matrix { .. } => cur.matrix_member_at(seg),
                _ => cur.variant_field(seg),
            },
        }
    }

    /// The declaration view, shaped as the `schema:` block is: `document` and each
    /// card kind as peers, `ui` hints included. The quill reference and the
    /// card-kind discriminators are document-level metadata, not fields, so
    /// they do not appear.
    ///
    /// Key order is the ordering contract: `document` first, then card kinds,
    /// fields and nested properties in declaration order, so a consumer walking
    /// the maps in key order renders the authored layout.
    pub fn schema(&self) -> serde_json::Value {
        let mut cards = std::iter::once(&self.document)
            .chain(&self.card_kinds)
            .map(|card| {
                let value = serde_json::to_value(card).expect("CardSchema is always serializable");
                (card.name.clone(), value)
            })
            .collect::<serde_json::Map<_, _>>();
        if let Some(bibliography) = &self.bibliography {
            cards["document"][BIBLIOGRAPHY_FIELD] =
                serde_json::to_value(bibliography).expect("the slot is always serializable");
        }
        cards.into()
    }

    /// Coerce the document card's user fields.
    pub fn coerce_payload(
        &self,
        payload: &IndexMap<String, QuillValue>,
    ) -> Result<IndexMap<String, QuillValue>, CoercionError> {
        Self::coerce_fields(&self.document, None, payload)
    }

    /// Coerce one card's user fields, returning the input unchanged when the
    /// card kind is unknown.
    pub fn coerce_card(
        &self,
        card_kind: &str,
        fields: &IndexMap<String, QuillValue>,
    ) -> Result<IndexMap<String, QuillValue>, CoercionError> {
        let Some(card_schema) = self.card_kind(card_kind) else {
            return Ok(fields.clone());
        };
        Self::coerce_fields(card_schema, Some(card_kind), fields)
    }

    /// Coerce every field the schema declares and copy the rest through. A
    /// `card_kind` anchors the error path under `card_kinds.<kind>.`; `None` is
    /// the document card, whose fields are named bare.
    fn coerce_fields(
        schema: &CardSchema,
        card_kind: Option<&str>,
        fields: &IndexMap<String, QuillValue>,
    ) -> Result<IndexMap<String, QuillValue>, CoercionError> {
        let mut coerced: IndexMap<String, QuillValue> = IndexMap::new();
        for (field_name, field_value) in fields {
            if let Some(field_schema) = schema.declared_cell(field_name) {
                let path = match card_kind {
                    Some(kind) => DocPath::new().field("card_kinds").field(kind),
                    None => DocPath::new(),
                }
                .field(field_name);
                coerced.insert(
                    field_name.clone(),
                    Self::conform_value(
                        field_value,
                        field_schema,
                        &path,
                        Leniency::Render,
                        &mut Vec::new(),
                    )?,
                );
            } else {
                coerced.insert(field_name.clone(), field_value.clone());
            }
        }
        Ok(coerced)
    }

    /// Validate a typed [`crate::document::Document`] against this configuration.
    pub fn validate_document(
        &self,
        doc: &crate::document::Document,
    ) -> Result<(), Vec<super::validation::ValidationError>> {
        let errors = super::validation::validate_document_values(self, doc, &mut Vec::new());
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The one per-type dispatch: given a value, a field's schema, and a
    /// [`Leniency`] mode, validate/normalize the value to the canonical form the
    /// type stores. `Render` is the render floor's forgiving coercion; `Write`
    /// is the strict typed-write commit driving
    /// [`Card::commit_field`](crate::document::Card::commit_field).
    ///
    /// `validation::validate_value` conforms a document value through here at
    /// `Render` before judging it, so a type has one predicate. What validation
    /// adds is the arbitration this cannot carry — the enum domain, the datetime
    /// grammar, indexed element paths — over the value the floor built.
    pub(crate) fn conform_value(
        value: &QuillValue,
        field_schema: &super::FieldSchema,
        path: &DocPath,
        mode: Leniency,
        drops: &mut Vec<Diagnostic>,
    ) -> Result<QuillValue, CoercionError> {
        use super::FieldType;

        let json_value = value.as_json();

        // Null ≡ absent, so a present-null passes through at every type.
        if json_value.is_null() {
            return Ok(value.clone());
        }

        if field_schema.is_variant_bearing() {
            return Self::conform_variant(json_value, field_schema, path, mode, drops);
        }

        match field_schema.r#type {
            FieldType::Array => {
                let arr = if let Some(a) = json_value.as_array() {
                    a.clone()
                } else {
                    vec![json_value.clone()]
                };

                if let Some(items) = &field_schema.items {
                    let mut out = Vec::with_capacity(arr.len());
                    for (idx, elem) in arr.iter().enumerate() {
                        let coerced = Self::conform_value(
                            &QuillValue::from_json(elem.clone()),
                            items,
                            &path.index(idx),
                            mode,
                            drops,
                        )?;
                        out.push(coerced.into_json());
                    }
                    Ok(QuillValue::from_json(serde_json::Value::Array(out)))
                } else {
                    // Defensive fallback: schema-load rejects any array without
                    // `items` (quill::array_missing_items), so a validated
                    // config never reaches here, pass the array through as-is.
                    Ok(QuillValue::from_json(serde_json::Value::Array(arr)))
                }
            }
            FieldType::Boolean => {
                if let Some(b) = json_value.as_bool() {
                    return Ok(QuillValue::from_json(serde_json::Value::Bool(b)));
                }
                if let Some(s) = json_value.as_str() {
                    let lower = s.to_lowercase();
                    if lower == "true" {
                        return Ok(QuillValue::from_json(serde_json::Value::Bool(true)));
                    } else if lower == "false" {
                        return Ok(QuillValue::from_json(serde_json::Value::Bool(false)));
                    }
                }
                if mode == Leniency::Render {
                    if let Some(n) = json_value.as_f64() {
                        return Ok(QuillValue::from_json(serde_json::Value::Bool(n != 0.0)));
                    }
                }

                Err(CoercionError::uncoercible(
                    path,
                    json_value,
                    "boolean",
                    "not a boolean",
                ))
            }
            FieldType::Number => {
                if json_value.is_number() {
                    return Ok(value.clone());
                }
                if let Some(s) = json_value.as_str() {
                    if let Some(num) = crate::value::core_number(s) {
                        return Ok(QuillValue::from_json(num.into()));
                    }
                    return Err(CoercionError::uncoercible(
                        path,
                        s,
                        "number",
                        "not a number",
                    ));
                }
                if mode == Leniency::Render {
                    if let Some(b) = json_value.as_bool() {
                        let n = if b { 1 } else { 0 };
                        return Ok(QuillValue::from_json(serde_json::Value::Number(
                            serde_json::Number::from(n),
                        )));
                    }
                }

                Err(CoercionError::uncoercible(
                    path,
                    json_value,
                    "number",
                    "not a number",
                ))
            }
            FieldType::Integer => {
                if let Some(i) = json_value.as_i64() {
                    return Ok(QuillValue::from_json(serde_json::Number::from(i).into()));
                }
                if let Some(u) = json_value.as_u64() {
                    if let Ok(i) = i64::try_from(u) {
                        return Ok(QuillValue::from_json(serde_json::Number::from(i).into()));
                    }
                    return Err(CoercionError::uncoercible(
                        path,
                        json_value,
                        "integer",
                        "too large for an integer",
                    ));
                }
                if let Some(s) = json_value.as_str() {
                    if let Some(i) = crate::value::core_number(s).and_then(|n| n.as_i64()) {
                        return Ok(QuillValue::from_json(serde_json::Number::from(i).into()));
                    }
                    return Err(CoercionError::uncoercible(
                        path,
                        s,
                        "integer",
                        "not an integer",
                    ));
                }
                if mode == Leniency::Render {
                    if let Some(b) = json_value.as_bool() {
                        let n = if b { 1 } else { 0 };
                        return Ok(QuillValue::from_json(serde_json::Value::Number(
                            serde_json::Number::from(n),
                        )));
                    }
                }

                Err(CoercionError::uncoercible(
                    path,
                    json_value,
                    "integer",
                    "not an integer",
                ))
            }
            // An enum coerces as a string; domain membership is the validation
            // layer's, an out-of-domain string being a value error.
            FieldType::Enum { .. } => {
                if json_value.is_string() {
                    return Ok(value.clone());
                }
                if let Some(text) = lenient_string(json_value) {
                    return Ok(QuillValue::from_json(serde_json::Value::String(text)));
                }
                match mode {
                    Leniency::Render => Ok(value.clone()),
                    Leniency::Write => Err(CoercionError::uncoercible(
                        path,
                        json_value,
                        field_schema.r#type.as_str(),
                        "not a string",
                    )),
                }
            }
            FieldType::Text { shape } => {
                let multiline = shape != Shape::Line;
                let mut plain_check = |rt: quillmark_content::model::Content| -> Result<
                    quillmark_content::model::Content,
                    CoercionError,
                > {
                    if !rt.is_plain() {
                        return Err(CoercionError::uncoercible(
                            path,
                            "<text>",
                            "text",
                            "it holds marks, islands, or block formatting (lists, quotes, \
                                 headings)",
                        ));
                    }
                    if multiline {
                        return Ok(rt);
                    }
                    let rt = crate::document::trim_line_end(rt);
                    if !rt.is_inline() {
                        if mode == Leniency::Render {
                            drops.push(super::compose::line_break_folded_warning(path));
                            return Ok(crate::document::fold_line_breaks(rt));
                        }
                        return Err(CoercionError::uncoercible(
                            path,
                            "<text>",
                            TEXT_SINGLE_LINE_TARGET,
                            "not a single line: declare `shape: lines` in the schema to allow more",
                        ));
                    }
                    Ok(rt)
                };
                let commit = |old: Option<&serde_json::Value>,
                              rt: &quillmark_content::model::Content| {
                    QuillValue::from_json(crate::document::stored_as(
                        old,
                        rt,
                        quillmark_content::model::Codec::Plain,
                    ))
                };
                if json_value.is_object() {
                    let rt = quillmark_content::model::Content::from_value_lenient(json_value)
                        .map(|read| read.content)
                        .map_err(|e| {
                            CoercionError::uncoercible(path, "<object>", "text", e.to_string())
                        })?;
                    return Ok(commit(Some(json_value), &plain_check(rt)?));
                }
                let Some(text) = lenient_string(json_value) else {
                    return match mode {
                        Leniency::Render => Ok(value.clone()),
                        Leniency::Write => Err(CoercionError::uncoercible(
                            path,
                            json_value,
                            "text",
                            "expected a string or a content object",
                        )),
                    };
                };
                let rt = quillmark_content::markdown::plain(&text);
                Ok(commit(None, &plain_check(rt)?))
            }
            FieldType::RichText { shape } => {
                // The deliberately-lenient sibling of the strict decoders
                // (`document::canonical_richtext_value` at the write and literal
                // sites, `Codec::Richtext.decode_value` at the wire and
                // validation sites). The string branch below reduces a bare
                // scalar or length-1 array to text before importing, which a
                // strict decoder must not do, so it stays open-coded here.
                let inline_err = || {
                    CoercionError::uncoercible(
                        path,
                        "<richtext>",
                        RICHTEXT_SINGLE_LINE_TARGET,
                        "not a single line of a paragraph: declare `shape: lines` or \
                             `shape: blocks` in the schema to allow more",
                    )
                };
                let lines_err = || {
                    CoercionError::uncoercible(
                        path,
                        "<richtext>",
                        RICHTEXT_LINES_TARGET,
                        "not paragraphs and line breaks alone: declare `shape: blocks` in the \
                             schema to allow more",
                    )
                };
                let inline_check =
                    |rt: &quillmark_content::model::Content| -> Result<(), CoercionError> {
                        match shape {
                            _ if shape.admits(rt) => Ok(()),
                            Shape::Line => Err(inline_err()),
                            _ => Err(lines_err()),
                        }
                    };
                // The messages mirror `Card::commit_field`'s richtext error
                // variants, which the bindings key on.
                if mode == Leniency::Write {
                    use crate::document::RichtextValueError as E;
                    return crate::document::canonical_richtext_value(json_value, shape)
                        .map(|(content, dropped)| {
                            drops.extend(crate::document::dropped_constructs(dropped, Some(path)));
                            QuillValue::from_json(content)
                        })
                        .map_err(|e| match e {
                            E::Decode(e) => CoercionError::uncoercible(
                                path,
                                "<richtext>",
                                "richtext",
                                e.into_message(),
                            ),
                            E::Unshaped => CoercionError::uncoercible(
                                path,
                                json_value,
                                "richtext",
                                crate::document::Codec::Richtext.unshaped_message(json_value),
                            ),
                            E::NotSingleLine => inline_err(),
                            E::NotLines => lines_err(),
                        });
                }
                if json_value.is_object() {
                    let mut rt = quillmark_content::model::Content::from_value(json_value)
                        .map_err(|e| {
                            CoercionError::uncoercible(path, "<object>", "richtext", e.to_string())
                        })?;
                    inline_check(&rt)?;
                    rt.codec = quillmark_content::model::Codec::Rich;
                    return Ok(QuillValue::from_json(rt.to_value()));
                }
                let Some(markdown) = lenient_string(json_value) else {
                    // Neither content nor stringifiable: left for the validation
                    // layer, as the String branch leaves it.
                    return Ok(value.clone());
                };
                let imported =
                    quillmark_content::markdown::from_markdown_admitting(&markdown, shape.admit())
                        .map_err(|e| {
                            CoercionError::uncoercible(
                                path,
                                &markdown,
                                "richtext",
                                format!("markdown import failed: {e}"),
                            )
                        })?;
                drops.extend(crate::document::dropped_constructs(
                    imported.warnings,
                    Some(path),
                ));
                let rt = imported.content;
                inline_check(&rt)?;
                Ok(QuillValue::from_json(rt.to_value()))
            }
            FieldType::Date | FieldType::DateTime => {
                let text = if let Some(s) = json_value.as_str() {
                    // The blank is a value: it survives coercion so the ladder
                    // sees a *present* cell and lets it outrank a `default:`,
                    // as `""` does for `text`. Nulling it here would make one
                    // authored literal mean "absent" for `date` and "explicitly
                    // nothing" for `text`.
                    if s.is_empty() {
                        return Ok(value.clone());
                    }
                    s.to_string()
                } else if let Some(arr) = json_value.as_array() {
                    if arr.len() == 1 {
                        if let Some(s) = arr[0].as_str() {
                            s.to_string()
                        } else {
                            return Err(CoercionError::uncoercible(
                                path,
                                json_value,
                                field_schema.r#type.as_str(),
                                "not a string",
                            ));
                        }
                    } else {
                        return Err(CoercionError::uncoercible(
                            path,
                            json_value,
                            field_schema.r#type.as_str(),
                            "not a single string",
                        ));
                    }
                } else {
                    return Err(CoercionError::uncoercible(
                        path,
                        json_value,
                        field_schema.r#type.as_str(),
                        "not a string",
                    ));
                };

                // Both types store verbatim; only the grammar differs, and
                // neither truncates (`formats`).
                let (valid, format) = match field_schema.r#type {
                    FieldType::Date => (super::formats::is_valid_date(&text), "date"),
                    _ => (super::formats::is_valid_datetime(&text), "datetime"),
                };
                if valid {
                    Ok(QuillValue::from_json(serde_json::Value::String(text)))
                } else {
                    Err(CoercionError::uncoercible(
                        path,
                        text,
                        field_schema.r#type.as_str(),
                        format!(
                            "not a {format}: write {}",
                            super::formats::format_grammar(format)
                        ),
                    ))
                }
            }
            FieldType::Object => {
                if let Some(obj) = json_value.as_object() {
                    if let Some(props) = &field_schema.properties {
                        let coerced_obj = Self::coerce_object_props(obj, props, path, mode, drops)?;
                        Ok(QuillValue::from_json(serde_json::Value::Object(
                            coerced_obj,
                        )))
                    } else {
                        Ok(value.clone())
                    }
                } else {
                    match mode {
                        Leniency::Render => Ok(value.clone()),
                        Leniency::Write => Err(CoercionError::uncoercible(
                            path,
                            json_value,
                            "object",
                            "not an object",
                        )),
                    }
                }
            }
            FieldType::Image => match super::image::read(json_value) {
                super::image::ImageRead::Blank => Ok(value.clone()),
                super::image::ImageRead::Answered(r)
                    if mode == Leniency::Write && !crate::attachment::is_key(&r.src) =>
                {
                    Err(CoercionError::uncoercible(
                        path,
                        json_value,
                        "image",
                        format!(
                            "not an image: `{}` is not an attachment key, a relative path of ASCII letters, \
                             digits, `.`, `-` and `_` segments joined by `/`",
                            r.src
                        ),
                    ))
                }
                super::image::ImageRead::Answered(r) => {
                    match (super::image::unclaimed_keys(json_value).next(), mode) {
                        (None, _) => Ok(QuillValue::from_json(r.to_value())),
                        (Some(_), Leniency::Render) => Ok(value.clone()),
                        (Some(key), Leniency::Write) => Err(CoercionError::uncoercible(
                            path,
                            json_value,
                            "image",
                            format!("not an image: `{key}` is neither `src` nor `alt`"),
                        )),
                    }
                }
                super::image::ImageRead::Malformed => match mode {
                    Leniency::Render => Ok(value.clone()),
                    Leniency::Write => Err(CoercionError::uncoercible(
                        path,
                        json_value,
                        "image",
                        "not an image: write `{src, alt}`, with `src` a non-empty attachment key",
                    )),
                },
            },
            FieldType::Matrix { .. } => {
                let Some(obj) = json_value.as_object() else {
                    return match mode {
                        Leniency::Render => Ok(value.clone()),
                        Leniency::Write => Err(CoercionError::uncoercible(
                            path,
                            json_value,
                            "matrix",
                            "not a mapping of member ids",
                        )),
                    };
                };
                Ok(QuillValue::from_json(serde_json::Value::Object(
                    Self::coerce_matrix_members(obj, field_schema, path, mode, drops)?,
                )))
            }
        }
    }

    /// Coerce each member of a matrix's stored mapping in the spelling it was
    /// stored in: a bare scalar is the tick and coerces as a boolean, a mapping
    /// keeps its keys and coerces its cells. A key naming no member, and a
    /// stored [`MATRIX_HELD_KEY`], pass through verbatim for validation to
    /// refuse (`validation::enum_violation`, `validation::held_stored`).
    ///
    /// The strict write lands the rest: an empty mapping rests as `true`.
    ///
    /// [`MATRIX_HELD_KEY`]: super::MATRIX_HELD_KEY
    fn coerce_matrix_members(
        obj: &serde_json::Map<String, serde_json::Value>,
        field: &FieldSchema,
        parent_path: &DocPath,
        mode: Leniency,
        drops: &mut Vec<Diagnostic>,
    ) -> Result<serde_json::Map<String, serde_json::Value>, CoercionError> {
        let mut out = serde_json::Map::new();
        for (id, value) in obj {
            // Null ≡ absent at every type, so it reaches the ladder unheld.
            let member = field.matrix_member(id, value).filter(|_| !value.is_null());
            let Some(member) = member else {
                out.insert(id.clone(), value.clone());
                continue;
            };
            let path = parent_path.field(id);
            let coerced = match value.as_object() {
                Some(map) => {
                    let cells = member.properties.as_ref();
                    let mut coerced = serde_json::Map::new();
                    for (key, cell) in map {
                        let cell = match cells.and_then(|cells| cells.get(key)) {
                            Some(schema) => Self::conform_value(
                                &QuillValue::from_json(cell.clone()),
                                schema,
                                &path.field(key),
                                mode,
                                drops,
                            )?
                            .into_json(),
                            None => cell.clone(),
                        };
                        coerced.insert(key.clone(), cell);
                    }
                    match mode {
                        Leniency::Write if coerced.is_empty() => serde_json::Value::Bool(true),
                        _ => serde_json::Value::Object(coerced),
                    }
                }
                None => Self::conform_value(
                    &QuillValue::from_json(value.clone()),
                    FieldSchema::matrix_tick(),
                    &path,
                    mode,
                    drops,
                )?
                .into_json(),
            };
            out.insert(id.clone(), coerced);
        }
        Ok(out)
    }

    /// Walk `obj`'s keys, coercing any that match `props` against the matching
    /// schema and copying any others through verbatim. `parent_path` is the
    /// enclosing scope's path, each child's that path extended by its key.
    fn coerce_object_props(
        obj: &serde_json::Map<String, serde_json::Value>,
        props: &IndexMap<String, Box<super::FieldSchema>>,
        parent_path: &DocPath,
        mode: Leniency,
        drops: &mut Vec<Diagnostic>,
    ) -> Result<serde_json::Map<String, serde_json::Value>, CoercionError> {
        let mut out = serde_json::Map::new();
        for (k, v) in obj {
            if let Some(prop_schema) = props.get(k) {
                out.insert(
                    k.clone(),
                    Self::conform_value(
                        &QuillValue::from_json(v.clone()),
                        prop_schema,
                        &parent_path.field(k),
                        mode,
                        drops,
                    )?
                    .into_json(),
                );
            } else {
                out.insert(k.clone(), v.clone());
            }
        }
        Ok(out)
    }

    /// Coerce a variant-bearing enum to its container form, `{value: <member>,
    /// …}`, from either authored shape: the bare scalar (`classification: CUI`)
    /// or the map. A key no variant declares carries through verbatim, and a key
    /// a *non-active* variant declares is coerced by that variant's schema and
    /// kept (`prose/INVARIANTS.md` § "The schema and the render").
    ///
    /// The cell lookup takes the first variant declaring a name without
    /// consulting the discriminant. That is total because
    /// `quill::variant_field_collision` rejects a name two worlds declare
    /// *differently*, so every repetition is the same declaration.
    fn conform_variant(
        json_value: &serde_json::Value,
        field_schema: &super::FieldSchema,
        path: &DocPath,
        mode: Leniency,
        drops: &mut Vec<Diagnostic>,
    ) -> Result<QuillValue, CoercionError> {
        let discriminant = |v: &serde_json::Value| -> Option<String> {
            v.as_str()
                .map(str::to_string)
                .or_else(|| scalar_as_string(v))
        };

        let Some(object) = json_value.as_object() else {
            return match discriminant(json_value) {
                Some(member) => {
                    let mut out = serde_json::Map::new();
                    out.insert(
                        VARIANT_DISCRIMINANT_KEY.to_string(),
                        serde_json::Value::String(member),
                    );
                    Ok(QuillValue::from_json(serde_json::Value::Object(out)))
                }
                None => match mode {
                    Leniency::Render => Ok(QuillValue::from_json(json_value.clone())),
                    Leniency::Write => Err(CoercionError::uncoercible(
                        path,
                        json_value,
                        "enum",
                        "neither a member nor a mapping with one",
                    )),
                },
            };
        };

        let mut out = serde_json::Map::new();
        for (key, value) in object {
            if key == VARIANT_DISCRIMINANT_KEY {
                // Null ≡ absent: leave the key out so the ladder fills it.
                if value.is_null() {
                    continue;
                }
                match discriminant(value) {
                    Some(member) => {
                        out.insert(key.clone(), serde_json::Value::String(member));
                    }
                    None => match mode {
                        Leniency::Render => {
                            out.insert(key.clone(), value.clone());
                        }
                        Leniency::Write => {
                            return Err(CoercionError::uncoercible(
                                &path.field(key),
                                value,
                                "enum",
                                "not a string",
                            ));
                        }
                    },
                }
                continue;
            }
            match field_schema.variant_field(key) {
                Some(schema) => {
                    let coerced = Self::conform_value(
                        &QuillValue::from_json(value.clone()),
                        schema,
                        &path.field(key),
                        mode,
                        drops,
                    )?;
                    out.insert(key.clone(), coerced.into_json());
                }
                None => {
                    out.insert(key.clone(), value.clone());
                }
            }
        }
        Ok(QuillValue::from_json(serde_json::Value::Object(out)))
    }

    /// Recursively validate a field's structural shape. Every type nests at
    /// every depth; `position` gates the two keys that do not, `variants:` and
    /// `ui.group`.
    ///
    /// Returns the first violation as a ready-to-push [`Diagnostic`] whose
    /// message names `owner` (the field-name path, e.g. `rows[].tags`), or
    /// `None` when the shape is valid.
    fn validate_field_schema_shape(
        schema: &FieldSchema,
        owner: &str,
        position: FieldPosition,
    ) -> Option<Diagnostic> {
        let err = |code: &str, message: String| {
            Some(Diagnostic::new(Severity::Error, message).with_code(code.to_string()))
        };

        // `items` is only meaningful on arrays; `properties` only on objects.
        if schema.r#type != FieldType::Array && schema.items.is_some() {
            return err(
                "quill::items_not_supported",
                format!(
                    "Field '{owner}' declares 'items' but is not type: array. \
                     'items' (the element schema) is only valid on array fields."
                ),
            );
        }
        // A group frames card-level fields only, so a nested `group` is an
        // inert knob. Reject it rather than let it silently do nothing, the
        // same dead-knob class this walk exists to catch.
        if position != FieldPosition::Card
            && schema.ui.as_ref().and_then(|u| u.group.as_ref()).is_some()
        {
            return err(
                "quill::nested_group_not_supported",
                format!(
                    "Field '{owner}' sets ui.group in a nested position. Grouping applies \
                     only to card-level fields; an object property or array item cannot \
                     join a group."
                ),
            );
        }

        // A table draws one row per element and one column per property. The key
        // is a request to draw a grid and a contract that every column is a leaf:
        // the shape is refused here, so a consumer declines on capability alone.
        if schema.ui.as_ref().and_then(|u| u.layout) == Some(FieldLayout::Table) {
            let row = matches!(schema.r#type, FieldType::Array)
                .then(|| schema.items.as_deref())
                .flatten()
                .filter(|i| matches!(i.r#type, FieldType::Object));
            let Some(row) = row else {
                return err(
                    "quill::invalid_ui",
                    format!(
                        "Field '{owner}' sets ui.layout: table but is not a typed table. \
                         A table draws one row per element and one column per property, \
                         so declare type: array with items: {{ type: object, \
                         properties: … }}, or drop the key."
                    ),
                );
            };
            if let Some((name, column)) = row
                .properties
                .iter()
                .flatten()
                .find(|(_, column)| !column.r#type.is_leaf())
            {
                return err(
                    "quill::table_column_not_leaf",
                    format!(
                        "Field '{owner}[].{name}' is type: {column_type} and cannot be a \
                         table column: a column holds one cell, and a container addresses \
                         below it. Declare a leaf type, or drop ui.layout: table from \
                         '{owner}'.",
                        column_type = column.r#type.as_str()
                    ),
                );
            }
        }

        if let Some(variants) = &schema.variants {
            // Conditionality stays one level deep, for the reason
            // `prose/INVARIANTS.md` § "The schema and the render" gives. A typed dictionary's own shape is the
            // schema's, so a world opened there deepens the address and not the
            // gap; every other position would deepen the gap.
            if let Some(banned) = position.variant_ban() {
                return err(
                    "quill::variant_placement",
                    format!(
                        "Field '{owner}' declares 'variants' where a world may not open: \
                         {banned} carries none. Variants apply to a card-level enum field \
                         or a typed dictionary's property."
                    ),
                );
            }
            let FieldType::Enum { values } = &schema.r#type else {
                return err(
                    "quill::variants_on_non_enum",
                    format!(
                        "Field '{owner}' declares 'variants' but is not type: enum. \
                         A variant names one member of a closed domain, so declare \
                         type: enum with a values: list."
                    ),
                );
            };
            if variants.is_empty() {
                return err(
                    "quill::variant_empty",
                    format!(
                        "Field '{owner}' has an empty 'variants' map. Declare at least \
                         one member's field set, or remove the key entirely."
                    ),
                );
            }
            for (member, fields) in variants {
                let member_owner = format!("{owner}.variants.{member}");
                if !values.iter().any(|v| v == member) {
                    return err(
                        "quill::variant_unknown_value",
                        format!(
                            "Field '{owner}' declares a variant for '{member}', which is \
                             not one of its 'values'. A variant keys on a declared member; \
                             the blank (\"\") is not one and owns no field set."
                        ),
                    );
                }
                if fields.is_empty() {
                    return err(
                        "quill::variant_empty",
                        format!(
                            "Field '{member_owner}' declares no fields. A variant exists to \
                             bring a field set into play; drop the member's entry if it \
                             brings none."
                        ),
                    );
                }
                for (name, field) in fields {
                    if name == VARIANT_DISCRIMINANT_KEY {
                        return err(
                            "quill::variant_reserved_field_name",
                            format!(
                                "Field '{member_owner}' declares a field named \
                                 '{VARIANT_DISCRIMINANT_KEY}', which carries the \
                                 discriminant itself. Rename the field."
                            ),
                        );
                    }
                    if let Some(refused) = Self::nested_key_refusal(name, &member_owner) {
                        return Some(refused);
                    }
                    // A cell inherits the discriminant's `ui.group`.
                    if let Some(diag) = Self::validate_field_schema_shape(
                        field,
                        &format!("{member_owner}.{name}"),
                        FieldPosition::VariantCell,
                    ) {
                        return Some(diag);
                    }
                    if let Some((first, _)) = variants
                        .iter()
                        .take_while(|(m, _)| *m != member)
                        .find_map(|(m, set)| set.get(name).map(|f| (m, f)))
                        .filter(|(_, first)| first.as_ref() != field.as_ref())
                    {
                        return err(
                            "quill::variant_field_collision",
                            format!(
                                "Field '{owner}' declares '{name}' differently under \
                                 '{first}' and '{member}'. A name is one cell of the \
                                 container whichever world brings it into play, so every \
                                 variant declaring it must declare it identically; give \
                                 the two readings separate names, or share one declaration \
                                 with a YAML anchor."
                            ),
                        );
                    }
                }
            }
        }

        match schema.r#type {
            FieldType::Object => {
                let Some(props) = &schema.properties else {
                    return err(
                        "quill::object_missing_properties",
                        format!(
                            "Field '{owner}' has type: object but no properties defined. \
                             Declare a properties map, or use type: array with \
                             items: {{ type: object, properties: … }} for a list of objects."
                        ),
                    );
                };
                if props.is_empty() {
                    return err(
                        "quill::object_empty_properties",
                        format!(
                            "Field '{owner}' has type: object with an empty properties map. \
                             Declare at least one property, or remove the field entirely."
                        ),
                    );
                }
                props.iter().find_map(|(name, prop)| {
                    Self::nested_key_refusal(name, owner).or_else(|| {
                        Self::validate_field_schema_shape(
                            prop,
                            &format!("{owner}.{name}"),
                            position.property(),
                        )
                    })
                })
            }
            FieldType::Array => {
                if schema.properties.is_some() {
                    return err(
                        "quill::array_properties_not_supported",
                        format!(
                            "Field '{owner}' is type: array with a bare 'properties' map. \
                             Declare the element type under 'items' instead: for a list \
                             of objects use items: {{ type: object, properties: … }}."
                        ),
                    );
                }
                let Some(items) = &schema.items else {
                    return err(
                        "quill::array_missing_items",
                        format!(
                            "Field '{owner}' has type: array but no 'items' element schema. \
                             Declare the element type, e.g. items: {{ type: text }} \
                             for a list of strings or items: {{ type: object, \
                             properties: … }} for a list of objects."
                        ),
                    );
                };
                if items.title.is_some() {
                    return err(
                        "quill::title_on_items",
                        format!(
                            "Field '{owner}[]' declares a title. An element takes none: \
                             the array's own title names the list, and a consumer labels \
                             each element from its own values."
                        ),
                    );
                }
                Self::validate_field_schema_shape(items, &format!("{owner}[]"), FieldPosition::Item)
            }
            FieldType::Matrix { .. } => {
                for id in schema.r#type.matrix_roster().keys() {
                    if !Self::is_snake_case_identifier(id) {
                        return err(
                            "quill::invalid_matrix_member",
                            format!(
                                "Matrix member id '{id}' on '{owner}' must be snake_case \
                                 (lowercase letters, digits, and underscores only); the \
                                 display title is the mapping's value. An id is what the \
                                 wire, the address and the document speak."
                            ),
                        );
                    }
                }
                if let Some(props) = &schema.properties {
                    // A stored `held` is refused, since presence is the tick, and
                    // `title` is an added item's label. A column under either
                    // would collide with what a member mapping already means.
                    if let Some(reserved) = super::MATRIX_RESERVED_COLUMNS
                        .iter()
                        .copied()
                        .find(|k| props.contains_key(*k))
                    {
                        return err(
                            "quill::matrix_reserved_column",
                            format!(
                                "Field '{owner}' declares a column named '{reserved}', which a \
                                 matrix member reserves: a member is held by being present, so \
                                 it stores no '{held}', and '{title}' is an added item's label. \
                                 Rename the column.",
                                held = super::MATRIX_HELD_KEY,
                                title = super::MATRIX_TITLE_KEY,
                            ),
                        );
                    }
                    return props.iter().find_map(|(name, prop)| {
                        Self::nested_key_refusal(name, owner).or_else(|| {
                            Self::validate_field_schema_shape(
                                prop,
                                &format!("{owner}.{name}"),
                                FieldPosition::Column,
                            )
                        })
                    });
                }
                None
            }
            // Scalars are leaves; nothing further to validate.
            _ => None,
        }
    }

    /// The refusal of a key under `owner` that is no field name. An address
    /// joins keys with `.` and escapes none, so one holding a `.` names two
    /// fields and a `$` one shadows the helper's own.
    fn nested_key_refusal(name: &str, owner: &str) -> Option<Diagnostic> {
        (!Self::is_snake_case_identifier(name)).then(|| {
            Diagnostic::new(
                Severity::Error,
                format!(
                    "Invalid field key '{name}' on '{owner}': field keys must be snake_case \
                     (lowercase letters, digits, and underscores only), and capitalized \
                     field keys are reserved."
                ),
            )
            .with_code("quill::invalid_field_name".to_string())
        })
    }

    /// Reject a `{field}` token in a label, a card's `label` or a field's
    /// `title`: it is a literal, and nothing interpolates it.
    fn validate_label_literal(
        label: Option<&str>,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        let Some(token) = label.and_then(template_token) else {
            return;
        };
        errors.push(
            Diagnostic::new(
                Severity::Error,
                format!("{owner_label}: a label is a literal; `{token}` is not interpolated."),
            )
            .with_code("quill::title_template".to_string())
            .with_hint(
                "Spell the label literally, or drop it. A consumer labels a card or \
                 row instance from its own values, in field order."
                    .to_string(),
            ),
        );
    }

    /// Reject `""` in an enum's literals: it is the Quillmark-supplied blank
    /// rather than a choice.
    fn validate_enum_literals(
        field: &FieldSchema,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        for v in field.domain() {
            if v.is_empty() {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "{} declares `\"\"` in `values:`. The blank is not a \
                             choice: it is supplied by Quillmark and always \
                             accepted.",
                            owner_label
                        ),
                    )
                    .with_code("quill::enum_blank_member".to_string())
                    .with_hint(
                        "Remove `\"\"` from `values:`; every enum accepts the blank \
                         already, and declare a member such as `undecided` or `n_a` where \
                         the empty state is itself a choice someone makes."
                            .to_string(),
                    ),
                );
            }
        }
    }

    /// Recursively validate field-level constraints across the field,
    /// any nested object properties, and an array's element schema (`items`).
    fn validate_field_constraints(
        schema: &FieldSchema,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        Self::validate_label_literal(schema.title.as_deref(), owner_label, errors);
        Self::validate_enum_literals(schema, owner_label, errors);
        Self::validate_optional(schema, owner_label, errors);
        Self::validate_blank_in_range(schema, owner_label, errors);
        for slot in [Slot::Default, Slot::Example] {
            if let Some(v) = slot.literal(schema) {
                if names_image(schema, v.as_json()) {
                    errors.push(image_literal_error(&slot.to_string(), owner_label));
                    continue;
                }
                Self::reject_namespace_literal(slot, schema, owner_label, errors);
                Self::validate_literal(slot, v, schema, owner_label, errors);
            }
            Self::reject_over_max_literal(slot, schema, owner_label, errors);
        }
        if let Some(props) = &schema.properties {
            for (name, prop) in props {
                let nested = format!("{}.{}", owner_label, name);
                Self::validate_field_constraints(prop, &nested, errors);
            }
        }
        if let Some(variants) = &schema.variants {
            for (member, fields) in variants {
                for (name, field) in fields {
                    let nested = format!("{owner_label}.variants.{member}.{name}");
                    Self::validate_field_constraints(field, &nested, errors);
                }
            }
        }
        if let Some(items) = &schema.items {
            let nested = format!("{}[]", owner_label);
            Self::validate_field_constraints(items, &nested, errors);
        }
    }

    /// A card's label and its declared title. `label:` is the label and a
    /// `title:` mapping, or a bare `title:`, declares the title; a `title:` of
    /// text is read as the label.
    fn parse_card_title(
        def: &mut CardSchemaDef,
        label: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> (Option<String>, Option<TitleCardSchema>) {
        const CODE: &str = "quill::invalid_title";
        let name = def.label.take();
        let keys = || {
            format!(
                "Valid keys under 'title' are: {}.",
                TITLE_CARD_SCHEMA_KEYS.join(", ")
            )
        };
        let mapping = match def.title.take() {
            None => return (name, None),
            Some(serde_json::Value::Null) => return (name, Some(TitleCardSchema::default())),
            Some(serde_json::Value::String(text)) if name.is_none() => return (Some(text), None),
            Some(serde_json::Value::Object(mapping)) => mapping,
            Some(other) => {
                let (message, hint) = if other.is_string() {
                    (
                        format!("'{label}' declares a `label:` and a `title:` of text."),
                        "A `title:` of text is read as the label. Drop it, or declare the \
                         title as a mapping, such as `title: { description: … }`."
                            .to_string(),
                    )
                } else {
                    (
                        format!("Invalid '{label}.title' block: it is not a mapping."),
                        keys(),
                    )
                };
                errors.push(
                    Diagnostic::new(Severity::Error, message)
                        .with_code(CODE.to_string())
                        .with_hint(hint),
                );
                return (name, None);
            }
        };
        let at = format!("{label}.title");
        if let Some(key) = mapping
            .keys()
            .find(|key| !TITLE_CARD_SCHEMA_KEYS.contains(&key.as_str()))
        {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!("Invalid '{at}' block: `{key}` is not a key."),
                )
                .with_code(CODE.to_string())
                .with_hint(match key.as_str() {
                    "default" => "A blank title prints nothing. Drop `default:`; a card kind's \
                                  `seed: { $title: … }` titles its new cards."
                        .to_string(),
                    _ => keys(),
                }),
            );
            return (name, Some(TitleCardSchema::default()));
        }
        let reported = errors.len();
        Self::refuse_blank_keys(&serde_json::Value::Object(mapping.clone()), &at, errors);
        if errors.len() > reported {
            return (name, Some(TitleCardSchema::default()));
        }
        let mut cell = mapping;
        cell.insert("type".to_string(), "richtext".into());
        cell.insert("shape".to_string(), Shape::Line.as_str().into());
        let cell = QuillValue::from_json(serde_json::Value::Object(cell));
        let title = match FieldSchema::from_quill_value(TITLE_KEY.to_string(), &cell) {
            Ok(field) => {
                Self::validate_field_constraints(&field, &format!("'{at}'"), errors);
                TitleCardSchema::new(field)
            }
            Err(e) => {
                errors.push(
                    Diagnostic::new(Severity::Error, format!("Invalid '{at}' block: {e}"))
                        .with_code(CODE.to_string())
                        .with_hint(keys()),
                );
                TitleCardSchema::default()
            }
        };
        (name, Some(title))
    }

    /// Refuse a field named `title` that is not one line of text, since it holds
    /// the card's title, and a kind that declares its title twice, as the card's and as a
    /// field: the two would share one address (`document.title`,
    /// `cards.<kind>[i].title`).
    fn validate_one_title(label: &str, card: &CardSchema, errors: &mut Vec<Diagnostic>) {
        let Some(field) = card.fields.get(crate::document::TITLE_FIELD) else {
            return;
        };
        let shape = match field.r#type {
            FieldType::Text { shape } | FieldType::RichText { shape } => Some(shape),
            _ => None,
        };
        if shape != Some(Shape::Line) {
            let shape = shape.map_or(String::new(), |shape| {
                format!(" and `shape: {}`", shape.as_str())
            });
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!(
                        "'{label}' declares a field named `title` of type `{}`{shape}.",
                        field.r#type.as_str()
                    ),
                )
                .with_code("quill::reserved_field_name".to_string())
                .with_hint(
                    "A field named `title` holds the card's title, one line of text. Declare it \
                     `text` or `richtext` with no `shape:`, or rename the field."
                        .to_string(),
                ),
            );
        }
        if card.title.is_none() {
            return;
        }
        errors.push(
            Diagnostic::new(
                Severity::Error,
                format!("'{label}' declares `title:` and a field named `title`."),
            )
            .with_code("quill::reserved_field_name".to_string())
            .with_hint(
                "Keep `title:`, drop the field, and read `$title` in the plate. A document's \
                 title fills whichever of the two a quill declares."
                    .to_string(),
            ),
        );
    }

    /// Parse a card's `body:` block. Declared, even as a bare `body:`, the
    /// card takes prose; absent, it takes none. A malformed block reports and
    /// still declares the body, so its prose is not dropped beside the error.
    fn parse_body(
        value: Option<&serde_json::Value>,
        label: &str,
        hint: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> Option<BodyCardSchema> {
        let value = value?;
        if value.is_null() {
            return Some(BodyCardSchema::default());
        }
        if value.get("enabled").is_some() {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!("Invalid '{label}' block: `enabled` is not a key."),
                )
                .with_code("quill::invalid_body".to_string())
                .with_hint(
                    "Declaring `body:` gives the card a body, and leaving it out gives \
                     none: drop `enabled: true`, and drop the whole `body:` block for \
                     `enabled: false`."
                        .to_string(),
                ),
            );
            return Some(BodyCardSchema::default());
        }
        Some(
            Self::parse_section(Some(value), label, "quill::invalid_body", hint, errors)
                .unwrap_or_default(),
        )
    }

    /// Parse the document's `bibliography:`, which its bare key declares.
    /// `fields` are the document's, none of which may share its address.
    fn parse_bibliography(
        value: Option<&serde_json::Value>,
        fields: &IndexMap<String, FieldSchema>,
        label: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> Option<BibliographySchema> {
        let value = value?;
        if fields.contains_key(BIBLIOGRAPHY_FIELD) {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!(
                        "'{label}' declares `bibliography:` and a field of that name, which \
                         would share the address `document.bibliography`."
                    ),
                )
                .with_code("quill::reserved_field_name".to_string())
                .with_hint("Remove the field, or rename it.".to_string()),
            );
        }
        if value.is_null() {
            return Some(BibliographySchema::default());
        }
        let parsed = Self::parse_section(
            Some(value),
            &format!("{label}.bibliography"),
            "quill::invalid_bibliography",
            &format!(
                "Valid keys under 'bibliography' are: {}. The plate chooses the citation style.",
                BIBLIOGRAPHY_SCHEMA_KEYS.join(", ")
            ),
            errors,
        );
        Some(parsed.unwrap_or_default())
    }

    /// Validate a card's group registry and every card-level field's `ui.group`
    /// reference against it. Nested `ui.group` is already rejected upstream by
    /// [`validate_field_schema_shape`](Self::validate_field_schema_shape), so
    /// only card-level fields are considered here.
    ///
    /// With a registry present, `ui.group` is a *reference*: registry ids carry
    /// the same snake_case discipline as field keys and must be unique, and a
    /// reference to an id the registry does not declare is `quill::unknown_group`.
    /// A `ui.group` with no registry to reference is `quill::implicit_group`,
    /// one per card.
    fn validate_card_groups(label: &str, card: &CardSchema, errors: &mut Vec<Diagnostic>) {
        let referenced: Vec<&str> = card
            .fields
            .values()
            .filter_map(|f| f.ui.as_ref().and_then(|u| u.group.as_deref()))
            .collect();

        match card.ui.as_ref().and_then(|u| u.groups.as_ref()) {
            Some(GroupRegistry(groups)) => {
                let mut ids: HashSet<&str> = HashSet::new();
                for g in groups {
                    if !Self::is_snake_case_identifier(&g.id) {
                        errors.push(
                            Diagnostic::new(
                                Severity::Error,
                                format!(
                                    "{label} group id '{}' must be snake_case (lowercase letters, \
                                     digits, and underscores only); the display label goes in \
                                     'title:'.",
                                    g.id
                                ),
                            )
                            .with_code("quill::invalid_group_id".to_string()),
                        );
                    }
                    // Insert regardless of snake_case validity so a reference to
                    // an ill-named id resolves: one diagnostic, not a cascade.
                    if !ids.insert(g.id.as_str()) {
                        errors.push(
                            Diagnostic::new(
                                Severity::Error,
                                format!("{label} declares group '{}' more than once.", g.id),
                            )
                            .with_code("quill::duplicate_group".to_string()),
                        );
                    }
                }
                let unresolved: BTreeSet<&str> = referenced
                    .iter()
                    .copied()
                    .filter(|g| !ids.contains(g))
                    .collect();
                for group in unresolved {
                    errors.push(
                        Diagnostic::new(
                            Severity::Error,
                            format!(
                                "{label} field references group '{group}', which is not declared \
                                 in ui.groups. Add it to the registry, or fix the reference."
                            ),
                        )
                        .with_code("quill::unknown_group".to_string()),
                    );
                }
            }
            None => {
                if !referenced.is_empty() {
                    errors.push(
                        Diagnostic::new(
                            Severity::Error,
                            format!(
                                "{label} uses ui.group without a ui.groups registry. Declare the \
                                 groups under the card's ui.groups."
                            ),
                        )
                        .with_code("quill::implicit_group".to_string())
                        .with_hint(
                            "Add a ui.groups registry listing each group id, and reference the id \
                             from each field's ui.group."
                                .to_string(),
                        ),
                    );
                }
            }
        }
    }

    /// Refuse a card declaring more fields than one fields block carries
    /// ([`MAX_FIELD_COUNT`](crate::error::MAX_FIELD_COUNT)). Seeding builds
    /// one block per card schema, so the cap is the schema's to
    /// meet: past it a quill emits markdown the parser refuses.
    ///
    /// The count is per card and over `fields` but its `title`, which is what a
    /// block charges: nested `properties`, array `items`, and `variants:` cells all
    /// ride inside the one field that declares them.
    fn validate_card_field_count(label: &str, card: &CardSchema, errors: &mut Vec<Diagnostic>) {
        let max = crate::error::MAX_FIELD_COUNT;
        let count =
            card.fields.len() - usize::from(card.fields.contains_key(crate::document::TITLE_FIELD));
        if count > max {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!(
                        "'{label}' declares {count} fields; a fields block carries at most {max}"
                    ),
                )
                .with_code("quill::too_many_fields".to_string())
                .with_hint(
                    "Split the fields across card kinds, or group related ones under an object \
                     field: nested properties are one field."
                        .to_string(),
                ),
            );
        }
    }

    /// Refuse a `?` the cell cannot honour: beside a `default:`, which answers
    /// for an unanswered cell so it never renders `none`, and on a namespace,
    /// which has no source of its own to leave unanswered.
    fn validate_optional(schema: &FieldSchema, owner_label: &str, errors: &mut Vec<Diagnostic>) {
        if !schema.optional {
            return;
        }
        let token = schema.r#type.as_str();
        if schema.is_variant_bearing() || matches!(schema.r#type, FieldType::Object) {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!(
                        "{owner_label} declares `type: {token}?`, but a {kind} is a namespace, \
                         not a cell: it always renders, and its cells answer for themselves.",
                        kind = if schema.is_variant_bearing() {
                            "variant-bearing enum"
                        } else {
                            token
                        },
                    ),
                )
                .with_code("quill::optional_namespace".to_string())
                .with_hint(format!(
                    "Drop the `?` from `type: {token}?`, and mark the cells inside it \
                     optional instead."
                )),
            );
        }
        if schema.default.is_some() {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!(
                        "{owner_label} declares `type: {token}?` and a default. `?` renders an \
                         unanswered cell as `none`, and a default answers for it, so the two \
                         cannot both hold."
                    ),
                )
                .with_code("quill::optional_default".to_string())
                .with_hint(
                    "Drop the `?` to always render the default, or drop the default to \
                     render `none`."
                        .to_string(),
                ),
            );
        }
    }

    /// Refuse bounds that leave out the blank an unanswered cell renders: a
    /// plate would read a `0` the field itself refuses.
    fn validate_blank_in_range(
        schema: &FieldSchema,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        let Some(range) = &schema.range else { return };
        if schema.optional || schema.default.is_some() || range.contains(&0.into()) {
            return;
        }
        let token = schema.r#type.as_str();
        errors.push(
            Diagnostic::new(
                Severity::Error,
                format!(
                    "{owner_label} declares bounds that leave out 0, which an unanswered \
                     {token} renders."
                ),
            )
            .with_code("quill::blank_out_of_range".to_string())
            .with_hint(format!(
                "Declare a `default:` within the bounds, or `type: {token}?` to render `none`."
            )),
        );
    }

    /// Refuse a `default:` or `example:` declared on a **namespace** rather
    /// than a cell (`prose/INVARIANTS.md` § "The schema and the render"): a
    /// typed dictionary.
    /// The variant container refuses the same shape under
    /// `quill::{default,example}_type_mismatch`; an `array` and a `matrix` keep
    /// their literal, the schema fixing neither an array's arity nor which
    /// members a matrix holds.
    fn reject_namespace_literal(
        slot: Slot,
        schema: &FieldSchema,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        let Some(props) = schema.namespace_props() else {
            return;
        };
        let names: Vec<&str> = props.keys().map(String::as_str).collect();
        errors.push(
            Diagnostic::new(
                Severity::Error,
                format!(
                    "{owner_label} declares type 'object' but carries {an} {slot}. A typed \
                     dictionary is a namespace, not a cell: each property holds its own {slot}.",
                    an = slot.article(),
                ),
            )
            .with_code(slot.code("quill::default_on_namespace"))
            .with_hint(format!(
                "Move each value onto the property that holds it ({}), and remove the \
                 container's {slot}.",
                names.join(", ")
            )),
        );
    }

    /// Refuse a `default:` or `example:` literal past a cap it holds, at any
    /// depth: the cardinality walk over the literal, as a document's value,
    /// with an element count past `max:` as `quill::{slot}_over_max` and a
    /// character count as `quill::{slot}_over_length`. A quill rendering an
    /// unanswered cell, or its example document, past the cap it declares would
    /// warn on a document nobody authored.
    fn reject_over_max_literal(
        slot: Slot,
        schema: &FieldSchema,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        let Some(literal) = slot.literal(schema) else {
            return;
        };
        let owner = crate::path::DocPath::new().field(owner_label);
        let mut over = Vec::new();
        super::compose::collect_cardinality_diags(schema, literal.as_json(), &owner, &mut over);
        let owner = owner.to_string();
        for diag in over {
            let (code, unit) = match diag.code.as_deref() {
                Some("validation::cardinality") => {
                    (slot.code("quill::default_over_max"), "elements")
                }
                _ => (slot.code("quill::default_over_length"), "characters"),
            };
            let (max, actual) = (&diag.args["max"], &diag.args["actual"]);
            let at = diag.path.as_deref().unwrap_or_default();
            let at = match at.strip_prefix(owner.as_str()) {
                Some("") | None => String::new(),
                Some(rest) => format!(" at `{}`", rest.trim_start_matches('.')),
            };
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!(
                        "{owner_label} carries {an} {slot} of {actual} {unit}{at} past its \
                         `max: {max}`.",
                        an = slot.article(),
                    ),
                )
                .with_code(code)
                .with_hint(format!(
                    "Shorten the {slot} to {max} {unit}, or raise `max:`."
                )),
            );
        }
    }

    /// Validate a `default:` or `example:` literal against the declared
    /// schema, pushing `quill::{slot}_*` [`Diagnostic`]s for any violations.
    ///
    /// Delegates type/enum/format/recursion checking to
    /// [`super::validation::validate_schema_literal`] (the shared conformance
    /// primitive) then converts each [`ValidationError`](crate::quill::validation::ValidationError) into a Quill.yaml
    /// load-time diagnostic with an author-friendly hint.
    fn validate_literal(
        slot: Slot,
        value: &QuillValue,
        schema: &FieldSchema,
        owner_label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        use super::validation::{ValidationError, validate_schema_literal};

        // A Quill.yaml schema-literal anchor (`$seed.<kind>`, a field label) is
        // config-space, not a document path; it rides the one serializer with
        // its prefix as an opaque head field.
        let owner_path = crate::path::DocPath::new().field(owner_label);
        for violation in validate_schema_literal(schema, value, &owner_path) {
            let diag = match &violation {
                ValidationError::TypeMismatch {
                    path,
                    expected: declared,
                    actual,
                    source_token,
                    ..
                } => {
                    // validation.rs says "number" for every JSON number outside
                    // `i64`: the fractional literal, which the YAML author calls
                    // a float, and the integer past the range, which is not one.
                    let display_actual = match actual.as_str() {
                        "number" if source_token.contains(['.', 'e', 'E']) => "float",
                        other => other,
                    };
                    // Show the offending value's content. A top-level mismatch
                    // renders the original literal (so arrays/objects show their
                    // contents); a nested mismatch is always a scalar, whose
                    // verbatim token is already the full value.
                    let preview = if path.as_str() == owner_label {
                        Self::literal_preview(value.as_json())
                    } else {
                        Self::truncate_preview(source_token)
                    };
                    let hint = if schema.is_variant_bearing() && actual == "object" {
                        let member = schema
                            .domain()
                            .first()
                            .map(String::as_str)
                            .unwrap_or("<member>");
                        format!(
                            "Write the {slot} as the discriminant alone ({slot}: {member}); \
                             a variant's own field carries its {slot} on that field."
                        )
                    } else if actual == "number" || actual == "integer" {
                        let schema_type = if actual == "integer" {
                            "integer"
                        } else {
                            "number"
                        };
                        format!(
                            "Quote the {slot} as \"{raw}\" if the value is intentionally a \
                             string, or change the field type to '{schema_type}'.",
                            raw = source_token.trim_matches('"'),
                        )
                    } else if actual == "string" && declared == "boolean" {
                        format!("Write the {slot} as a bare `true` or `false`.")
                    } else if actual == "string"
                        && (!matches!(declared.as_str(), "number" | "integer")
                            || source_token
                                .trim_matches('"')
                                .parse::<f64>()
                                .is_ok_and(f64::is_finite))
                    {
                        format!(
                            "Remove the quotes around the {slot} value to keep it a {declared}."
                        )
                    } else {
                        format!(
                            "Make the {slot} value a {declared}, or change the field type to match."
                        )
                    };
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "{owner_label} declares type '{declared}' but {slot} is {display_actual} ({preview})."
                        ),
                    )
                    .with_code(slot.code("quill::default_type_mismatch"))
                    .with_hint(hint)
                }
                ValidationError::EnumViolation {
                    path,
                    value: val,
                    allowed,
                    open: _,
                } => {
                    let values_str = allowed
                        .iter()
                        .map(|v| format!("\"{}\"", v))
                        .collect::<Vec<_>>()
                        .join(", ");
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "{path} {slot} \"{val}\" is not one of the declared enum values [{values_str}]."
                        ),
                    )
                    .with_code(slot.code("quill::default_not_in_enum"))
                    .with_hint(format!("Set the {slot} to one of: {values_str}."))
                }
                ValidationError::FormatViolation { path, format } => Diagnostic::new(
                    Severity::Error,
                    format!("{path} {slot} has an invalid {format} format."),
                )
                .with_code(slot.code("quill::default_format_violation"))
                .with_hint(super::validation::format_hint(&format)),
                ValidationError::OutOfRange { path, value, range } => Diagnostic::new(
                    Severity::Error,
                    format!("{path} {slot} {value} is outside the field's own bounds."),
                )
                .with_code(slot.code("quill::default_out_of_range"))
                .with_hint(super::validation::range_hint(range)),
                ValidationError::HeldStored { path } => Diagnostic::new(
                    Severity::Error,
                    format!("{path} {slot} stores the tick, which is a matrix member's presence."),
                )
                .with_code(slot.code("quill::default_held_stored"))
                .with_hint(format!(
                    "Remove the key; leave the member out of the {slot} to untick it."
                )),
                // NotSingleLine, NotLines and NotPlain can arise on a literal,
                // and `literal_content` reports them at load.
                ValidationError::NotSingleLine { .. }
                | ValidationError::NotLines { .. }
                | ValidationError::NotPlain { .. } => {
                    continue;
                }
            };
            errors.push(diag);
        }
    }

    /// A short preview of a value for an error message: strings quoted,
    /// everything else in its JSON form, truncated past 60 characters.
    fn literal_preview(value: &serde_json::Value) -> String {
        let raw = match value {
            serde_json::Value::String(s) => format!("\"{}\"", s),
            other => other.to_string(),
        };
        Self::truncate_preview(&raw)
    }

    fn truncate_preview(raw: &str) -> String {
        const MAX: usize = 60;
        if raw.chars().count() > MAX {
            let truncated: String = raw.chars().take(MAX).collect();
            format!("{}…", truncated)
        } else {
            raw.to_string()
        }
    }

    /// Parse an optional typed sub-section (`quill.ui`, `document.ui`, `document.body`).
    /// Absent is `None`; present-but-malformed is `None` plus a diagnostic, so a
    /// typo in the block is reported rather than silently dropping it.
    fn parse_section<T: serde::de::DeserializeOwned>(
        value: Option<&serde_json::Value>,
        label: &str,
        code: &str,
        hint: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> Option<T> {
        let value = value?;
        match serde_json::from_value::<T>(value.clone()) {
            Ok(parsed) => {
                Self::refuse_blank_keys(value, label, errors);
                Some(parsed)
            }
            Err(e) => {
                errors.push(
                    Diagnostic::new(Severity::Error, format!("Invalid '{label}' block: {e}"))
                        .with_code(code.to_string())
                        .with_hint(hint.to_string()),
                );
                None
            }
        }
    }

    /// Refuse each key of the block at `label` left without a value, which
    /// would read as a key never written.
    fn refuse_blank_keys(block: &serde_json::Value, label: &str, errors: &mut Vec<Diagnostic>) {
        for (key, value) in block.as_object().into_iter().flatten() {
            if value.is_null() {
                errors.push(blank_key(&format!("{label}.{key}")));
            }
        }
    }

    /// [`refuse_blank_keys`](Self::refuse_blank_keys) over the field at `label`
    /// and every block it nests. What a `default:` or an `example:` holds is a
    /// value, which the literal checks judge.
    fn refuse_blanks_in_field(
        field: &serde_json::Value,
        label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        if field.is_null() {
            errors.push(blank_key(label));
        }
        for (key, value) in field.as_object().into_iter().flatten() {
            let label = format!("{label}.{key}");
            match (key.as_str(), value) {
                (_, serde_json::Value::Null) => errors.push(blank_key(&label)),
                ("items", _) => Self::refuse_blanks_in_field(value, &label, errors),
                ("properties", _) => Self::refuse_blanks_in_fields(value, &label, errors),
                ("variants", serde_json::Value::Object(variants)) => {
                    for (choice, fields) in variants {
                        Self::refuse_blanks_in_fields(fields, &format!("{label}.{choice}"), errors);
                    }
                }
                ("ui" | "members", _) => Self::refuse_blank_keys(value, &label, errors),
                _ => {}
            }
        }
    }

    fn refuse_blanks_in_fields(
        fields: &serde_json::Value,
        label: &str,
        errors: &mut Vec<Diagnostic>,
    ) {
        if fields.is_null() {
            errors.push(blank_key(label));
        }
        for (name, field) in fields.as_object().into_iter().flatten() {
            Self::refuse_blanks_in_field(field, &format!("{label}.{name}"), errors);
        }
    }

    /// Parse a card's `ui:` block, `label` naming it and `card` the card whose
    /// `label` a `ui.title` belongs in. The `title` is reported and set aside,
    /// so the `groups` beside it still load and the fields referencing them
    /// draw no second error.
    fn parse_card_ui(
        ui: Option<&serde_json::Value>,
        label: &str,
        card: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> Option<UiCardSchema> {
        let mut ui = ui?.clone();
        if ui.as_object_mut().and_then(|o| o.remove("title")).is_some() {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!("Invalid '{label}' block: `ui` holds no `title`."),
                )
                .with_code("quill::invalid_ui".to_string())
                .with_hint(format!(
                    "A card's label is `{card}.label`, beside `{card}.description`."
                )),
            );
        }
        let parsed = Self::parse_section(
            Some(&ui),
            label,
            "quill::invalid_ui",
            &format!(
                "Valid keys under 'ui' are: {}.",
                UI_CARD_SCHEMA_KEYS.join(", ")
            ),
            errors,
        )?;
        for (id, group) in ui["groups"].as_object().into_iter().flatten() {
            Self::refuse_blank_keys(group, &format!("{label}.groups.{id}"), errors);
        }
        Some(parsed)
    }

    /// Parse one card-schema block, an entry of the `schema:` block.
    /// `None` plus a diagnostic when the block is not a mapping or carries an
    /// unknown key, so a typo is reported rather than loading as an empty card.
    fn parse_card_schema_def(
        value: &serde_json::Value,
        label: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> Option<CardSchemaDef> {
        // Checked ahead of serde, which reads a sequence of the right length as
        // a struct's fields in declaration order.
        if !value.is_object() {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!("'{label}' must be an object (mapping of card-schema keys)"),
                )
                .with_code("quill::invalid_card_schema".to_string()),
            );
            return None;
        }

        match serde_json::from_value::<CardSchemaDef>(value.clone()) {
            Ok(def) => {
                for (key, value) in value.as_object().into_iter().flatten() {
                    // Each of these is declared by its bare key.
                    let bare = matches!(key.as_str(), "body" | "title" | BIBLIOGRAPHY_FIELD);
                    if value.is_null() && !bare {
                        errors.push(blank_key(&format!("{label}.{key}")));
                    }
                }
                Some(def)
            }
            Err(e) => {
                let mut diag =
                    Diagnostic::new(Severity::Error, format!("Failed to parse '{label}': {e}"))
                        .with_code("quill::invalid_card_schema".to_string());
                if value.get("sections").is_some() {
                    diag = diag.with_hint(
                        "A card groups fields under a top-level `object`: declare each \
                         section under `fields:` as `<id>: { type: object, title: …, \
                         properties: { … } }`. Documents then nest each section's keys under \
                         its id; to keep every address, list the fields under `fields:` \
                         instead."
                            .to_string(),
                    );
                }
                errors.push(diag);
                None
            }
        }
    }

    /// Parse a card kind's `seed:`, the `$seed.<kind>` shape a document's
    /// overlay takes, checked by the walker that checks the overlay
    /// ([`seed_overlay_diagnostics`](super::compose::seed_overlay_diagnostics)),
    /// each warning there an error here under `quill::seed_*`. `unparsed`
    /// names declared fields whose own declaration failed, which draw no second
    /// error here.
    ///
    /// A seed that renders as the unanswered field does is refused as well
    /// (`quill::seed_redundant`): an empty block, a `$body` importing empty, or
    /// a value the render floor resolves as it resolves the absent field, on
    /// any render date. It changes no render and only freezes the floor into
    /// every new card. Runs once the content defaults are cached, since the
    /// floor reads them.
    fn parse_card_seed(
        seed: &serde_json::Value,
        card: &CardSchema,
        section: &str,
        unparsed: &[String],
        errors: &mut Vec<Diagnostic>,
    ) -> Option<crate::document::SeedOverlay> {
        let at = section
            .split('.')
            .fold(crate::path::DocPath::new(), |at, step| at.field(step))
            .field("seed");
        let mut seed = seed.clone();
        if let Some(obj) = seed.as_object_mut() {
            obj.retain(|key, _| !unparsed.contains(key));
        }
        let before = errors.len();
        for diag in super::compose::seed_overlay_diagnostics(card, &seed, &at) {
            let code = diag.code.as_deref().unwrap_or_default();
            let class = code.strip_prefix("validation::").unwrap_or(code);
            let class = class.strip_prefix("seed_").unwrap_or(class);
            let mut error = Diagnostic::new(Severity::Error, diag.message)
                .with_code(format!("quill::seed_{class}"));
            if let Some(hint) = diag.hint {
                error = error.with_hint(hint);
            }
            errors.push(error);
        }
        let obj = seed.as_object();
        if obj.is_some_and(serde_json::Map::is_empty) {
            errors.push(
                Diagnostic::new(Severity::Error, format!("`{at}` seeds nothing."))
                    .with_code("quill::seed_redundant".to_string())
                    .with_hint("Remove it: a kind without `seed:` seeds nothing.".to_string()),
            );
        }
        for (name, value) in obj.into_iter().flatten() {
            if let Some(field) = card.fields.get(name)
                && names_image(field, value)
            {
                errors.push(image_literal_error("seed", &at.field(name).to_string()));
            }
        }
        let dates = [(2000, 1, 1), (2000, 1, 2)]
            .map(|(y, m, d)| super::CalendarDate::new(y, m, d).expect("a calendar day"));
        for (name, value) in obj.into_iter().flatten() {
            let redundant = if name == crate::document::TITLE_FIELD {
                // A blank one starts a card with no title, where none starts it
                // with the kind's label.
                false
            } else if name == "$body" {
                match value {
                    serde_json::Value::Null => true,
                    serde_json::Value::String(md) => crate::document::import_body(md)
                        .is_ok_and(|body| body == quillmark_content::model::Content::empty()),
                    _ => false,
                }
            } else {
                // Both sides compare in plate form: a `text` value's Write rest
                // is its string, its `default:` the content the floor commits.
                card.fields.get(name).is_some_and(|field| {
                    Self::conform_value(
                        &QuillValue::from_json(value.clone()),
                        field,
                        &DocPath::new().field(name),
                        Leniency::Render,
                        &mut Vec::new(),
                    )
                    .is_ok_and(|seeded| {
                        dates.iter().all(|&today| {
                            let resolve = |v: Option<&QuillValue>| {
                                super::compose::resolve_value_sourced(v, field, today).0
                            };
                            same_value(resolve(Some(&seeded)).as_json(), resolve(None).as_json())
                        })
                    })
                })
            };
            if redundant {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "`{}` seeds what the unanswered field already renders.",
                            at.field(name)
                        ),
                    )
                    .with_code("quill::seed_redundant".to_string())
                    .with_hint(
                        "Remove it: an absent field renders its `default:`, else its blank, \
                         and keeps tracking the quill."
                            .to_string(),
                    ),
                );
            }
        }
        if errors.len() > before {
            return None;
        }
        crate::document::SeedOverlay::from_json(&seed)
    }

    /// Parse fields from a JSON map into `FieldSchema`s (both `document.fields` and
    /// a card kind's `fields`), in declaration order: the source map preserves
    /// key order and the returned `IndexMap` keeps insertion order, so no
    /// ordering pass runs. `card` is the address of the card declaring them,
    /// and `context` labels error messages (e.g. `"field schema"`,
    /// `"card_kind 'note' field"`).
    fn parse_fields(
        fields_map: &serde_json::Map<String, serde_json::Value>,
        card: &str,
        context: &str,
        errors: &mut Vec<Diagnostic>,
    ) -> IndexMap<String, FieldSchema> {
        let mut fields = IndexMap::new();

        for (field_name, field_value) in fields_map {
            if !Self::is_snake_case_identifier(field_name) {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "Invalid {} '{}': field keys must be snake_case \
                             (lowercase letters, digits, and underscores only), \
                             and capitalized field keys are reserved.",
                            context, field_name
                        ),
                    )
                    .with_code("quill::invalid_field_name".to_string()),
                );
                continue;
            }
            if field_name == "body" {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "Invalid {context} 'body': the name is the card body's, so a \
                             field so named and the body would share one address \
                             (`document.body`, `cards.<kind>[i].body`)."
                        ),
                    )
                    .with_code("quill::reserved_field_name".to_string())
                    .with_hint(
                        "Rename the field, in the quill and in the documents that set it."
                            .to_string(),
                    ),
                );
                continue;
            }

            let reported = errors.len();
            Self::refuse_blanks_in_field(
                field_value,
                &format!("{card}.fields.{field_name}"),
                errors,
            );
            // A blank under a key the field needs is one mistake, so the
            // refusal it causes below goes unreported.
            let has_blank = errors.len() > reported;

            let quill_value = QuillValue::from_json(field_value.clone());
            match FieldSchema::from_quill_value(field_name.clone(), &quill_value) {
                Ok(schema) => {
                    if let Some(diag) =
                        Self::validate_field_schema_shape(&schema, field_name, FieldPosition::Card)
                    {
                        if !has_blank {
                            errors.push(diag);
                        }
                        continue;
                    }

                    let owner = format!("{} '{}'", context, field_name);
                    Self::validate_field_constraints(&schema, &owner, errors);

                    fields.insert(field_name.clone(), schema);
                }
                Err(_) if has_blank => {}
                Err(e) => {
                    let hint = Self::field_parse_hint(field_value);
                    let mut diag = Diagnostic::new(
                        Severity::Error,
                        format!("Failed to parse {} '{}': {}", context, field_name, e),
                    )
                    .with_code("quill::field_parse_error".to_string());
                    if let Some(h) = hint {
                        diag = diag.with_hint(h);
                    }
                    errors.push(diag);
                }
            }
        }

        fields
    }

    fn deprecated_groups(label: &str) -> Diagnostic {
        Diagnostic::new(
            Severity::Warning,
            format!(
                "'{label}' places fields with `ui.group`; declare each group as a top-level \
                 `object`."
            ),
        )
        .with_code("quill::deprecated_groups".to_string())
        .with_hint(
            "Make each group an `object` field keyed by its id, in `ui.groups` order: \
             `<group>: { type: object, title: <group title>, properties: { <field>: … } }`. \
             A group holding one `object` alone needs no wrapper: give that object the \
             group's title. Ungrouped fields stay beside them; drop `ui.group` and \
             `ui.groups`. Documents then nest each group's keys under its id."
                .to_string(),
        )
    }

    /// The first card-level field standing after a panel, a panel being a
    /// top-level `object` or a `ui.group`, where the field is neither. An
    /// editor draws such a field above every panel, so declaration order and
    /// display order part.
    fn field_after_object(label: &str, card: &CardSchema) -> Option<Diagnostic> {
        let panel = |field: &FieldSchema| {
            field.r#type == FieldType::Object
                || field.ui.as_ref().is_some_and(|ui| ui.group.is_some())
        };
        let first = card.fields.iter().position(|(_, field)| panel(field))?;
        let (after, _) = card
            .fields
            .iter()
            .skip(first)
            .find(|(_, field)| !panel(field))?;
        let (before, _) = card.fields.get_index(first).expect("found above");
        Some(
            Diagnostic::new(
                Severity::Warning,
                format!(
                    "Field '{after}' on '{label}' is declared after the object '{before}', \
                     but draws above every panel."
                ),
            )
            .with_code("quill::field_after_object".to_string())
            .with_hint(
                "Declare a card's fields outside any object before its first top-level \
                 object, or move the field into one."
                    .to_string(),
            ),
        )
    }

    fn field_parse_hint(field_value: &serde_json::Value) -> Option<String> {
        if spells(field_value, &|f| {
            f.get("ui").and_then(|ui| ui.get("title")).is_some()
        }) {
            return Some(
                "A field's label is its own `title:`, beside `description:`; `ui` holds no \
                 `title`."
                    .to_string(),
            );
        }
        spells(field_value, &|f| f.get("multiline").is_some()).then(|| {
            "A text or richtext field declares `shape:` where it declared `multiline:`: \
             drop `multiline: false`, and write `multiline: true` as `shape: lines` on a \
             `text` and as `shape: blocks` on a `richtext`, or `shape: lines` where it holds \
             lines and no list, heading or table."
                .to_string()
        })
    }

    /// Whether `name` is a snake_case identifier: a lowercase ASCII letter, then
    /// lowercase letters, digits and underscores. A field name and a matrix
    /// member id are spelled this way, an added item's key included.
    pub(crate) fn is_snake_case_identifier(name: &str) -> bool {
        let mut chars = name.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() => {}
            _ => return false,
        }

        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    }

    fn invalid_backend(id: &str) -> Diagnostic {
        let hint = match Self::snake_case_suggestion(id) {
            Some(fixed) if fixed != id && !SECTION_NAMES.contains(&fixed.as_str()) => {
                format!("Write 'backend: {fixed}'.")
            }
            _ => "Name the backend that renders this quill, such as 'typst'.".to_string(),
        };
        Diagnostic::new(
            Severity::Error,
            format!(
                "Invalid backend '{id}': quill.backend must be snake_case (a lowercase letter, \
                 then lowercase letters, digits, and underscores) and not the name of a \
                 'Quill.yaml' section."
            ),
        )
        .with_code("quill::invalid_backend".to_string())
        .with_hint(hint)
    }

    fn snake_case_suggestion(name: &str) -> Option<String> {
        use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
        let mut mapped = String::new();
        let mut prev: Option<char> = None;
        for c in name.nfkd().filter(|&c| !is_combining_mark(c)) {
            if c.is_uppercase() && prev.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit()) {
                mapped.push('_');
            }
            for lower in c.to_lowercase() {
                let kept = if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
                    lower
                } else {
                    '_'
                };
                if !(kept == '_' && mapped.ends_with('_')) {
                    mapped.push(kept);
                }
            }
            prev = Some(c);
        }
        let fixed = mapped
            .trim_start_matches(|c: char| !c.is_ascii_lowercase())
            .trim_end_matches('_');
        crate::version::is_quill_name(fixed).then(|| fixed.to_string())
    }

    /// `quill.requires` is `>=MAJOR.MINOR[.PATCH]`, a floor on this crate's
    /// version, which every Quillmark crate shares.
    fn check_release_floor(requires: &serde_json::Value) -> Result<(), Diagnostic> {
        use std::str::FromStr;
        let invalid = |shown: String| {
            Diagnostic::new(
                Severity::Error,
                format!("Invalid 'requires' value {shown} in 'quill' section"),
            )
            .with_code("quill::invalid_requires".to_string())
            .with_hint(
                "Write the oldest Quillmark this quill loads on as '>=1.3' or '>=1.3.0'."
                    .to_string(),
            )
        };
        let raw = requires
            .as_str()
            .ok_or_else(|| invalid(requires.to_string()))?;
        let floor = raw
            .strip_prefix(">=")
            .and_then(|v| crate::version::Version::from_str(v).ok())
            .ok_or_else(|| invalid(format!("'{raw}'")))?;
        let release = env!("CARGO_PKG_VERSION")
            .split(['-', '+'])
            .next()
            .unwrap_or_default();
        let running =
            crate::version::Version::from_str(release).expect("the crate version is semver");
        if floor > running {
            return Err(Diagnostic::new(
                Severity::Error,
                format!(
                    "This quill requires Quillmark {floor} or newer; this is Quillmark {}",
                    env!("CARGO_PKG_VERSION")
                ),
            )
            .with_code("quill::requires_unmet".to_string())
            .with_hint("Upgrade Quillmark, or load an older version of this quill.".to_string()));
        }
        Ok(())
    }

    /// Read the `schema:` block, whose entries are `document` and each card kind as
    /// peers, into the `document` and `card_kinds` sections the rest of the load
    /// reads.
    fn lift_schema(quill_yaml_val: &mut serde_json::Value, errors: &mut Vec<Diagnostic>) {
        let Some(top) = quill_yaml_val.as_object_mut() else {
            return;
        };
        for (key, moved) in [
            ("main", "schema.document"),
            ("document", "schema.document"),
            ("card_kinds", "schema.<kind>"),
        ] {
            if top.shift_remove(key).is_some() {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!("Unknown top-level section '{key}'"),
                    )
                    .with_code("quill::unknown_section".to_string())
                    .with_hint(format!(
                        "A quill declares its cards as entries of one `schema:` block: \
                         `{key}` is written as `{moved}`."
                    )),
                );
            }
        }
        let Some(schema) = top.shift_remove("schema") else {
            return;
        };
        let entries = match schema {
            serde_json::Value::Null => serde_json::Map::new(),
            serde_json::Value::Object(entries) => entries,
            _ => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "The `schema:` block must be a mapping of `document` and each card kind \
                         to its card schema."
                            .to_string(),
                    )
                    .with_code("quill::invalid_schema".to_string()),
                );
                return;
            }
        };
        let mut card_kinds = serde_json::Map::new();
        for (name, card) in entries {
            if name == "document" {
                top.insert(name, card);
            } else if SCHEMA_CARD_KEYS.contains(&name.as_str())
                && (name != "label" || card.is_string())
            {
                let mut message =
                    format!("`{name}` is a key of a card, and the `schema:` block holds cards");
                if name != "label" {
                    message.push_str(&format!(": no card kind can be named `{name}`"));
                }
                errors.push(
                    Diagnostic::new(Severity::Error, message + ".")
                        .with_code("quill::invalid_card_name".to_string())
                        .with_hint(format!(
                            "Move it onto the card it describes, `schema.document.{name}` for the \
                         document card."
                        )),
                );
            } else {
                card_kinds.insert(name, card);
            }
        }
        if !card_kinds.is_empty() {
            top.insert(
                "card_kinds".to_string(),
                serde_json::Value::Object(card_kinds),
            );
        }
    }

    /// Parse QuillConfig from YAML content while collecting non-fatal warnings.
    ///
    /// Returns `Ok((config, warnings))` on success, or `Err(errors)` containing all
    /// parse/validation errors when the config is invalid. Errors are collected
    /// exhaustively, except that `quill::requires_unmet` is reported alone.
    pub fn from_yaml_with_warnings(
        yaml_content: &str,
    ) -> Result<(Self, Vec<Diagnostic>), Vec<Diagnostic>> {
        let mut warnings: Vec<Diagnostic> = Vec::new();
        let mut errors: Vec<Diagnostic> = Vec::new();

        // Declaration order survives this only under serde_json's
        // `preserve_order`, which the ordering contract rides end to end.
        let mut quill_yaml_val: serde_json::Value = match crate::value::parse_yaml(yaml_content) {
            Ok(v) => v,
            Err(e) => {
                // Through `YamlError` so this shares the one saphyr adapter:
                // the parser's Rust API names stripped, the hint derived, and
                // the position carried as a `Location`.
                return Err(vec![
                    crate::error::YamlError::from_de(e, yaml_content)
                        .to_diagnostic("quill::yaml_parse_error", "Quill.yaml"),
                ]);
            }
        };

        Self::lift_schema(&mut quill_yaml_val, &mut errors);
        let section = |kind: &str| format!("schema.{kind}");
        let document_label = section("document");

        // Everything below reads this section, so its absence is fatal here.
        let quill_section = match quill_yaml_val.get("quill") {
            Some(v) => v,
            None => {
                return Err(vec![
                    Diagnostic::new(
                        Severity::Error,
                        "Missing required 'quill' section in Quill.yaml".to_string(),
                    )
                    .with_code("quill::missing_section".to_string())
                    .with_hint(
                        "Add a 'quill:' section with name, backend, version, and description."
                            .to_string(),
                    ),
                ]);
            }
        };

        // Ahead of every other check: a quill written for a newer Quillmark may
        // carry keys this one would report as typos.
        if let Some(requires) = quill_section.get("requires") {
            if let Err(diag) = Self::check_release_floor(requires) {
                if diag.code.as_deref() == Some("quill::requires_unmet") {
                    return Err(vec![diag]);
                }
                errors.push(diag);
            }
        }

        if let Some(quill_obj) = quill_section.as_object() {
            for key in quill_obj.keys() {
                if !QUILL_SECTION_KEYS.contains(&key.as_str()) {
                    errors.push(
                        Diagnostic::new(
                            Severity::Error,
                            format!("Unknown key '{}' in 'quill:' section", key),
                        )
                        .with_code("quill::unknown_key".to_string())
                        .with_hint(format!("Valid keys are: {}", QUILL_SECTION_KEYS.join(", "))),
                    );
                }
            }
        }

        let name = match quill_section.get("name").and_then(|v| v.as_str()) {
            Some(n) => {
                if !crate::version::is_quill_name(n) {
                    let mut diag = Diagnostic::new(
                        Severity::Error,
                        format!(
                            "Invalid Quill name '{}': quill.name must be snake_case \
                             (a lowercase letter, then lowercase letters, digits, and \
                             underscores), at most {} characters.",
                            n,
                            crate::version::MAX_QUILL_NAME_LEN
                        ),
                    )
                    .with_code("quill::invalid_name".to_string());
                    if let Some(fixed) = Self::snake_case_suggestion(n) {
                        diag = diag.with_hint(format!("Rename '{}' to '{}'", n, fixed));
                    } else if n.chars().count() > crate::version::MAX_QUILL_NAME_LEN {
                        diag = diag.with_hint(format!(
                            "Shorten '{}' to at most {} characters",
                            n,
                            crate::version::MAX_QUILL_NAME_LEN
                        ));
                    }
                    errors.push(diag);
                }
                n.to_string()
            }
            None => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "Missing required 'name' field in 'quill' section".to_string(),
                    )
                    .with_code("quill::missing_name".to_string())
                    .with_hint(
                        "Add 'name: your_quill_name' under the 'quill:' section.".to_string(),
                    ),
                );
                String::new()
            }
        };

        let backend = match quill_section.get("backend").and_then(|v| v.as_str()) {
            Some(b) => {
                if !Self::is_snake_case_identifier(b) || SECTION_NAMES.contains(&b) {
                    errors.push(Self::invalid_backend(b));
                }
                b.to_string()
            }
            None => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "Missing required 'backend' field in 'quill' section".to_string(),
                    )
                    .with_code("quill::missing_backend".to_string())
                    .with_hint("Add 'backend: typst' (or another supported backend).".to_string()),
                );
                String::new()
            }
        };

        let description = match quill_section.get("description").and_then(|v| v.as_str()) {
            Some(d) if !d.trim().is_empty() => d.to_string(),
            Some(_) => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "'description' field in 'quill' section cannot be empty".to_string(),
                    )
                    .with_code("quill::empty_description".to_string()),
                );
                String::new()
            }
            None => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "Missing required 'description' field in 'quill' section".to_string(),
                    )
                    .with_code("quill::missing_description".to_string())
                    .with_hint("Add a brief 'description:' of what this quill is for.".to_string()),
                );
                String::new()
            }
        };

        let version = match quill_section.get("version") {
            Some(serde_json::Value::String(raw)) => {
                use std::str::FromStr;
                let refusal = if raw.split('.').count() == 3 {
                    crate::version::Version::from_str(raw)
                        .err()
                        .map(|e| (e, "Write each segment as plain digits, such as '1.0.0'."))
                } else {
                    Some((
                        "expected MAJOR.MINOR.PATCH".to_string(),
                        "Write all three segments, MAJOR.MINOR.PATCH, such as '1.0.0'.",
                    ))
                };
                if let Some((e, hint)) = refusal {
                    errors.push(
                        Diagnostic::new(Severity::Error, format!("Invalid version '{raw}': {e}"))
                            .with_code("quill::invalid_version".to_string())
                            .with_hint(hint.to_string()),
                    );
                }
                raw.clone()
            }
            Some(_) => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "Invalid 'version' field: expected MAJOR.MINOR.PATCH text".to_string(),
                    )
                    .with_code("quill::invalid_version".to_string())
                    .with_hint(
                        "Write MAJOR.MINOR.PATCH, such as '1.10.0': YAML reads an unquoted \
                         '1.10' as a number."
                            .to_string(),
                    ),
                );
                String::new()
            }
            None => {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        "Missing required 'version' field in 'quill' section".to_string(),
                    )
                    .with_code("quill::missing_version".to_string())
                    .with_hint("Add 'version: 1.0.0' under the 'quill:' section.".to_string()),
                );
                String::new()
            }
        };

        let author = super::package_meta::parse_author(quill_section, &mut errors);
        let license = super::package_meta::parse_license(quill_section, &mut errors, &mut warnings);
        let homepage = super::package_meta::parse_homepage(quill_section, &mut errors);
        let exclude = super::exclude::parse_exclude(quill_section, &mut errors);

        let body_hint = format!(
            "Valid keys under 'body' are: {}.",
            BODY_CARD_SCHEMA_KEYS.join(", ")
        );

        let ui_section = Self::parse_card_ui(
            quill_section.get("ui"),
            "quill.ui",
            &document_label,
            &mut errors,
        );

        let mut backend_config = HashMap::new();
        if !backend.is_empty() {
            match quill_yaml_val.get(&backend) {
                None | Some(serde_json::Value::Null) => {}
                Some(serde_json::Value::Object(table)) => {
                    let keys = crate::backend::config_keys(&backend);
                    for (key, value) in table {
                        match keys {
                            Some(keys) if !keys.contains(&key.as_str()) => {
                                errors.push(crate::backend::unknown_config_key(&backend, key));
                            }
                            Some(_) if value.is_null() => {
                                errors.push(blank_key(&format!("{backend}.{key}")));
                            }
                            _ => {
                                backend_config
                                    .insert(key.clone(), QuillValue::from_json(value.clone()));
                            }
                        }
                    }
                }
                Some(_) => errors.push(crate::backend::invalid_config_section(&backend)),
            }
        }

        // `fields` earns a targeted hint: it is the most common shape mistake.
        if let Some(top_obj) = quill_yaml_val.as_object() {
            for key in top_obj.keys() {
                let is_known = key == "quill"
                    || key == "document"
                    || key == "card_kinds"
                    || (!backend.is_empty() && key == &backend);
                if is_known {
                    continue;
                }

                let mut diag = Diagnostic::new(
                    Severity::Error,
                    format!("Unknown top-level section '{}'", key),
                )
                .with_code("quill::unknown_section".to_string());

                diag = if key == "fields" {
                    diag.with_hint(
                        "A field is declared on a card: move `fields` under `schema.document`."
                            .to_string(),
                    )
                } else {
                    diag.with_hint(format!(
                        "Valid top-level sections are: quill, schema{}",
                        if backend.is_empty() {
                            String::new()
                        } else {
                            format!(", {}", backend)
                        }
                    ))
                };

                errors.push(diag);
            }
        }

        let mut document_def = quill_yaml_val
            .get("document")
            .and_then(|document_val| {
                Self::parse_card_schema_def(document_val, &document_label, &mut errors)
            })
            .unwrap_or_default();

        let document_fields = Self::parse_fields(
            &document_def.fields.take().unwrap_or_default(),
            &document_label,
            "field schema",
            &mut errors,
        );

        let document_ui = Self::parse_card_ui(
            document_def.ui.as_ref(),
            &format!("{document_label}.ui"),
            &document_label,
            &mut errors,
        );

        let document_body = Self::parse_body(
            document_def.body.as_ref(),
            &format!("{document_label}.body"),
            &body_hint,
            &mut errors,
        );

        let bibliography = Self::parse_bibliography(
            document_def.bibliography.as_ref(),
            &document_fields,
            &document_label,
            &mut errors,
        );

        if document_def.seed.is_some() {
            errors.push(
                Diagnostic::new(
                    Severity::Error,
                    format!("Invalid '{document_label}' block: `document` declares no `seed`."),
                )
                .with_code("quill::invalid_card_schema".to_string())
                .with_hint(
                    "`seed:` belongs on a card kind; a new document's starter content is its \
                     template."
                        .to_string(),
                ),
            );
        }

        let (document_name, document_title) =
            Self::parse_card_title(&mut document_def, &document_label, &mut errors);
        let document_description = document_def.description;
        let mut document = CardSchema {
            owed_title: None,
            name: "document".to_string(),
            label: document_name,
            description: document_description,
            fields: document_fields,
            ui: document_ui.or(ui_section),
            title: document_title,
            body: document_body,
            seed: None,
        };

        let mut card_kinds: Vec<CardSchema> = Vec::new();
        let mut kind_seeds = Vec::new();
        if let Some(card_kinds_val) = quill_yaml_val.get("card_kinds") {
            match card_kinds_val.as_object() {
                None => {
                    errors.push(
                        Diagnostic::new(
                            Severity::Error,
                            "'card_kinds' section must be an object (mapping of kind names to schemas)".to_string(),
                        )
                        .with_code("quill::invalid_card_kinds".to_string()),
                    );
                }
                Some(card_kinds_table) => {
                    for (card_name, card_value) in card_kinds_table {
                        if !crate::document::is_valid_kind_name(card_name) {
                            errors.push(
                                Diagnostic::new(
                                    Severity::Error,
                                    format!(
                                        "Invalid card-kind name '{}': names must match \
                                         [a-z_][a-z0-9_]* (lowercase letters, digits, and underscores only).",
                                        card_name
                                    ),
                                )
                                .with_code("quill::invalid_card_name".to_string()),
                            );
                            continue;
                        }
                        if card_name == "main" {
                            errors.push(
                                Diagnostic::new(
                                    Severity::Error,
                                    "Invalid card-kind name 'main': the document card is \
                                     declared as `document`, and no card can be of kind `main`."
                                        .to_string(),
                                )
                                .with_code("quill::invalid_card_name".to_string())
                                .with_hint(
                                    "Write `schema.main` as `schema.document`, and set \
                                     `quill.requires` to `\">=0.156\"`: an earlier release \
                                     reads `document` as an ordinary card kind."
                                        .to_string(),
                                ),
                            );
                            continue;
                        }

                        let label = section(card_name);
                        let mut card_def =
                            match Self::parse_card_schema_def(card_value, &label, &mut errors) {
                                Some(d) => d,
                                None => continue,
                            };

                        let raw_fields = card_def.fields.take().unwrap_or_default();
                        let fields = Self::parse_fields(
                            &raw_fields,
                            &label,
                            &format!("card_kind '{}' field", card_name),
                            &mut errors,
                        );

                        let card_ui = Self::parse_card_ui(
                            card_def.ui.as_ref(),
                            &format!("{}.ui", label),
                            &label,
                            &mut errors,
                        );

                        let card_body = Self::parse_body(
                            card_def.body.as_ref(),
                            &format!("{}.body", label),
                            &body_hint,
                            &mut errors,
                        );

                        if card_def.bibliography.is_some() {
                            errors.push(
                                Diagnostic::new(
                                    Severity::Error,
                                    format!(
                                        "Invalid '{label}' block: a card kind declares no \
                                         `bibliography`."
                                    ),
                                )
                                .with_code("quill::invalid_card_schema".to_string())
                                .with_hint(
                                    "A document has one bibliography, which every card cites: \
                                     declare it on `document`."
                                        .to_string(),
                                ),
                            );
                        }

                        let (card_label, card_title) =
                            Self::parse_card_title(&mut card_def, &label, &mut errors);

                        let card = CardSchema {
                            owed_title: None,
                            name: card_name.clone(),
                            label: card_label,
                            description: card_def.description,
                            fields,
                            ui: card_ui,
                            title: card_title,
                            body: card_body,
                            seed: None,
                        };
                        if let Some(seed) = card_def.seed {
                            let unparsed: Vec<String> = raw_fields
                                .into_iter()
                                .map(|(key, _)| key)
                                .filter(|key| !card.fields.contains_key(key))
                                .collect();
                            kind_seeds.push((card_kinds.len(), seed, unparsed));
                        }
                        card_kinds.push(card);
                    }
                }
            }
        }

        // Every card the read-only checks below walk, under the label each names
        // it by. The checks stay one loop apiece: a diagnostic's position in the
        // vector is check-major, not card-major.
        let labeled: Vec<(String, &CardSchema)> = std::iter::once(&document)
            .chain(&card_kinds)
            .map(|card| (section(&card.name), card))
            .collect();

        for (label, card) in &labeled {
            Self::validate_label_literal(card.label.as_deref(), label, &mut errors);
            Self::validate_one_title(label, card, &mut errors);
        }

        // An acroform quill prints into a fixed set of boxes: every box from
        // the document card, and every value as typed text, so no answer is one
        // the form cannot show.
        if backend == "acroform" {
            if let Some(card) = card_kinds.first() {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "Card kind `{name}` is declared, but the acroform backend fills \
                             one fixed form from the document card's fields.",
                            name = card.name
                        ),
                    )
                    .with_code("quill::card_kinds_unsupported".to_string())
                    .with_hint(
                        "Declare the fields under `document`, one per box, or render the quill \
                         with the typst backend."
                            .to_string(),
                    ),
                );
            }
            if document.body_enabled() {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "'{document_label}' declares `body:`, but the acroform backend fills a \
                             fixed form, which has no box for prose."
                        ),
                    )
                    .with_code("quill::body_unsupported".to_string())
                    .with_hint(
                        "Drop `body:`, or bind the prose to a `text` field with `shape: lines`."
                            .to_string(),
                    ),
                );
            }
            if document.title.is_some() {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "'{document_label}' declares `title:`, but the acroform backend fills a \
                             fixed form from the document card's fields."
                        ),
                    )
                    .with_code("quill::title_unsupported".to_string())
                    .with_hint(
                        "Declare the title as a one-line `text` field bound to a box. A \
                         `title:` of text is read as the label."
                            .to_string(),
                    ),
                );
            }
            if bibliography.is_some() {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "'{document_label}' declares `bibliography:`, but the acroform \
                             backend fills a fixed form, which has no place for a list of works."
                        ),
                    )
                    .with_code("quill::bibliography_unsupported".to_string())
                    .with_hint("Render the quill with the typst backend.".to_string()),
                );
            }
            if let Some((owner, declared)) = document
                .fields
                .iter()
                .find_map(|(name, field)| untypable_path(field, name))
            {
                errors.push(
                    Diagnostic::new(
                        Severity::Error,
                        format!(
                            "Field '{owner}' on '{document_label}' declares {declared}, but the \
                             acroform backend fills a box with typed text, which holds no \
                             such value."
                        ),
                    )
                    .with_code("quill::untypable_field".to_string())
                    .with_hint(
                        "Declare it `text` (`shape: lines` for a box of several lines), \
                         `date`, or an array of one-line `text`."
                            .to_string(),
                    ),
                );
            }
        }

        // An acroform quill fills a fixed form, which has no widget for a
        // picture.
        if backend == "acroform" {
            for (label, card) in &labeled {
                if let Some(owner) = card
                    .fields
                    .iter()
                    .find_map(|(name, field)| image_path(field, name))
                {
                    errors.push(
                        Diagnostic::new(
                            Severity::Error,
                            format!(
                                "Field '{owner}' on '{label}' declares `type: image`, but the \
                                 acroform backend fills a fixed form and draws no pictures."
                            ),
                        )
                        .with_code("quill::image_unsupported".to_string())
                        .with_hint("Render the quill with the typst backend.".to_string()),
                    );
                }
            }
        }

        // An acroform quill binds a widget to each address its schema declares,
        // and an added item's address is the document's.
        if backend == "acroform" {
            for (label, card) in &labeled {
                let found = card
                    .fields
                    .iter()
                    .find_map(|(name, field)| open_matrix_path(field, name));
                if let Some(owner) = found {
                    errors.push(
                        Diagnostic::new(
                            Severity::Error,
                            format!(
                                "Field '{owner}' on '{label}' declares `open: true`, but the \
                                 acroform backend fills a fixed form and has no widget for an \
                                 item a document adds."
                            ),
                        )
                        .with_code("quill::open_matrix_unsupported".to_string())
                        .with_hint(
                            "Drop `open: true`, or render the quill with the typst backend."
                                .to_string(),
                        ),
                    );
                }
            }
        }

        for (label, card) in &labeled {
            Self::validate_card_field_count(label, card, &mut errors);
        }

        for (label, card) in &labeled {
            if !uses_groups(card) {
                continue;
            }
            warnings.push(Self::deprecated_groups(label));
            Self::validate_card_groups(label, card, &mut errors);
        }

        // Import every richtext `default` literal: this is where
        // one-line violations and malformed richtext literals surface
        // as load errors. A `default` is cached as its canonical-content
        // companion, a pure function of the Quill.yaml bytes and never
        // serialized, which the render floor reads instead of re-importing the
        // markdown per document.
        populate_card_content(&mut document, &document_label, &mut errors);
        for card in &mut card_kinds {
            let label = section(&card.name);
            populate_card_content(card, &label, &mut errors);
        }
        for card in std::iter::once(&mut document).chain(&mut card_kinds) {
            take_owed_title(card);
        }

        for (index, seed, unparsed) in kind_seeds {
            let card = &card_kinds[index];
            let seed =
                Self::parse_card_seed(&seed, card, &section(&card.name), &unparsed, &mut errors);
            card_kinds[index].seed = seed;
        }

        if !errors.is_empty() {
            return Err(errors);
        }

        order_groups(&mut document);
        for card in &mut card_kinds {
            order_groups(card);
        }
        warnings.extend(Self::field_after_object(&document_label, &document));
        for card in &card_kinds {
            warnings.extend(Self::field_after_object(&section(&card.name), card));
        }

        Ok((
            QuillConfig {
                name,
                description,
                document,
                bibliography,
                card_kinds,
                backend,
                version,
                author,
                license,
                homepage,
                exclude,
                backend_config,
            },
            warnings,
        ))
    }
}

fn blank_key(at: &str) -> Diagnostic {
    Diagnostic::new(Severity::Error, format!("`{at}` has no value."))
        .with_code("quill::blank_key".to_string())
        .with_hint("Give it a value, or remove the key.".to_string())
}

/// Whether a card spells the legacy group syntax: a field's `ui.group`, or the
/// card's `ui.groups`.
fn uses_groups(card: &CardSchema) -> bool {
    card.ui.as_ref().is_some_and(|ui| ui.groups.is_some())
        || card
            .fields
            .values()
            .any(|field| field.ui.as_ref().is_some_and(|ui| ui.group.is_some()))
}

/// Order a loaded card's groups: fields in display order (ungrouped first,
/// then each group's in registry order), and a registry entry no field names
/// dropped.
fn order_groups(card: &mut CardSchema) {
    let Some(GroupRegistry(registry)) = card.ui.as_mut().and_then(|ui| ui.groups.take()) else {
        return;
    };
    let group_of = |field: &FieldSchema| field.ui.as_ref().and_then(|ui| ui.group.clone());
    let (mut fields, mut grouped): (IndexMap<_, _>, IndexMap<_, _>) =
        std::mem::take(&mut card.fields)
            .into_iter()
            .partition(|(_, field)| group_of(field).is_none());
    let mut kept = Vec::new();
    for group in registry {
        let held: Vec<String> = grouped
            .iter()
            .filter(|(_, field)| group_of(field).as_ref() == Some(&group.id))
            .map(|(name, _)| name.clone())
            .collect();
        if held.is_empty() {
            continue;
        }
        for name in held {
            let (name, field) = grouped.shift_remove_entry(&name).expect("held above");
            fields.insert(name, field);
        }
        kept.push(group);
    }
    fields.extend(grouped);
    card.fields = fields;
    card.ui = (!kept.is_empty()).then(|| UiCardSchema {
        groups: Some(GroupRegistry(kept)),
    });
}

/// Whether `here` holds for a raw field schema or any field schema nested in
/// it.
fn spells(field: &serde_json::Value, here: &dyn Fn(&serde_json::Value) -> bool) -> bool {
    let schemas = |key: &str| {
        field
            .get(key)
            .and_then(|v| v.as_object())
            .into_iter()
            .flat_map(|m| m.values())
    };
    here(field)
        || field.get("items").is_some_and(|f| spells(f, here))
        || schemas("properties").any(|f| spells(f, here))
        || schemas("variants")
            .filter_map(|world| world.as_object())
            .flat_map(|world| world.values())
            .any(|f| spells(f, here))
}

/// The field-name path (`rows[].quals`) of the first open matrix in `field`'s
/// type tree, `owner` naming `field` itself.
/// The field-name path of the first `image` cell `field` declares at any
/// depth, `owner` naming `field` itself.
fn image_path(field: &FieldSchema, owner: &str) -> Option<String> {
    if field.r#type == super::FieldType::Image {
        return Some(owner.to_string());
    }
    let cells = field.properties.iter().flatten().chain(
        field
            .variants
            .iter()
            .flat_map(|variants| variants.values())
            .flatten(),
    );
    cells
        .map(|(name, child)| (format!("{owner}.{name}"), child))
        .chain(
            [&field.items, &field.member, &field.added_item]
                .into_iter()
                .flatten()
                .map(|child| (format!("{owner}[]"), child)),
        )
        .find_map(|(path, child)| image_path(child, &path))
}

/// The field-name path of the first cell in `field`'s type tree that a box's
/// typed text cannot hold, with what it declares: formatted prose, a date with
/// a time, or a list of values that are not one line of text each. A list of
/// records is typed a cell at a time, so its cells are what is checked.
fn untypable_path(field: &FieldSchema, owner: &str) -> Option<(String, &'static str)> {
    use super::FieldType as T;
    let here = match &field.r#type {
        T::RichText { .. } => Some("`richtext`"),
        T::DateTime => Some("`datetime`"),
        T::Array => match field.items.as_deref().map(|items| &items.r#type) {
            Some(T::Text { shape: Shape::Line } | T::Object) => None,
            _ => Some("an array whose items are not one-line `text`"),
        },
        _ => None,
    };
    if let Some(declared) = here {
        return Some((owner.to_string(), declared));
    }
    field
        .properties
        .iter()
        .flatten()
        .chain(
            field
                .variants
                .iter()
                .flat_map(|variants| variants.values())
                .flatten(),
        )
        .map(|(name, child)| (format!("{owner}.{name}"), child))
        .chain(
            [&field.items, &field.member, &field.added_item]
                .into_iter()
                .flatten()
                .map(|child| (format!("{owner}[]"), child)),
        )
        .find_map(|(path, child)| untypable_path(child, &path))
}

fn open_matrix_path(field: &FieldSchema, owner: &str) -> Option<String> {
    if field.r#type.is_open_matrix() {
        return Some(owner.to_string());
    }
    let cells = field.properties.iter().flatten().chain(
        field
            .variants
            .iter()
            .flat_map(|variants| variants.values())
            .flatten(),
    );
    cells
        .map(|(name, child)| (format!("{owner}.{name}"), child))
        .chain(
            field
                .items
                .iter()
                .map(|items| (format!("{owner}[]"), items)),
        )
        .find_map(|(path, child)| open_matrix_path(child, &path))
}

/// The first `{field}` token in `text`, braces included: a `{`, a snake_case
/// identifier, a `}`.
fn template_token(text: &str) -> Option<&str> {
    let mut from = 0;
    while let Some(open) = text[from..].find('{').map(|i| from + i) {
        let close = open + 1 + text[open + 1..].find('}')?;
        if QuillConfig::is_snake_case_identifier(&text[open + 1..close]) {
            return Some(&text[open..=close]);
        }
        from = open + 1;
    }
    None
}

/// Whether a field's type tree contains any content leaf: the gate for caching
/// a content companion. Both `richtext` and its literal-codec sibling `text`
/// are content leaves; a scalar (`integer`, `enum`, …) never carries one; an
/// `array<richtext>`, an `object` with a content property and an open `matrix`
/// (its added items' `title`) do.
pub(crate) fn field_contains_content(field: &FieldSchema) -> bool {
    match &field.r#type {
        FieldType::RichText { .. } | FieldType::Text { .. } => true,
        FieldType::Array => field.items.as_deref().is_some_and(field_contains_content),
        // A matrix's columns are its content-bearing cells; its member and added
        // item schemas copy them, so the columns answer for all three, beside
        // the added item's own `title`.
        FieldType::Matrix { open: true, .. } => true,
        FieldType::Object | FieldType::Matrix { .. } => field
            .properties
            .as_ref()
            .is_some_and(|p| p.values().any(|f| field_contains_content(f))),
        // A variant container bears content when any world's cell does. Which
        // world is live is a value-time fact and this is a schema question, so
        // the union answers it: a cell that can hold content means the
        // container's companions, resting form and seed must all handle one.
        FieldType::Enum { .. } => field.variants.as_ref().is_some_and(|v| {
            v.values()
                .flat_map(|set| set.values())
                .any(|f| field_contains_content(f))
        }),
        _ => false,
    }
}

/// JSON equality with numbers compared by value, so `1.0` is `1`.
fn same_value(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value;
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_value(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same_value(v, w)))
        }
        _ => a == b,
    }
}

/// Populate a field's `default_content` companion cache from its markdown
/// literal, and every nested declaration's from its own, checking each
/// `example:` by the same import. No-op where the type tree bears no content
/// leaf, since nothing below it does either; a failed import or a one-line
/// violation is appended to `errors` as a load diagnostic. The walk covers
/// every declaration position: the render floor reads the companion off
/// whichever declaration it resolves, so a gap would blank-fill and drop the
/// author's `default:` silently.
///
/// `card` labels the owning card and `path` the field's declaration path
/// (`dict.note`, `rows[].note`, `c.variants.CUI.note`), the spelling
/// `validate_field_constraints` uses, so the two load passes anchor a
/// diagnostic the same way.
fn populate_field_content(
    field: &mut FieldSchema,
    card: &str,
    path: &str,
    errors: &mut Vec<Diagnostic>,
) {
    if !field_contains_content(field) {
        return;
    }
    let owner = format!("{card} field `{path}`");
    if let Some(default) = field.default.clone() {
        match literal_content(&default, field, &format!("{owner} `default`")) {
            Ok(content) => field.default_content = content,
            Err(d) => errors.push(d),
        }
    }
    let example = field.example.as_ref();
    if let Some(Err(mut d)) =
        example.map(|example| literal_content(example, field, &format!("{owner} `example`")))
    {
        if d.code.as_deref() == Some("quill::richtext_default_import") {
            d.code = Some("quill::richtext_example_import".to_string());
        }
        errors.push(d);
    }
    if let Some(props) = field.properties.as_mut() {
        for (name, prop) in props.iter_mut() {
            populate_field_content(prop, card, &format!("{path}.{name}"), errors);
        }
    }
    if let Some(variants) = field.variants.as_mut() {
        for (member, set) in variants.iter_mut() {
            for (name, cell) in set.iter_mut() {
                let nested = format!("{path}.variants.{member}.{name}");
                populate_field_content(cell, card, &nested, errors);
            }
        }
    }
    if let Some(items) = field.items.as_mut() {
        populate_field_content(items, card, &format!("{path}[]"), errors);
    }
    // The member schemas carry copies of the columns, taken before the imports
    // above, so a matrix re-derives them rather than importing each literal
    // again.
    if matches!(field.r#type, FieldType::Matrix { .. }) {
        field.rebuild_matrix_members();
    }
}

/// Populate every content companion on a card: its title's, each field's
/// `default` and each nested declaration's. The card's `body.example` is imported as a check,
/// any construct the import drops included, and cached nowhere.
fn populate_card_content(card: &mut CardSchema, label: &str, errors: &mut Vec<Diagnostic>) {
    for (name, field) in card.fields.iter_mut() {
        populate_field_content(field, label, name, errors);
    }
    if let Some(title) = card.title.as_mut() {
        populate_field_content(title.field_mut(), label, TITLE_KEY, errors);
    }
    let Some(example) = card.body.as_ref().and_then(|b| b.example.as_deref()) else {
        return;
    };
    let reason = match quillmark_content::markdown::from_markdown(example) {
        Err(e) => e.to_string(),
        Ok(imported) => match imported.warnings.first() {
            None => return,
            Some(dropped) => format!("the import drops `{}`", dropped.construct),
        },
    };
    errors.push(
        Diagnostic::new(
            Severity::Error,
            format!("Failed to import {label} `body.example`: {reason}"),
        )
        .with_code("quill::richtext_example_import".to_string())
        .with_hint("Write the example as markdown a body holds as written.".to_string()),
    );
}

/// Take the `default:` off a field named `title`, to
/// [`owed_title`](CardSchema::owed_title).
fn take_owed_title(card: &mut CardSchema) {
    let Some(field) = card.fields.get_mut(crate::document::TITLE_FIELD) else {
        return;
    };
    field.default = None;
    card.owed_title = field
        .default_content
        .take()
        .and_then(|title| crate::document::payload::as_title(title.as_json())?);
}

/// Compute the canonical-content form of a richtext-bearing `default`,
/// importing every markdown leaf once and enforcing
/// the one-line constraint. Recurses through `array` / `object` shapes, converting
/// only their richtext leaves and passing other elements through unchanged.
/// `Ok(None)` when the literal carries no importable richtext (a null value, or
/// a field the gate already cleared as non-richtext); `Err` is a load error.
fn literal_content(
    value: &QuillValue,
    field: &FieldSchema,
    label: &str,
) -> Result<Option<QuillValue>, Diagnostic> {
    let json = value.as_json();
    // Null ≡ absent: no data to import, so no companion is cached.
    if json.is_null() {
        return Ok(None);
    }
    match &field.r#type {
        FieldType::RichText { shape } => {
            use crate::document::{ContentDecodeError as D, RichtextValueError as E};
            crate::document::canonical_richtext_value(json, *shape)
                .map(|(content, _)| Some(QuillValue::from_json(content)))
                .map_err(|e| match e {
                    E::Decode(D::BadMarkdown(m)) => {
                        richtext_literal_error(label, &format!("markdown import failed: {m}"))
                    }
                    E::Decode(D::NotContent(m)) => {
                        richtext_literal_error(label, &format!("not a valid richtext content: {m}"))
                    }
                    E::Unshaped => richtext_literal_error(
                        label,
                        "expected a markdown string (richtext literals are authored as markdown)",
                    ),
                    E::NotSingleLine => single_line_error(label, "richtext"),
                    E::NotLines => richtext_literal_error(label, RICHTEXT_LINES_REASON),
                })
        }
        FieldType::Text { shape } => {
            let multiline = &(*shape != Shape::Line);
            // Shares the one object-vs-string dispatch with the validation
            // shape check.
            let rt = match crate::document::Codec::Text.decode_value(json) {
                Some(Ok(rt)) => rt.content,
                Some(Err(e)) => {
                    return Err(literal_error(
                        "text",
                        label,
                        &format!("not a valid text content: {}", e.into_message()),
                    ));
                }
                None => {
                    return Err(literal_error(
                        "text",
                        label,
                        "expected a text string (text literals are authored as literal text)",
                    ));
                }
            };
            if !rt.is_plain() {
                return Err(literal_error(
                    "text",
                    label,
                    "text carries no marks, islands, or block formatting",
                ));
            }
            let rt = if *multiline {
                rt
            } else {
                crate::document::trim_line_end(rt)
            };
            if !*multiline && !rt.is_inline() {
                return Err(single_line_error(label, "text"));
            }
            Ok(Some(QuillValue::from_json(crate::document::stored_as(
                None,
                &rt,
                quillmark_content::model::Codec::Plain,
            ))))
        }
        FieldType::Array => {
            let Some(items) = field.items.as_deref() else {
                return Ok(None);
            };
            if !field_contains_content(items) {
                return Ok(None);
            }
            let arr = json.as_array().cloned().unwrap_or_default();
            let mut out = Vec::with_capacity(arr.len());
            for (idx, elem) in arr.iter().enumerate() {
                let elem_v = QuillValue::from_json(elem.clone());
                let content =
                    literal_content(&elem_v, items, &format!("{label}[{idx}]"))?.unwrap_or(elem_v);
                out.push(content.into_json());
            }
            Ok(Some(QuillValue::from_json(serde_json::Value::Array(out))))
        }
        FieldType::Object => {
            let Some(props) = field.properties.as_ref() else {
                return Ok(None);
            };
            if !props.values().any(|f| field_contains_content(f)) {
                return Ok(None);
            }
            let obj = json.as_object().cloned().unwrap_or_default();
            let mut out = serde_json::Map::new();
            for (k, v) in &obj {
                let converted = match props.get(k) {
                    Some(pschema) => {
                        let pv = QuillValue::from_json(v.clone());
                        literal_content(&pv, pschema, &format!("{label}.{k}"))?
                            .map(QuillValue::into_json)
                            .unwrap_or_else(|| v.clone())
                    }
                    None => v.clone(),
                };
                out.insert(k.clone(), converted);
            }
            Ok(Some(QuillValue::from_json(serde_json::Value::Object(out))))
        }
        // Each held member's mapping imports as the object its member schema
        // is; a bare tick carries no content.
        FieldType::Matrix { .. } => {
            let Some(obj) = json.as_object() else {
                return Ok(None);
            };
            let mut out = serde_json::Map::new();
            for (id, member) in obj {
                let converted = match field.matrix_member(id, member) {
                    Some(schema) if member.is_object() => {
                        let mv = QuillValue::from_json(member.clone());
                        literal_content(&mv, schema, &format!("{label}.{id}"))?
                            .map(QuillValue::into_json)
                            .unwrap_or_else(|| member.clone())
                    }
                    _ => member.clone(),
                };
                out.insert(id.clone(), converted);
            }
            Ok(Some(QuillValue::from_json(serde_json::Value::Object(out))))
        }
        _ => Ok(None),
    }
}

/// A load diagnostic for a `richtext` schema literal that failed to import.
/// Whether the literal `value`, declared by `field`, names any image.
fn names_image(field: &FieldSchema, value: &serde_json::Value) -> bool {
    let mut any = false;
    super::image::each_field_image(field, value, &DocPath::new(), &mut |_, _| any = true);
    any
}

/// A quill holds no attachments, so an image in a literal draws nothing and
/// an example holding one could never pass `check`.
fn image_literal_error(slot: &str, label: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Error,
        format!("`{label}` names an image in its `{slot}:`, and a quill supplies no images."),
    )
    .with_code("quill::image_literal".to_string())
    .with_hint(
        "Remove it. A plate that wants a placeholder draws its own asset when the field is `none`."
            .to_string(),
    )
}

fn richtext_literal_error(label: &str, reason: &str) -> Diagnostic {
    literal_error("richtext", label, reason)
}

/// A load diagnostic for a content schema literal of `type` that failed to
/// import.
fn literal_error(r#type: &str, label: &str, reason: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Error,
        format!("Failed to import {type} {label}: {reason}"),
    )
    .with_code("quill::richtext_default_import".to_string())
}

/// A load diagnostic for a one-line `text` or `richtext` schema literal whose
/// content spans more than a single line or paragraph.
fn single_line_error(label: &str, r#type: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Error,
        format!(
            "{type} {label} must be a single line (no blank lines, headings, lists, \
             quotes, or tables)"
        ),
    )
    .with_code("validation::not_single_line".to_string())
    .with_hint(format!(
        "Reduce the value to one line, or declare `shape: lines` where a `{type}` field holds it. \
         A title is always one line."
    ))
}

#[cfg(test)]
impl QuillConfig {
    /// The config, or every load diagnostic joined into one pretty string.
    /// Flattening `Vec<Diagnostic>` drops code, hint, and location, so the
    /// shape stays off the published surface; a test asserting on message text
    /// is the one caller that loss costs nothing.
    /// [`from_yaml_with_warnings`](Self::from_yaml_with_warnings) is the real
    /// load path.
    pub(crate) fn from_yaml(yaml_content: &str) -> Result<Self, String> {
        Self::from_yaml_with_warnings(yaml_content)
            .map(|(config, _warnings)| config)
            .map_err(|diags| {
                diags
                    .iter()
                    .map(|d| d.fmt_pretty())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
    }
}
