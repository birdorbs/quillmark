//! The attributes a paper's constructs carry: a label and what it may be, a
//! figure's and a statement's records, and the keys a `ref` island names.

use crate::model::{ISLAND_SLOT, is_bidi_char, is_line_separator};
use serde_json::{Map, Value};

pub use crate::markdown::paper::has_prefix;

/// The longest label, in characters.
pub const MAX_LABEL_LEN: usize = 64;

/// The longest key a reference names, in characters.
pub const MAX_KEY_LEN: usize = 256;

/// The most columns a figure lays its content out in.
pub const MAX_FIGURE_COLUMNS: u64 = 12;

/// The prop a `ref` island holds its items under.
pub const REF_ITEMS: &str = "items";

/// The prop an image holds its width under, a percentage of the space it
/// sits in.
pub const IMAGE_WIDTH: &str = "width";

/// Whether `s` is a label: ASCII letters and digits, with a single `:`, `-`,
/// `_` or `.` between them. Every label is a [key](is_ref_key).
pub fn is_label(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_LABEL_LEN && label_len(s.chars()) == s.len()
}

/// The characters of the label `chars` opens with, 0 where it opens with none.
pub(crate) fn label_len(chars: impl Iterator<Item = char>) -> usize {
    let mut len = 0;
    for (at, c) in chars.enumerate() {
        if c.is_ascii_alphanumeric() {
            len = at + 1;
        } else if !is_label_char(c) || len < at || at == 0 {
            break;
        }
    }
    len
}

pub(crate) fn is_label_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.')
}

/// Whether `s` names a kind of figure or statement: a lowercase letter, then
/// lowercase letters, digits, `_` and `-`. Names opening `qm-` or
/// `quillmark-` are the engine's own.
pub fn is_kind_name(s: &str) -> bool {
    s.len() <= MAX_LABEL_LEN
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && !s.starts_with("qm-")
        && !s.starts_with("quillmark-")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}

/// Whether `s` is a key a reference names: a citation key as Pandoc reads
/// one, letters, digits and `_`, with single punctuation characters inside.
pub fn is_ref_key(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= MAX_KEY_LEN && ref_key_len(s) == s.len()
}

/// The bytes of the longest key `s` opens with, 0 where it opens with none.
pub(crate) fn ref_key_len(s: &str) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut end = 0;
    let mut punct = false;
    for (at, c) in s.char_indices() {
        if word(c) {
            end = at + c.len_utf8();
            punct = false;
        } else if at == 0 || punct || !":.#$%&-+?<>~/".contains(c) {
            break;
        } else {
            punct = true;
        }
    }
    end
}

/// Where a figure sits on its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Top,
    Bottom,
    Auto,
}

impl Placement {
    pub fn as_str(self) -> &'static str {
        match self {
            Placement::Top => "top",
            Placement::Bottom => "bottom",
            Placement::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "top" => Some(Placement::Top),
            "bottom" => Some(Placement::Bottom),
            "auto" => Some(Placement::Auto),
            _ => None,
        }
    }
}

/// A figure: a captioned object the page may float. One with a caption or a
/// label is numbered, and one with neither groups what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FigureAttrs {
    /// Absent, the content decides.
    pub kind: Option<String>,
    pub label: Option<String>,
    pub placement: Option<Placement>,
    /// Whether it spans the page's columns.
    pub span_page: bool,
    /// The grid its direct content is laid out in, 2 columns or more.
    pub columns: Option<u64>,
}

/// A titled block that stays in the flow, as a theorem is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatementAttrs {
    pub kind: String,
    pub label: Option<String>,
    pub unnumbered: bool,
}

/// Whether `n` is a count of columns a figure may hold.
pub fn is_figure_columns(n: u64) -> bool {
    (2..=MAX_FIGURE_COLUMNS).contains(&n)
}

/// Whether `n` is a width an image may hold.
pub fn is_image_width(n: u64) -> bool {
    (1..=100).contains(&n)
}

pub(crate) type AttrError = &'static str;

pub(crate) const FIGURE_KEYS: &[&str] = &["kind", "label", "placement", "span", "columns"];
pub(crate) const STATEMENT_KEYS: &[&str] = &["kind", "label", "numbered"];

pub(crate) fn label_from(attrs: &Map<String, Value>) -> Result<Option<String>, AttrError> {
    match attrs.get("label") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if is_label(s) => Ok(Some(s.clone())),
        Some(_) => Err("a `label` is not a label"),
    }
}

/// Whether `numbered` is `false`.
pub(crate) fn unnumbered_from(attrs: &Map<String, Value>) -> Result<bool, AttrError> {
    match attrs.get("numbered") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(!b),
        Some(_) => Err("a `numbered` is not a boolean"),
    }
}

