//! The `image` field's value: `{src, alt}`, where `src` is an attachment key.

use crate::path::DocPath;

/// The key naming the attachment.
pub const IMAGE_SRC_KEY: &str = "src";
/// The picture's description.
pub const IMAGE_ALT_KEY: &str = "alt";

/// An image value read as the render reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    /// The attachment key.
    pub src: String,
    /// The description, `""` where the value holds none.
    pub alt: String,
}

/// What a stored image value reads as.
pub(crate) enum ImageRead {
    /// Unanswered: null or `""`.
    Blank,
    Answered(ImageRef),
    /// Nothing an image reads as: a value with no `src`, or one of another
    /// shape.
    Malformed,
}

/// The keys of an image object no image reads: input a later image type may
/// claim, kept and warned of, never read.
pub(crate) fn unclaimed_keys(value: &serde_json::Value) -> impl Iterator<Item = &str> {
    value
        .as_object()
        .into_iter()
        .flat_map(|obj| obj.keys())
        .map(String::as_str)
        .filter(|k| *k != IMAGE_SRC_KEY && *k != IMAGE_ALT_KEY)
}

pub(crate) fn read(value: &serde_json::Value) -> ImageRead {
    use serde_json::Value;
    match value {
        Value::Null => ImageRead::Blank,
        Value::String(s) if s.is_empty() => ImageRead::Blank,
        Value::String(s) => ImageRead::Answered(ImageRef {
            src: s.clone(),
            alt: String::new(),
        }),
        Value::Object(obj)
            if obj.contains_key(IMAGE_SRC_KEY) || obj.contains_key(IMAGE_ALT_KEY) =>
        {
            let src = obj.get(IMAGE_SRC_KEY).and_then(Value::as_str);
            let alt = match obj.get(IMAGE_ALT_KEY) {
                None | Some(Value::Null) => Some(""),
                Some(Value::String(alt)) => Some(alt.as_str()),
                Some(_) => None,
            };
            match (src, alt) {
                (Some(src), Some(alt)) if !src.is_empty() => ImageRead::Answered(ImageRef {
                    src: src.to_string(),
                    alt: alt.to_string(),
                }),
                _ => ImageRead::Malformed,
            }
        }
        _ => ImageRead::Malformed,
    }
}

/// The reference an answered image value holds, read leniently: `None` for a
/// blank or a value no image reads as.
pub fn image_ref(value: &serde_json::Value) -> Option<ImageRef> {
    match read(value) {
        ImageRead::Answered(r) => Some(r),
        ImageRead::Blank | ImageRead::Malformed => None,
    }
}

impl ImageRef {
    /// The one stored spelling: `alt` only where it holds text.
    pub fn to_value(&self) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert(IMAGE_SRC_KEY.to_string(), self.src.clone().into());
        if !self.alt.is_empty() {
            obj.insert(IMAGE_ALT_KEY.to_string(), self.alt.clone().into());
        }
        serde_json::Value::Object(obj)
    }
}

/// Each `(path, key)` an image reference at `path` in `value` names, where the
/// field `field` declares it.
pub(crate) fn each_field_image(
    field: &super::FieldSchema,
    value: &serde_json::Value,
    path: &DocPath,
    f: &mut dyn FnMut(&DocPath, &str),
) {
    match field.r#type {
        super::FieldType::Image => {
            if let Some(r) = image_ref(value) {
                f(path, &r.src);
            }
        }
        _ if field.r#type.is_leaf() => {}
        _ => field.each_child(value, path, &mut |child, v, at| {
            each_field_image(child, v, at, f)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{ImageRead, read};
    use serde_json::json;

    #[test]
    fn an_image_reads_from_a_blank_a_bare_string_or_an_object_with_src_and_nothing_else() {
        assert!(matches!(read(&json!(null)), ImageRead::Blank));
        assert!(matches!(read(&json!("")), ImageRead::Blank));
        assert!(matches!(read(&json!("a.png")), ImageRead::Answered(r) if r.src == "a.png"));
        assert!(
            matches!(read(&json!({ "src": "a.png", "alt": "A" })), ImageRead::Answered(r) if r.alt == "A")
        );
        for value in [
            json!({ "text": "a.png", "blocks": [{ "id": "b0", "kind": "para" }] }),
            json!({ "alt": "A" }),
            json!({ "src": 1 }),
            json!(["a.png"]),
            json!(1),
        ] {
            assert!(matches!(read(&value), ImageRead::Malformed), "{value}");
        }
    }
}
