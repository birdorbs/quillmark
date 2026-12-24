//! The plate data as `quillmark-data.tex`.

use quillmark_content::model::{Content, IMAGE_SRC, Island, IslandType};
use quillmark_core::quill::{
    QUILLMARK_IMAGE_KEY, QUILLMARK_ROSTER_KEY, QUILLMARK_SHAPE_KEY, QuillConfig, SchemaCodec,
    build_transform_schema,
};
use serde_json::{Map, Value};

use crate::emit::{self, Draw};
use crate::escape;

const CONTENT: &str = "application/quillmark-content+json";

/// Every content value of `data`, by its plate address.
pub(crate) fn contents(config: &QuillConfig, data: &Value) -> Vec<(String, Content)> {
    let mut found = Vec::new();
    walk(config, data, &mut |at, leaf| {
        if let Leaf::Content(value, _) = leaf
            && let Some(content) = read(value)
        {
            found.push((at.to_string(), content));
        }
    });
    found
}

/// Every attachment key `data` names, with the plate address naming it.
pub(crate) fn images(config: &QuillConfig, data: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (at, content) in contents(config, data) {
        let mut islands: Vec<&Island> = content.islands.iter().collect();
        while let Some(island) = islands.pop() {
            islands.extend(island.slots.values().flat_map(|s| &s.islands));
            if island.island_type == IslandType::Image
                && let Some(key) = island.props.get(IMAGE_SRC).and_then(Value::as_str)
            {
                found.push((at.clone(), key.to_string()));
            }
        }
    }
    walk(config, data, &mut |at, leaf| {
        if let Leaf::Image(key) = leaf
            && !key.is_empty()
        {
            found.push((at.to_string(), key.to_string()));
        }
    });
    found
}

/// The definitions `quillmark.sty` reads fields from, and the fields it places,
/// each by the number its `\qm@place` gives it.
pub(crate) fn definitions(
    config: &QuillConfig,
    data: &Value,
    draw: &Draw,
) -> (String, Vec<Placed>) {
    let mut out = String::new();
    let mut placed = Vec::new();
    walk(config, data, &mut |at, leaf| {
        let content = match &leaf {
            Leaf::Count(_) => return define(&mut out, at, leaf, draw),
            Leaf::Content(value, _) => read(value).map(|c| c.text.chars().count()),
            _ => None,
        };
        out.push_str(&format!("\\qm@place{{{at}}}{{{}}}\n", placed.len()));
        placed.push(Placed {
            field: at.to_string(),
            content,
        });
        define(&mut out, at, leaf, draw);
    });
    (out, placed)
}

/// A field a plate may print, and its length in characters where it is content.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    pub(crate) field: String,
    pub(crate) content: Option<usize>,
}

fn define(out: &mut String, at: &str, leaf: Leaf<'_>, draw: &Draw) {
    match leaf {
        Leaf::Content(value, inline) => {
            let content = read(value).unwrap_or_else(Content::empty);
            let blank = content.text.trim().is_empty();
            set(out, at, blank, &emit::content(&content, inline, draw));
        }
        Leaf::Date(date) => {
            let mut parts = date.split(['-', 'T', ':']);
            set(out, at, date.is_empty(), &printed(date));
            for name in ["year", "month", "day", "hour", "minute"] {
                let part = parts.next().unwrap_or("0").trim_start_matches('0');
                let part = if part.is_empty() { "0" } else { part };
                set(out, &format!("{at}.{name}"), date.is_empty(), part);
            }
        }
        Leaf::Image(key) => {
            let file = draw.images.get(key);
            let tex = file.map(|f| format!("\\qmimage{{{f}}}"));
            set(out, at, tex.is_none(), &tex.unwrap_or_default());
        }
        Leaf::Scalar(text) => {
            set(out, at, text.is_empty(), &printed(text));
            // `\detokenize` doubles a `#` and needs its braces balanced, so
            // only a value spelled as an identifier or a number compares.
            let plain = |c: char| c.is_ascii_alphanumeric() || "_-.+".contains(c);
            if text.chars().all(plain) {
                out.push_str(&format!("\\qm@setraw{{{at}}}{{{text}}}\n"));
            }
        }
        Leaf::Member(title, held) => set(out, at, !held, &printed(title)),
        Leaf::Count(n) => set(out, &format!("{at}.count"), n == 0, &n.to_string()),
    }
}

fn read(value: &Value) -> Option<Content> {
    Content::from_value(value).ok()
}