pub(crate) fn put_label(out: &mut Map<String, Value>, label: &Option<String>, unnumbered: bool) {
    if let Some(label) = label {
        out.insert("label".into(), label.as_str().into());
    }
    if unnumbered {
        out.insert("numbered".into(), false.into());
    }
}

impl FigureAttrs {
    pub(crate) fn from_map(attrs: &Map<String, Value>) -> Result<Self, AttrError> {
        Ok(FigureAttrs {
            kind: match attrs.get("kind") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) if is_kind_name(s) => Some(s.clone()),
                Some(_) => return Err("a figure's `kind` is not a kind name"),
            },
            label: label_from(attrs)?,
            placement: match attrs.get("placement") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_str()
                        .and_then(Placement::parse)
                        .ok_or("a figure's `placement` is not `top`, `bottom` or `auto`")?,
                ),
            },
            span_page: match attrs.get("span") {
                None | Some(Value::Null) => false,
                Some(v) if v.as_str() == Some("page") => true,
                Some(_) => return Err("a figure's `span` is not `page`"),
            },
            columns: match attrs.get("columns") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_u64()
                        .filter(|&n| is_figure_columns(n))
                        .ok_or("a figure's `columns` is not 2 to 12")?,
                ),
            },
        })
    }

    pub(crate) fn to_map(&self) -> Map<String, Value> {
        let mut out = Map::new();
        if let Some(kind) = &self.kind {
            out.insert("kind".into(), kind.as_str().into());
        }
        put_label(&mut out, &self.label, false);
        if let Some(p) = self.placement {
            out.insert("placement".into(), p.as_str().into());
        }
        if self.span_page {
            out.insert("span".into(), "page".into());
        }
        if let Some(n) = self.columns {
            out.insert("columns".into(), n.into());
        }
        out
    }

    /// Drops each value outside its set; whether any was.
    pub(crate) fn settle(&mut self) -> bool {
        let was = self.clone();
        self.kind = self.kind.take().filter(|k| is_kind_name(k));
        self.label = self.label.take().filter(|l| is_label(l));
        self.columns = self.columns.filter(|&n| is_figure_columns(n));
        *self != was
    }
}

impl StatementAttrs {
    pub(crate) fn from_map(attrs: &Map<String, Value>) -> Result<Self, AttrError> {
        Ok(StatementAttrs {
            kind: attrs
                .get("kind")
                .and_then(Value::as_str)
                .filter(|k| is_kind_name(k))
                .ok_or("a statement's `kind` is not a kind name")?
                .to_string(),
            label: label_from(attrs)?,
            unnumbered: unnumbered_from(attrs)?,
        })
    }

    pub(crate) fn to_map(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("kind".into(), self.kind.as_str().into());
        put_label(&mut out, &self.label, self.unnumbered);
        out
    }

    pub(crate) fn settle(&mut self) -> bool {
        let was = self.clone();
        if !is_kind_name(&self.kind) {
            self.kind = "statement".into();
        }
        self.label = self.label.take().filter(|l| is_label(l));
        *self != was
    }
}

/// How a reference prints what it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefForm {
    /// In the sentence: "Smith (2020)".
    Prose,
    /// The year or the number alone.
    Bare,
}

/// One key a `ref` island names, with the plain text around it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RefItem {
    pub key: String,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
}

/// A `ref` island's props: one item or more, and the form they share.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reference {
    pub items: Vec<RefItem>,
    pub form: Option<RefForm>,
}

/// `s` as an affix holds it: one line, no space at either edge, `None` where
/// nothing is left.
pub(crate) fn settle_affix(s: &str) -> Option<String> {
    let kept: String = s
        .chars()
        .map(|c| {
            if c.is_control() || is_line_separator(c) {
                ' '
            } else {
                c
            }
        })
        .filter(|&c| c != ISLAND_SLOT && !is_bidi_char(c))
        .collect();
    let kept = kept.trim();
    (!kept.is_empty()).then(|| kept.to_string())
}

impl Reference {
    /// One plain reference to `key`.
    pub fn to_key(key: impl Into<String>) -> Self {
        Reference {
            items: vec![RefItem {
                key: key.into(),
                ..RefItem::default()
            }],
            form: None,
        }
    }

    /// The reference `props` holds, each item whose key is no key left out and
    /// each affix settled; `None` where no item is left. A `prose` reference
    /// names one key with nothing before it, so any other reads in the plain
    /// form.
    pub fn read(props: &Value) -> Option<Self> {
        let affix =
            |item: &Value, key: &str| item.get(key).and_then(Value::as_str).and_then(settle_affix);
        let items: Vec<RefItem> = props
            .get(REF_ITEMS)?
            .as_array()?
            .iter()
            .filter_map(|item| {
                Some(RefItem {
                    key: item
                        .get("key")?
                        .as_str()
                        .filter(|k| is_ref_key(k))?
                        .to_string(),
                    prefix: affix(item, "prefix"),
                    suffix: affix(item, "suffix"),
                })
            })
            .collect();
        let form = match props.get("form").and_then(Value::as_str) {
            Some("prose") if items.len() == 1 && items[0].prefix.is_none() => Some(RefForm::Prose),
            Some("bare") => Some(RefForm::Bare),
            _ => None,
        };
        (!items.is_empty()).then_some(Reference { items, form })
    }

