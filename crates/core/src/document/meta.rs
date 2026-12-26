//! Validation helpers for card-yaml `$`-prefixed system metadata, shared by the
//! parser, the editor surface, and the storage DTO: stripping the closed set of
//! `$` keys out of a parsed YAML mapping into typed [`super::PayloadItem`]s, and
//! checking `$kind` name conformance.

use std::str::FromStr;

use serde_json::Value as JsonValue;

use super::payload::{MetaKey, PayloadItem};
use crate::error::ParseError;
use crate::version::QuillReference;

/// The `$key` string a system-metadata [`PayloadItem`] variant corresponds
/// to, or `None` for non-system variants ([`PayloadItem::Field`] and
/// [`PayloadItem::Comment`]).
pub(super) fn meta_key(item: &PayloadItem) -> Option<&'static str> {
    match item {
        PayloadItem::Quill { .. } => Some("$quill"),
        PayloadItem::Id { .. } => Some("$id"),
        PayloadItem::Meta { key, .. } => Some(key.as_str()),
        PayloadItem::Field { .. } | PayloadItem::Comment { .. } => None,
    }
}

/// The `$` entries of one block.
#[derive(Debug, Default)]
pub(super) struct MetaItems {
    pub kind: Option<String>,
    pub items: Vec<PayloadItem>,
}

/// Extract `$`-prefixed reserved keys into the `$kind` and typed
/// system-metadata [`PayloadItem`]s in source order, removing them from `payload` so the caller
/// builds the user-field portion from what remains.
///
/// The accepted keys are the closed set `{$quill, $kind, $id, $ext, $seed}`;
/// any other `$` key is a parse error. `$quill` and `$kind` require string
/// scalars, `$ext` and `$seed` a mapping. `$id` takes any value: a null as
/// no `$id`, a string as written, and anything else as its JSON text (YAML's
/// `0x1F` reads as `31`), since a settle re-mints an id outside the grammar
/// rather than refusing the card. Duplicates cannot arise
/// here: the YAML parser rejects them first.
pub(super) fn extract_meta_items(payload: &mut JsonValue) -> Result<MetaItems, ParseError> {
    let map = match payload {
        JsonValue::Object(m) => m,
        _ => return Ok(MetaItems::default()),
    };

    let dollar_keys: Vec<String> = map.keys().filter(|k| k.starts_with('$')).cloned().collect();

    let mut out = MetaItems::default();
    for key in dollar_keys {
        let value = map
            .shift_remove(&key)
            .expect("key was just enumerated from the same map");
        let meta = match key.as_str() {
            "$quill" => {
                let s = require_string("$quill reference", value)?;
                let reference = QuillReference::from_str(&s).map_err(|reason| {
                    ParseError::InvalidQuillReference {
                        value: s.clone(),
                        reason,
                    }
                })?;
                PayloadItem::Quill { reference }
            }
            "$kind" => {
                let s = match value {
                    JsonValue::String(s) => s,
                    other => {
                        return Err(ParseError::InvalidStructure(format!(
                            "Invalid `$kind` value: a card kind must be a string \
                             matching `[a-z_][a-z0-9_]*` (got {})",
                            yaml_type_name(&other)
                        )));
                    }
                };
                if !is_valid_kind_name(&s) {
                    return Err(ParseError::InvalidStructure(format!(
                        "Invalid `$kind` value '{}': a card kind must match \
                         `[a-z_][a-z0-9_]*`",
                        s
                    )));
                }
                out.kind = Some(s);
                continue;
            }
            "$id" => match value {
                JsonValue::Null => continue,
                JsonValue::String(s) => PayloadItem::Id { value: s },
                other => PayloadItem::Id {
                    value: other.to_string(),
                },
            },
            "$ext" | "$seed" => {
                let meta_key = MetaKey::from_key_str(&key).expect("matched $ext/$seed above");
                match value {
                    JsonValue::Object(map) => PayloadItem::Meta {
                        key: meta_key,
                        value: map,
                    },
                    other => {
                        return Err(ParseError::InvalidStructure(format!(
                            "Invalid `{}` value: expected a mapping, got {}",
                            meta_key.as_str(),
                            yaml_type_name(&other)
                        )));
                    }
                }
            }
            other => {
                return Err(ParseError::InvalidStructure(format!(
                    "Unknown `{}` system-metadata key: the card-yaml block \
                     accepts only `$quill`, `$kind`, `$id`, `$ext`, and `$seed`",
                    other
                )));
            }
        };
        out.items.push(meta);
    }

    Ok(out)
}

fn require_string(label: &str, value: JsonValue) -> Result<String, ParseError> {
    match value {
        JsonValue::String(s) => Ok(s),
        other => Err(ParseError::InvalidStructure(format!(
            "Invalid {}: expected a string scalar, got {}",
            label,
            yaml_type_name(&other)
        ))),
    }
}

pub(super) fn yaml_type_name(value: &JsonValue) -> &'static str {
    match value {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "boolean",
        JsonValue::Number(_) => "number",
        JsonValue::String(_) => "string",
        JsonValue::Array(_) => "sequence",
        JsonValue::Object(_) => "mapping",
    }
}

/// `true` when `name` matches `[a-z_][a-z0-9_]*`.
pub fn is_valid_kind_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !first.is_ascii_lowercase() && first != '_' {
        return false;
    }
    for ch in chars {
        if !ch.is_ascii_lowercase() && !ch.is_ascii_digit() && ch != '_' {
            return false;
        }
    }
    true
}

/// Validate a composable card kind: `[a-z_][a-z0-9_]*`, and not the reserved
/// root kind `"main"`. The single source of truth for the rule, so it cannot
/// drift between the editor and reader paths.
pub fn validate_composable_kind(kind: &str) -> Result<(), CardKindError> {
    if !is_valid_kind_name(kind) {
        return Err(CardKindError::InvalidName);
    }
    if kind == "main" {
        return Err(CardKindError::Reserved);
    }
    Ok(())
}

/// Reason [`validate_composable_kind`] rejected a kind string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKindError {
    /// Kind did not match `[a-z_][a-z0-9_]*`.
    InvalidName,
    /// Kind was `"main"`, reserved for the document root.
    Reserved,
}