fn printed(text: &str) -> String {
    let mut out = String::new();
    escape::text(&mut out, text, None);
    out
}

fn set(out: &mut String, at: &str, blank: bool, tex: &str) {
    let blank = u8::from(blank);
    out.push_str(&format!("\\qm@set{{{at}}}{{{blank}}}{{{tex}}}\n"));
}

enum Leaf<'v> {
    Content(&'v Value, bool),
    Date(&'v str),
    /// An attachment's key.
    Image(&'v str),
    Scalar(&'v str),
    Count(usize),
    /// A matrix's member by its title, and whether the document ticks it.
    Member(&'v str, bool),
}

type Visit<'a> = dyn FnMut(&str, Leaf<'_>) + 'a;

fn walk(config: &QuillConfig, data: &Value, visit: &mut Visit<'_>) {
    let schema = build_transform_schema(config, SchemaCodec::Content);
    let schema = schema.as_json();
    let Some(data) = data.as_object() else { return };
    members("", data, schema.get("properties"), visit);
    let cards = data.get("$cards").and_then(Value::as_array);
    let cards = cards.map_or(&[][..], Vec::as_slice);
    let defs = schema.get("$defs").and_then(Value::as_object);
    for (def, node) in defs.into_iter().flatten() {
        let Some(kind) = def.strip_suffix("_card") else {
            continue;
        };
        let of_kind = cards
            .iter()
            .filter_map(Value::as_object)
            .filter(|c| c.get("$kind").and_then(Value::as_str) == Some(kind));
        let mut count = 0;
        for card in of_kind {
            let at = format!("$cards.{kind}.{count}");
            members(&at, card, node.get("properties"), visit);
            count += 1;
        }
        visit(&format!("$cards.{kind}"), Leaf::Count(count));
    }
}

/// The members of an object the schema declares. One it does not declare is
/// a writer's own, whose name may be anything, so no plate can read it.
fn members(at: &str, data: &Map<String, Value>, schema: Option<&Value>, visit: &mut Visit<'_>) {
    let Some(schema) = schema.and_then(Value::as_object) else {
        return;
    };
    for (key, node) in schema {
        let at = match at {
            "" => key.clone(),
            at => format!("{at}.{key}"),
        };
        value(&at, data.get(key).unwrap_or(&Value::Null), node, visit);
    }
}

fn value(at: &str, data: &Value, node: &Value, visit: &mut Visit<'_>) {
    let key = |k: &str| node.get(k).and_then(Value::as_str);
    if key("contentMediaType") == Some(CONTENT) {
        let inline = key(QUILLMARK_SHAPE_KEY) != Some("blocks");
        return visit(at, Leaf::Content(data, inline));
    }
    if matches!(key("format"), Some("date" | "date-time")) {
        return visit(at, Leaf::Date(data.as_str().unwrap_or("")));
    }
    if node.get(QUILLMARK_IMAGE_KEY) == Some(&Value::Bool(true)) {
        let part = |k: &str| data.get(k).and_then(Value::as_str).unwrap_or("");
        visit(at, Leaf::Image(part("src")));
        return visit(&format!("{at}.alt"), Leaf::Scalar(part("alt")));
    }
    if let Some(roster) = node.get(QUILLMARK_ROSTER_KEY).and_then(Value::as_array) {
        for member in roster {
            let (Some(id), Some(title)) = (
                member.get(0).and_then(Value::as_str),
                member.get(1).and_then(Value::as_str),
            ) else {
                continue;
            };
            visit(
                &format!("{at}.{id}"),
                Leaf::Member(title, data.get(id).is_some()),
            );
        }
    }
    if let Some(properties) = node.get("properties") {
        let empty = Map::new();
        return members(
            at,
            data.as_object().unwrap_or(&empty),
            Some(properties),
            visit,
        );
    }
    if let Some(items) = node.get("items") {
        let elements = data.as_array().map_or(&[][..], Vec::as_slice);
        visit(at, Leaf::Count(elements.len()));
        for (i, element) in elements.iter().enumerate() {
            value(&format!("{at}.{i}"), element, items, visit);
        }
        return;
    }
    match data {
        Value::String(s) => visit(at, Leaf::Scalar(s)),
        Value::Number(_) | Value::Bool(_) => visit(at, Leaf::Scalar(&data.to_string())),
        _ => visit(at, Leaf::Scalar("")),
    }
}