    pub fn props(&self) -> Value {
        let items = self
            .items
            .iter()
            .map(|item| {
                let mut out = Map::new();
                out.insert("key".into(), item.key.as_str().into());
                for (name, held) in [("prefix", &item.prefix), ("suffix", &item.suffix)] {
                    if let Some(s) = held {
                        out.insert(name.into(), s.as_str().into());
                    }
                }
                Value::Object(out)
            })
            .collect();
        let mut out = Map::new();
        if let Some(form) = self.form {
            let name = match form {
                RefForm::Prose => "prose",
                RefForm::Bare => "bare",
            };
            out.insert("form".into(), name.into());
        }
        out.insert(REF_ITEMS.into(), Value::Array(items));
        Value::Object(out)
    }

    /// Whether one key stands here alone, and is one a `@` reads bare before.
    pub fn stands_bare(&self) -> bool {
        matches!(
            (self.form, self.items.as_slice()),
            (None, [RefItem { key, prefix: None, suffix: None }])
                if crate::markdown::paper::has_prefix(key) && is_label(key)
        )
    }

    /// The reference as its author types it, `key` applied to each key and
    /// `affix` to each prefix and suffix.
    pub fn spelled(&self, key: impl Fn(&str) -> String, affix: impl Fn(&str) -> String) -> String {
        if self.form == Some(RefForm::Prose) {
            let item = &self.items[0];
            return match &item.suffix {
                Some(s) => format!("@{{{}, {}}}", key(&item.key), affix(s)),
                None => format!("@{{{}}}", key(&item.key)),
            };
        }
        let bare = if self.form == Some(RefForm::Bare) {
            "-"
        } else {
            ""
        };
        let items: Vec<String> = self
            .items
            .iter()
            .map(|item| {
                let mut out = String::new();
                if let Some(p) = &item.prefix {
                    out.push_str(&affix(p));
                    out.push(' ');
                }
                out.push_str(bare);
                out.push('@');
                out.push_str(&key(&item.key));
                if let Some(s) = &item.suffix {
                    out.push_str(", ");
                    out.push_str(&affix(s));
                }
                out
            })
            .collect();
        format!("[{}]", items.join("; "))
    }
}

/// An image's width from its props, a whole percentage from 1 to 100.
pub fn image_width(props: &Value) -> Option<u64> {
    props
        .get(IMAGE_WIDTH)?
        .as_u64()
        .filter(|&n| is_image_width(n))
}

/// A display equation's label from its props.
pub fn math_label(props: &Value) -> Option<&str> {
    props
        .get("label")?
        .as_str()
        .filter(|l| is_label(l) && props.get("display") == Some(&Value::Bool(true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_and_a_key_hold_punctuation_inside_alone() {
        for (s, label, key) in [
            ("fig:sun", true, true),
            ("a", true, true),
            ("a.b-c_d", true, true),
            ("a--b", false, false),
            ("a.-b", false, false),
            ("a-", false, false),
            ("fig:", false, false),
            (":a", false, false),
            ("_a", false, true),
            ("smith+lee/2020", false, true),
            ("müller2020", false, true),
            ("a b", false, false),
            ("", false, false),
        ] {
            assert_eq!(is_label(s), label, "{s:?} as a label");
            assert_eq!(is_ref_key(s), key, "{s:?} as a key");
        }
        assert!(!is_label(&"a".repeat(65)));
    }

    #[test]
    fn a_reference_reads_what_it_writes_and_settles_the_rest() {
        let read = |v: Value| Reference::read(&v);
        let settled = serde_json::json!({
            "form": "bare",
            "items": [{ "key": "a", "prefix": "see", "suffix": "p. 7" }, { "key": "b" }],
        });
        let r = read(settled.clone()).unwrap();
        assert_eq!(r.props(), settled);
        assert_eq!(
            r.spelled(str::to_string, str::to_string),
            "[see -@a, p. 7; -@b]"
        );
        assert_eq!(
            read(serde_json::json!({ "items": [{ "key": "a b" }] })),
            None
        );
        assert_eq!(read(serde_json::json!({ "items": [] })), None);
        let two = serde_json::json!({ "form": "prose", "items": [{ "key": "a" }, { "key": "b" }] });
        assert_eq!(read(two).unwrap().form, None);
    }
}
