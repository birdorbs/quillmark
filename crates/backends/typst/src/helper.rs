//! Generates the virtual `@local/quillmark-helper` package that provides
//! document data to Typst plates.
//!
//! `lib.typ` is regenerated per render as pure source text: no runtime data
//! processing. Why each type lowers to its native value and why ink is keyed
//! by schema address instead of carried on the value: `prose/INVARIANTS.md`
//! § "The Typst backend".
//!
//! Output is **canonical**: dict keys emit in sorted order at every level (via
//! [`sorted`]), so equal data produces byte-equal source regardless of the
//! caller's field order. `$cards` array order is semantic and preserved. A
//! matrix keeps its roster's order, a property of the schema, so byte-equality
//! holds there too.

use std::ops::Range;

use crate::SchemaMeta;
use crate::emit::{
    Emission, EmitError, SegmentMap, emit_content, emit_content_inline, escape_string,
};
use crate::families::Families;
use crate::index::DocIndex;
use quillmark_core::Content;
use quillmark_core::attachment::Resolution;
use quillmark_core::path::DocPath;
use quillmark_core::plate::{PlateCard, PlateData, PlateField, PlateValue};
use quillmark_core::quill::{
    CalendarDate, FieldSchema, FieldType, ImageRef, PLATE_PATH_KEY as PATH_KEY, Shape,
};

pub const HELPER_VERSION: &str = "0.2.0";
pub const HELPER_NAMESPACE: &str = "local";
pub const HELPER_NAME: &str = "quillmark-helper";

const LIB_TYP_TEMPLATE: &str = include_str!("lib.typ.template");

/// The Word export's hint vocabulary, which the helper re-exports as
/// `qm.hints` and a quill's own package may vendor unchanged.
pub const HINTS_TYP: &str = quillmark_docx::from_typst::HINTS_TYP;

/// One generated content block's source map in the produced `lib.typ`: the
/// bracketed `block` range (brackets included) plus the emitter's
/// [`SegmentMap`]s, rebased so every `generated` range indexes `lib.typ`
/// directly. Every glyph the block places carries a span resolving into `block`.
#[derive(Debug)]
pub struct ContentMap {
    pub path: String,
    pub block: Range<usize>,
    pub segments: Vec<SegmentMap>,
}

/// The source plus each ink window's [`ContentMap`]: every content block, then
/// every entry of the `_qm-ink` table. `Err` only on a content past the nesting
/// bound, which the seam already refuses ([`EmitError`]).
pub fn generate_lib_typ(
    data: &PlateData<'_>,
    meta: &SchemaMeta,
    families: &Families,
    images: &Resolution,
    index: &DocIndex,
) -> Result<(String, Vec<ContentMap>), EmitError> {
    let mut cg = Codegen::new(images, index);
    let data_literal = cg.emit_data(data);
    // The recursive walk returns infallibly and records its failure here.
    if let Some(e) = cg.emit_error.take() {
        return Err(e);
    }
    let ink_literal = ink_literal(cg.ink);
    let bibliographies = wrap_array(
        index
            .bibliographies()
            .iter()
            .map(|(_, source)| format!("bytes(\"{}\")", escape_string(source)))
            .collect(),
    );
    let offered_literal = wrap_dict(
        families
            .offered
            .iter()
            .map(|(family, alias)| {
                format!(
                    "\"{}\": \"{}\"",
                    escape_string(family),
                    escape_string(alias)
                )
            })
            .collect(),
    );

    // Placeholders are located in the *raw template* (trusted static text), never
    // in already-substituted output, so document data spelling a placeholder
    // cannot hijack a splice point.
    let mut out = String::with_capacity(
        LIB_TYP_TEMPLATE.len()
            + cg.blocks.len()
            + data_literal.len()
            + ink_literal.src.len()
            + offered_literal.len()
            + bibliographies.len(),
    );
    let mut cursor = 0usize;
    let mut blocks_at = 0usize;
    let mut ink_at = 0usize;
    for (slot, value) in [
        ("{version}", HELPER_VERSION),
        ("{version}", HELPER_VERSION),
        ("{meta_literal}", meta.meta_literal()),
        ("{offered_literal}", offered_literal.as_str()),
        ("{bibliographies}", bibliographies.as_str()),
        ("{content_blocks}", cg.blocks.as_str()),
        ("{data_literal}", data_literal.as_str()),
        ("{ink_literal}", ink_literal.src.as_str()),
    ] {
        let rel = LIB_TYP_TEMPLATE[cursor..]
            .find(slot)
            .unwrap_or_else(|| panic!("lib.typ.template carries the {slot} slot in order"));
        let at = cursor + rel;
        out.push_str(&LIB_TYP_TEMPLATE[cursor..at]);
        match slot {
            "{content_blocks}" => blocks_at = out.len(),
            "{ink_literal}" => ink_at = out.len(),
            _ => {}
        }
        out.push_str(value);
        cursor = at + slot.len();
    }
    out.push_str(&LIB_TYP_TEMPLATE[cursor..]);

    // Rebase every recorded window from section-relative to `lib.typ`-relative.
    let mut windows: Vec<ContentMap> = cg
        .windows
        .into_iter()
        .map(|(path, block, segments)| ContentMap {
            path,
            block: (block.start + blocks_at)..(block.end + blocks_at),
            segments: segments
                .into_iter()
                .map(|s| rebase_segment(s, blocks_at))
                .collect(),
        })
        .collect();
    windows.extend(
        ink_literal
            .windows
            .into_iter()
            .map(|(path, block)| ContentMap {
                path,
                block: (block.start + ink_at)..(block.end + ink_at),
                segments: Vec::new(),
            }),
    );
    Ok((out, windows))
}

/// Shifts generated byte offsets only; content (scalar) offsets are unaffected.
fn rebase_segment(mut s: SegmentMap, shift: usize) -> SegmentMap {
    s.generated = (s.generated.start + shift)..(s.generated.end + shift);
    for run in &mut s.runs {
        run.1 = (run.1.start + shift)..(run.1.end + shift);
    }
    s
}

/// Accumulates the generated helper across one render.
struct Codegen<'m> {
    /// Which attachment keys this compile may draw: a call to Typst's `image`
    /// on a file that is not there is fatal, so codegen emits one only for a
    /// key that passed the header check and the pixel budget.
    images: &'m Resolution,
    index: &'m DocIndex,
    blocks: String,
    windows: Vec<(String, Range<usize>, Vec<SegmentMap>)>,
    counter: usize,
    emit_error: Option<EmitError>,
    /// `(schema address, entry)` per address with ink. Backs `_qm-ink`.
    ink: Vec<(String, Frag)>,
}

impl<'m> Codegen<'m> {
    fn new(images: &'m Resolution, index: &'m DocIndex) -> Self {
        Self {
            images,
            index,
            blocks: String::new(),
            windows: Vec::new(),
            counter: 0,
            emit_error: None,
            ink: Vec::new(),
        }
    }

    /// Binds `ec` as a `#let _qm_cN = [\n{markup}\n]` block. The `\n` wrap opens
    /// the block at a line boundary so line-anchored markup parses. An inline
    /// emission escapes its anchors and binds as `[{markup}]`, since a wrapping
    /// `\n` prints as a space at the value's edge. Windows are
    /// recorded in `self.blocks` coordinates; `generate_lib_typ` shifts them
    /// once more by the block section's start.
    fn content_block(&mut self, path: &str, ec: Emission, inline: bool) -> String {
        let id = format!("_qm_c{}", self.counter);
        self.counter += 1;
        self.blocks.push_str("#let ");
        self.blocks.push_str(&id);
        self.blocks.push_str(" = ");
        let start = self.blocks.len();
        let wrap = if inline { "" } else { "\n" };
        self.blocks.push('[');
        self.blocks.push_str(wrap);
        // The emitter's `generated` offsets are relative to the markup body.
        let markup_at = self.blocks.len();
        self.blocks.push_str(&ec.markup);
        self.blocks.push_str(wrap);
        self.blocks.push(']');
        let end = self.blocks.len();
        self.blocks.push('\n');
        let segments = ec
            .segments
            .into_iter()
            .map(|s| rebase_segment(s, markup_at))
            .collect();
        self.windows.push((path.to_string(), start..end, segments));
        id
    }

    /// The data cell and, for a non-blank content, the block binding it
    /// references. A blank content lowers to `""`, not a block.
    fn content_field(
        &mut self,
        path: &str,
        at: &DocPath,
        content: &Content,
        inline: bool,
    ) -> (String, Option<String>) {
        if content.is_blank() {
            return ("\"\"".to_string(), None);
        }
        let emit = if inline {
            emit_content_inline
        } else {
            emit_content
        };
        let scope = format!("_qm_c{}", self.counter);
        let draw = crate::emit::Draw {
            images: self.images,
            field: path,
            index: self.index,
            at: Some(at),
            labels: &Default::default(),
        };
        match emit(content, &scope, Some(draw)) {
            Ok(ec) => {
                let id = self.content_block(path, ec, inline && content.is_inline());
                self.ink.push((path.to_string(), Frag::from(id.clone())));
                (id.clone(), Some(id))
            }
            Err(e) => {
                self.emit_error.get_or_insert(e);
                ("\"\"".to_string(), None)
            }
        }
    }

    fn emit_data(&mut self, data: &PlateData<'_>) -> String {
        let mut dict = Container::default();
        self.push_body(&mut dict, &data.main);
        let cards = data
            .cards
            .iter()
            .enumerate()
            .map(|(i, card)| self.emit_card(card, &format!("data.at(\"$cards\").at({i})")))
            .collect();
        dict.push("$cards", wrap_array(cards));
        if !data.quill.is_empty() {
            dict.push("$quill", format!("\"{}\"", escape_string(&data.quill)));
        }
        self.push_fields(&mut dict, &data.main.fields, "data");
        dict.finish(Some(""))
    }

    fn emit_card(&mut self, card: &PlateCard<'_>, access: &str) -> String {
        let mut dict = Container::default();
        self.push_body(&mut dict, card);
        dict.push("$kind", format!("\"{}\"", escape_string(&card.schema.name)));
        self.push_fields(&mut dict, &card.fields, access);
        dict.finish(Some(&format!("{}.", card.address)))
    }

    fn push_body(&mut self, dict: &mut Container, card: &PlateCard<'_>) {
        if let Some(body) = &card.body {
            let (expr, _) = self.content_field(&body.address, &body.path, &body.content, false);
            dict.push("$body", expr);
        }
    }

    /// `fields` as the entries of the dictionary `access` reads, in sorted
    /// order.
    fn push_fields(&mut self, dict: &mut Container, fields: &[PlateField<'_>], access: &str) {
        let mut fields: Vec<(&str, &PlateField<'_>)> =
            fields.iter().map(|f| (last_step(&f.address), f)).collect();
        fields.sort_by_key(|(name, _)| *name);
        for (name, field) in fields {
            let access = format!("{access}.at(\"{}\")", escape_string(name));
            let (expr, _) = self.emit_value(field, &access);
            dict.push(name, expr);
        }
    }

    /// Lower one value, recursing on its type, into its data expression and,
    /// where [`inks`] holds for its schema, the ink an array of it holds in its
    /// place. `access` is the expression reading it off `data`, so every
    /// `_qm-ink` entry keys on the value's own address and reads the value the
    /// data literal holds. Why only content lowers to content and a date does
    /// not: `prose/INVARIANTS.md` § "The Typst backend".
    fn emit_value(&mut self, field: &PlateField<'_>, access: &str) -> (String, Option<Frag>) {
        let path = field.address.as_str();
        let none = || "none".to_string();
        let (expr, ink) = match &field.value {
            PlateValue::Unanswered => {
                match field.schema.r#type {
                    FieldType::Date | FieldType::DateTime => self.no_date(path),
                    FieldType::Image => self.no_image(path),
                    _ => {}
                }
                (none(), None)
            }
            PlateValue::Content(content) => {
                let inline = matches!(
                    field.schema.r#type,
                    FieldType::Text { shape: Shape::Line }
                        | FieldType::RichText { shape: Shape::Line }
                );
                let (expr, block) = self.content_field(path, &field.path, content, inline);
                (expr, block.map(Frag::from))
            }
            PlateValue::Date(None) | PlateValue::DateTime(None) => {
                self.no_date(path);
                (none(), None)
            }
            PlateValue::Date(Some(date)) => {
                self.date_field(path, access, format!("datetime({})", date_args(*date)))
            }
            PlateValue::DateTime(Some(at)) => self.date_field(
                path,
                access,
                format!(
                    "datetime({}, hour: {}, minute: {}, second: {})",
                    date_args(at.date),
                    at.hour,
                    at.minute,
                    at.second
                ),
            ),
            PlateValue::Image(None) => {
                self.no_image(path);
                (none(), None)
            }
            PlateValue::Image(Some(image)) => self.image_field(path, image),
            PlateValue::Bibliography(_) => {
                let mut held = self.index.bibliographies().iter();
                let expr = match held.position(|(at, _)| *at == field.path) {
                    Some(n) => format!("_qm-bibliographies.at({n})"),
                    None => none(),
                };
                (expr, None)
            }
            PlateValue::Number(n) => self.native(path, access, number(n)),
            PlateValue::Boolean(b) => self.native(path, access, b.to_string()),
            PlateValue::Enum(member) => {
                self.native(path, access, format!("\"{}\"", escape_string(member)))
            }
            PlateValue::Array(elements) => {
                let (exprs, elem_inks): (Vec<String>, Vec<Option<Frag>>) = elements
                    .iter()
                    .enumerate()
                    .map(|(i, element)| self.emit_value(element, &format!("{access}.at({i})")))
                    .unzip();
                let ink = inks(field.schema).then(|| {
                    Frag::wrap(
                        elem_inks
                            .into_iter()
                            .map(|i| i.unwrap_or_else(|| Frag::from("none")))
                            .collect(),
                        "()",
                    )
                });
                if let Some(ink) = &ink {
                    self.ink.push((path.to_string(), ink.clone()));
                }
                (wrap_array(exprs), ink)
            }
            PlateValue::Object(fields) => (self.dictionary(path, fields, access), None),
            PlateValue::Variant { member, fields } => {
                let mut dict = Container::default();
                let cells: Vec<PlateField<'_>> = std::iter::once(member.as_ref())
                    .chain(fields)
                    .cloned()
                    .collect();
                self.push_fields(&mut dict, &cells, access);
                (dict.finish(Some(&format!("{path}."))), None)
            }
            // A matrix's own dictionary keeps exactly its held members as keys,
            // in the roster's order: `roster` reads it through the dictionary
            // declaring it.
            PlateValue::Matrix(members) => {
                let mut dict = Container::default();
                for member in members.iter().filter(|m| m.held) {
                    let access = format!("{access}.at(\"{}\")", escape_string(&member.id));
                    let expr = self.dictionary(&member.address, &member.fields, &access);
                    dict.push(&member.id, expr);
                }
                (dict.finish(None), None)
            }
        };
        let ink = ink.or_else(|| inks(field.schema).then(|| Frag::from("none")));
        (expr, ink)
    }

    fn dictionary(&mut self, path: &str, fields: &[PlateField<'_>], access: &str) -> String {
        let mut dict = Container::default();
        self.push_fields(&mut dict, fields, access);
        dict.finish(Some(&format!("{path}.")))
    }

    /// A value Typst holds natively, whose ink prints the data cell.
    fn native(&mut self, path: &str, access: &str, literal: String) -> (String, Option<Frag>) {
        let ink = Frag::window(path, format!("[#({access})]"));
        self.ink.push((path.to_string(), ink.clone()));
        (literal, Some(ink))
    }

    fn date_field(
        &mut self,
        path: &str,
        access: &str,
        constructor: String,
    ) -> (String, Option<Frag>) {
        // The window covers exactly the `text(..)` call: the node whose span the
        // produced glyphs carry.
        let text = |args: &str| Frag::window(path, format!("text({access}.display({args}))"));
        let mut entry = Frag::from("(..args) => ");
        entry.append(text("..args"));
        self.ink.push((path.to_string(), entry));
        (constructor, Some(text("")))
    }

    /// A blank date still answers a pattern, with `none`.
    fn no_date(&mut self, path: &str) {
        self.ink
            .push((path.to_string(), Frag::from("(..args) => none")));
    }

    fn no_image(&mut self, path: &str) {
        self.ink.push((
            path.to_string(),
            Frag::from("(decorative: false, ..args) => none"),
        ));
    }
}

impl Codegen<'_> {
    /// An image's data cell, its alt text and nothing a plate could hand to
    /// Typst's own `image`, and the ink an array of images holds in its place.
    /// The `_qm-ink` entry takes `decorative` and `image`'s own arguments, and
    /// draws only a key this compile may draw; any other answers `none`.
    fn image_field(&mut self, path: &str, image: &ImageRef) -> (String, Option<Frag>) {
        let data = format!("(alt: \"{}\")", escape_string(&image.alt));
        let Some((slot, format)) = self.images.drawable(&image.src) else {
            self.no_image(path);
            return (data, None);
        };
        let file = attachment_file(slot);
        let alt = match image.alt.as_str() {
            "" => "none".to_string(),
            alt => format!("\"{}\"", escape_string(alt)),
        };
        let mark = |decorative: &str, alt_arg: &str, args: &str| {
            let mut out = Frag::from(format!(
                "_qm-image-mark({decorative}, \"{}\", {alt}, ",
                escape_string(path)
            ));
            out.append(Frag::window(
                path,
                format!(
                    "std.image(\"{file}\", format: \"{}\", alt: {alt_arg}{args})",
                    format.as_str()
                ),
            ));
            out.push_str(")");
            out
        };
        let mut entry = Frag::from("(decorative: false, ..args) => ");
        entry.append(mark(
            "decorative",
            &format!("if decorative {{ none }} else {{ {alt} }}"),
            ", ..args",
        ));
        self.ink.push((path.to_string(), entry));
        (data, Some(mark("false", &alt, "")))
    }
}

/// The helper-package path the image at `slot` of its [`Resolution`] is served
/// at, which no plate can reach, since a plate reads no package file by path.
/// Typst keeps every path it is asked for until the process ends and panics
/// past 65,535 of them, so a path names a slot and never a writer's key.
pub(crate) fn attachment_file(slot: usize) -> String {
    format!("attachments/{slot}")
}

/// Whether a field `schema` declares has ink: every declared type a plate
/// prints, and an array of them. A container does not; it carries `$path` for
/// its own cells' ink to address by.
fn inks(schema: &FieldSchema) -> bool {
    match &schema.r#type {
        FieldType::Text { .. }
        | FieldType::RichText { .. }
        | FieldType::Number
        | FieldType::Integer
        | FieldType::Boolean
        | FieldType::Date
        | FieldType::DateTime
        | FieldType::Image => true,
        FieldType::Enum { .. } => !schema.is_variant_bearing(),
        FieldType::Array => schema.items.as_deref().is_some_and(inks),
        FieldType::Object | FieldType::Matrix { .. } | FieldType::Bibliography => false,
    }
}

/// The last step of a plate address: the key a field stands under.
fn last_step(address: &str) -> &str {
    address.rsplit_once('.').map_or(address, |(_, name)| name)
}

fn date_args(date: CalendarDate) -> String {
    format!(
        "year: {}, month: {}, day: {}",
        date.year(),
        date.month(),
        date.day()
    )
}

/// A span of generated source and the ink windows inside it, as
/// `(schema address, byte range)` relative to the fragment's start. Composing
/// fragments shifts their windows, so the ink table knows where each of its
/// entries' glyphs are born without a second pass over the text.
#[derive(Default, Clone)]
struct Frag {
    src: String,
    windows: Vec<(String, Range<usize>)>,
}

impl From<String> for Frag {
    fn from(src: String) -> Self {
        Self {
            src,
            windows: Vec::new(),
        }
    }
}

impl From<&str> for Frag {
    fn from(src: &str) -> Self {
        Self::from(src.to_string())
    }
}

impl Frag {
    /// One ink expression whose glyphs are born inside `src`, windowed whole.
    fn window(path: &str, src: String) -> Self {
        Self {
            windows: vec![(path.to_string(), 0..src.len())],
            src,
        }
    }

    fn push_str(&mut self, s: &str) {
        self.src.push_str(s);
    }

    fn append(&mut self, other: Frag) {
        let shift = self.src.len();
        self.src.push_str(&other.src);
        self.windows.extend(
            other
                .windows
                .into_iter()
                .map(|(path, r)| (path, (r.start + shift)..(r.end + shift))),
        );
    }

    /// [`wrap_array`] / [`wrap_dict`] over fragments; `empty` is the literal for
    /// no items.
    fn wrap(items: Vec<Frag>, empty: &str) -> Frag {
        if items.is_empty() {
            return Frag::from(empty);
        }
        let mut out = Frag::from("(");
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.append(item);
        }
        out.push_str(",)");
        out
    }
}

/// The `_qm-ink` table: each entry keyed by its address, in sorted order so a
/// reorder-only `update` produces byte-identical source. An array's entry and
/// its elements' each window the elements' glyphs, side by side rather than
/// nested.
fn ink_literal(mut entries: Vec<(String, Frag)>) -> Frag {
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Frag::wrap(
        entries
            .into_iter()
            .map(|(path, entry)| {
                let mut out = Frag::from(format!("\"{}\": ", escape_string(&path)));
                out.append(entry);
                out
            })
            .collect(),
        "(:)",
    )
}

/// A dictionary under construction. A data key spelling `$path` is dropped, so
/// the generated one is the only one.
#[derive(Default)]
struct Container {
    items: Vec<String>,
}

impl Container {
    fn push(&mut self, key: &str, expr: String) {
        if key == PATH_KEY {
            return;
        }
        self.items
            .push(format!("\"{}\": {expr}", escape_string(key)));
    }

    /// `path` leads as `$path`, for `ink(dict, key)` and `roster(dict, key)` to
    /// address by. The `{..}` code block is a unit Typst's incremental reparser
    /// swaps alone, so a value edit inside a card or a row reparses that block,
    /// not the whole literal.
    fn finish(mut self, path: Option<&str>) -> String {
        if let Some(path) = path {
            self.items
                .insert(0, format!("\"{PATH_KEY}\": \"{}\"", escape_string(path)));
        }
        format!("{{{}}}", wrap_dict(self.items))
    }
}

/// A node's declared type: its `type` string, or the non-`null` member of an
/// optional cell's `[<type>, "null"]` union.
pub(crate) fn node_type(node: &serde_json::Value) -> Option<&str> {
    match node.get("type")? {
        serde_json::Value::String(ty) => Some(ty),
        serde_json::Value::Array(union) => union
            .iter()
            .filter_map(|v| v.as_str())
            .find(|ty| *ty != "null"),
        _ => None,
    }
}

/// Serialize a JSON value as a Typst literal expression, mirroring the value
/// model `json()` produces: `null` ⇒ `none`; integral `i64` numbers ⇒ int
/// literals; all other numbers ⇒ `float("..")` (Typst float *literals* take no
/// exponent syntax, but the `float(str)` constructor parses every finite
/// `f64`, and `json()` rejects non-finite numbers); strings via
/// [`escape_string`]; arrays and objects via [`wrap_array`] / [`wrap_dict`].
pub(crate) fn lit(v: &serde_json::Value) -> String {
    use serde_json::Value::*;
    match v {
        Null => "none".to_string(),
        Bool(b) => b.to_string(),
        Number(n) => number(n),
        String(s) => format!("\"{}\"", escape_string(s)),
        Array(a) => wrap_array(a.iter().map(lit).collect()),
        Object(o) => wrap_dict(
            sorted(o)
                .into_iter()
                .map(|(k, v)| format!("\"{}\": {}", escape_string(k), lit(v)))
                .collect(),
        ),
    }
}

fn number(n: &serde_json::Number) -> String {
    match n.as_i64() {
        // Typst lexes a negative literal as unary `-` over an unsigned magnitude,
        // and `i64::MIN`'s magnitude overflows i64, so it would not round-trip as
        // a literal.
        Some(i64::MIN) => "(-9223372036854775807 - 1)".to_string(),
        Some(i) => i.to_string(),
        None => {
            let f = n.as_f64().expect("json numbers are finite");
            format!("float(\"{f}\")")
        }
    }
}

/// The workspace builds `serde_json` with `preserve_order`, so a map's own
/// iteration order is the caller's. Sorting makes the generated source a pure
/// function of the data's *values*, so a reorder-only `update` produces
/// byte-identical `lib.typ` and comemo reuses the whole compile.
fn sorted(obj: &serde_json::Map<String, serde_json::Value>) -> Vec<(&String, &serde_json::Value)> {
    let mut entries: Vec<_> = obj.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
}

/// The trailing comma keeps a single element an array rather than a
/// parenthesized scalar.
fn wrap_array(items: Vec<String>) -> String {
    if items.is_empty() {
        "()".to_string()
    } else {
        format!("({},)", items.join(", "))
    }
}

fn wrap_dict(items: Vec<String>) -> String {
    if items.is_empty() {
        "(:)".to_string()
    } else {
        format!("({},)", items.join(", "))
    }
}

pub fn generate_typst_toml() -> String {
    format!(
        r#"[package]
name = "{name}"
version = "{version}"
namespace = "{namespace}"
entrypoint = "lib.typ"
compiler = "0.15.0"
"#,
        name = HELPER_NAME,
        version = HELPER_VERSION,
        namespace = HELPER_NAMESPACE
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use quillmark_core::quill::QuillConfig;

    /// `lib.typ` of a document that refers to nothing, its plate JSON `data`
    /// under the `schema:` block `schema`.
    fn generate(schema: &str, data: &serde_json::Value) -> (String, Vec<ContentMap>) {
        let yaml = format!(
            "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
             schema:\n{schema}"
        );
        let config = QuillConfig::from_yaml_with_warnings(&yaml)
            .expect("the schema loads")
            .0;
        generate_lib_typ(
            &config
                .plate_data_from_json(data)
                .expect("the data is typed"),
            &SchemaMeta::from_config(&config),
            &Families::default(),
            &Resolution::default(),
            &DocIndex::default(),
        )
        .expect("generates")
    }

    /// The `schema:` block of a main card declaring `fields`, one a line.
    fn main_fields(fields: &[&str]) -> String {
        let fields: String = fields.iter().map(|f| format!("      {f}\n")).collect();
        format!("  main:\n    fields:\n{fields}")
    }

    const RICHTEXT: &str = "{ type: richtext, shape: blocks }";

    fn content(markdown: &str) -> serde_json::Value {
        let rt = quillmark_content::markdown::from_markdown(markdown)
            .expect("import")
            .content;
        rt.to_value()
    }

    #[test]
    fn inline_field_lowers_without_parbreak() {
        let schema = main_fields(&["subject: { type: richtext }", &format!("intro: {RICHTEXT}")]);
        let data = serde_json::json!({
            "subject": content("A **bold** subject"),
            "intro": content("An intro."),
        });
        let (lib, _) = generate(&schema, &data);
        assert!(
            lib.contains("[A #strong[bold] subject]"),
            "inline block should carry no parbreak: {lib}"
        );
        assert!(
            lib.contains("[\nAn intro.\n\n\n]"),
            "block field keeps its terminator: {lib}"
        );
    }

    /// An array field's elements lower against `items`, whose shape is one line.
    #[test]
    fn inline_array_lowers_each_element_without_parbreak() {
        let schema = main_fields(&["cc: { type: array, items: { type: richtext } }"]);
        let data = serde_json::json!({ "cc": [content("First"), content("Second **bold**")] });
        let (lib, _) = generate(&schema, &data);
        assert!(lib.contains("[First]"), "{lib}");
        assert!(lib.contains("[Second #strong[bold]]"), "{lib}");
    }

    #[test]
    fn content_field_becomes_a_referenced_block_with_a_bracket_window() {
        let schema = main_fields(&[&format!("intro: {RICHTEXT}")]);
        let data = serde_json::json!({ "intro": content("A **bold** intro.") });
        let (lib, windows) = generate(&schema, &data);

        let block = "[\nA #strong[bold] intro.\n\n\n]";
        assert!(lib.contains(&format!("#let _qm_c0 = {block}")));
        assert!(lib.contains("\"intro\": _qm_c0"));

        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].path, "intro");
        assert_eq!(&lib[windows[0].block.clone()], block);
    }

    /// The source map must be byte-accurate against the emitted `lib.typ`, not
    /// just against the emitter's own markup.
    #[test]
    fn segment_maps_index_the_generated_lib_typ() {
        let schema = main_fields(&[&format!("intro: {RICHTEXT}")]);
        let rt = quillmark_content::markdown::from_markdown("Hello **bold**.\n\nSecond para.")
            .expect("import")
            .content;
        let data = serde_json::json!({ "intro": rt.to_value() });
        let (lib, windows) = generate(&schema, &data);

        assert_eq!(windows.len(), 1);
        let cm = &windows[0];
        assert_eq!(cm.segments.len(), 2);
        let chars: Vec<char> = rt.text.chars().collect();
        let mut saw_bold = false;
        for seg in &cm.segments {
            assert!(seg.generated.start <= seg.generated.end && seg.generated.end <= lib.len());
            for (content_range, generated, ctx) in &seg.runs {
                let src: String = chars[content_range.clone()].iter().collect();
                let expect = ctx.escape(&src);
                assert_eq!(
                    &lib[generated.clone()],
                    expect,
                    "run inverts to its content slice"
                );
                assert!(
                    generated.start >= seg.generated.start && generated.end <= seg.generated.end
                );
                if src == "bold" {
                    saw_bold = true;
                }
            }
        }
        assert!(saw_bold, "the strong-wrapped run maps back to \"bold\"");
    }

    #[test]
    fn richtext_array_emits_a_block_per_nonblank_element() {
        let schema = main_fields(&[&format!("sections: {{ type: array, items: {RICHTEXT} }}")]);
        let data = serde_json::json!({
            "sections": [content("one"), content(""), content("three")]
        });
        let (lib, windows) = generate(&schema, &data);

        let paths: Vec<&str> = windows.iter().map(|w| w.path.as_str()).collect();
        assert_eq!(paths, vec!["sections.0", "sections.2"]);
        assert!(lib.contains("\"sections\": (_qm_c0, \"\", _qm_c1,)"));
    }

    #[test]
    fn date_fields_lower_to_native_datetimes_beside_a_display_closure() {
        let schema = main_fields(&[
            "issued: { type: date }",
            "at: { type: datetime }",
            "signed: { type: date? }",
        ]);
        let data = serde_json::json!({
            "issued": "2026-07-03",
            "at": "2026-07-03T09:30",
            "signed": null
        });
        let (lib, windows) = generate(&schema, &data);
        // The data cell is the constructor itself: `data.issued.year()` and
        // `data.issued < data.at` are ordinary Typst.
        assert!(
            lib.contains("\"issued\": datetime(year: 2026, month: 7, day: 3)"),
            "{lib}"
        );
        assert!(
            lib.contains(
                "\"at\": datetime(year: 2026, month: 7, day: 3, hour: 9, minute: 30, second: 0)"
            ),
            "{lib}"
        );
        assert!(lib.contains("\"signed\": none"), "{lib}");

        // The ink table reads the cell rather than repeating it.
        assert!(
            lib.contains(r#""issued": (..args) => text(data.at("issued").display(..args))"#),
            "{lib}"
        );
        assert!(lib.contains(r#""signed": (..args) => none"#), "{lib}");
        let windows: Vec<(&str, &str)> = windows
            .iter()
            .map(|w| (w.path.as_str(), &lib[w.block.clone()]))
            .collect();
        assert!(
            windows.contains(&("issued", r#"text(data.at("issued").display(..args))"#)),
            "{windows:?}"
        );
        assert!(windows.iter().any(|(p, _)| *p == "at"), "{windows:?}");
        assert!(!windows.iter().any(|(p, _)| *p == "signed"), "{windows:?}");
    }

    /// Every nested position the one-level nesting contract admits, for both
    /// rich types.
    #[test]
    fn nested_dates_and_content_lower_exactly_as_card_level_ones_do() {
        let schema = main_fields(&[
            "stamps: { type: array, items: { type: date } }",
            &format!(
                "contact: {{ type: object, properties: \
                 {{ reply_by: {{ type: date }}, note: {RICHTEXT} }} }}"
            ),
            &format!(
                "rows: {{ type: array, items: {{ type: object, properties: \
                 {{ on: {{ type: date }}, notes: {RICHTEXT} }} }} }}"
            ),
        ]);
        let data = serde_json::json!({
            "stamps": ["2026-01-02"],
            "contact": { "reply_by": "2026-03-04", "note": content("a **nested** note") },
            "rows": [{ "on": "2026-05-06", "notes": content("row _one_") }],
        });
        let (lib, windows) = generate(&schema, &data);

        assert!(
            lib.contains("\"stamps\": (datetime(year: 2026, month: 1, day: 2),)"),
            "an array element is a date: {lib}"
        );
        assert!(
            lib.contains("\"reply_by\": datetime(year: 2026, month: 3, day: 4)"),
            "an object property is a date: {lib}"
        );
        assert!(
            lib.contains("\"on\": datetime(year: 2026, month: 5, day: 6)"),
            "a typed-table row property is a date: {lib}"
        );
        assert!(
            lib.contains("[\na #strong[nested] note\n\n\n]"),
            "an object's content property is a markup block: {lib}"
        );
        assert!(
            lib.contains("[\nrow #emph[one]\n\n\n]"),
            "a row's content property is a markup block: {lib}"
        );
        // No canonical-content wire JSON survives anywhere in the data literal.
        assert!(!lib.contains("\"lines\""), "wire JSON leaked: {lib}");

        // Every projection keys on the address the recursion produced.
        let paths: Vec<&str> = windows.iter().map(|w| w.path.as_str()).collect();
        for expected in [
            "stamps.0",
            "contact.reply_by",
            "contact.note",
            "rows.0.on",
            "rows.0.notes",
        ] {
            assert!(paths.contains(&expected), "missing {expected}: {paths:?}");
        }
    }

    #[test]
    fn cards_carry_path_and_per_kind_ordinals() {
        let schema = "  main: {}\n  note:\n    body:\n    fields:\n      on: { type: date }\n";
        let data = serde_json::json!({
            "$cards": [
                { "$kind": "note", "$body": content("First body"), "on": "2026-01-02" },
                { "$kind": "note", "$body": content("Second body") }
            ]
        });
        let (lib, windows) = generate(&schema, &data);
        // Each instance gets its own windows, keyed by the card's full address.
        let paths: Vec<&str> = windows.iter().map(|w| w.path.as_str()).collect();
        assert!(paths.contains(&"$cards.note.0.$body"), "{paths:?}");
        assert!(paths.contains(&"$cards.note.1.$body"), "{paths:?}");
        assert!(paths.contains(&"$cards.note.0.on"), "{paths:?}");
        assert!(lib.contains("\"$path\": \"$cards.note.0.\""));
        assert!(lib.contains("\"$path\": \"$cards.note.1.\""));
        assert!(
            lib.contains("\"on\": datetime(year: 2026, month: 1, day: 2)"),
            "{lib}"
        );
        assert!(
            lib.contains(r#""$cards.note.0.on": (..args) => text(data.at("$cards").at(0).at("on").display(..args))"#),
            "a card date's ink keys on its per-instance address: {lib}"
        );
    }

    /// Every printable address has one `_qm-ink` entry read off `data`, a blank
    /// date's answering `none`, an array's is its elements' ink, and every
    /// dictionary but a matrix carries `$path`. Each scalar entry is windowed on the
    /// address it prints, the array's beside its elements' rather than around
    /// them.
    #[test]
    fn the_ink_table_keys_each_printable_address_and_windows_its_glyphs() {
        const PICK: &str = "{ type: enum, values: [a, b, AFRL] }";
        let schema = main_fields(&[
            &format!("subject: {PICK}"),
            "count: { type: integer }",
            "due: { type: date? }",
            &format!("tags: {{ type: array, items: {PICK} }}"),
            &format!(
                "rows: {{ type: array, items: {{ type: object, properties: {{ org: {PICK} }} }} }}"
            ),
            &format!(
                "grid: {{ type: object, properties: \
                 {{ a: {{ type: object, properties: {{ x: {PICK} }} }} }} }}"
            ),
        ]);
        let data = serde_json::json!({
            "subject": "Widgets",
            "count": -3,
            "due": null,
            "tags": ["a", "b"],
            "rows": [{ "org": "AFRL", "$path": "spoofed" }],
            "grid": { "a": { "x": "1" } },
        });
        let (lib, windows) = generate(&schema, &data);

        assert!(
            lib.contains(r#"#let data = {("$path": "", "$cards": (), "count": -3, "due": none, "grid": {("$path": "grid.", "a": {("$path": "grid.a.", "x": "1",)},)}, "rows": ({("$path": "rows.0.", "org": "AFRL",)},), "subject": "Widgets","#),
            "a key the schema does not declare is left out: {lib}"
        );
        let table = lib
            .lines()
            .find(|l| l.starts_with("#let _qm-ink"))
            .expect("the ink table");
        for entry in [
            r#""count": [#(data.at("count"))]"#,
            r#""due": (..args) => none"#,
            r#""rows.0.org": [#(data.at("rows").at(0).at("org"))]"#,
            r#""tags": ([#(data.at("tags").at(0))], [#(data.at("tags").at(1))],)"#,
            r#""tags.1": [#(data.at("tags").at(1))]"#,
        ] {
            assert!(table.contains(entry), "{entry} in {table}");
        }
        assert!(
            !table.contains("\"rows\":"),
            "a typed table has no ink: {table}"
        );

        let windows: Vec<(&str, &str)> = windows
            .iter()
            .map(|w| (w.path.as_str(), &lib[w.block.clone()]))
            .collect();
        assert_eq!(
            windows.iter().filter(|(p, _)| *p == "tags.0").count(),
            2,
            "the array's entry and the element's each window the element: {windows:?}"
        );
        for expected in [
            ("count", r#"[#(data.at("count"))]"#),
            ("grid.a.x", r#"[#(data.at("grid").at("a").at("x"))]"#),
            ("rows.0.org", r#"[#(data.at("rows").at(0).at("org"))]"#),
        ] {
            assert!(windows.contains(&expected), "{expected:?} in {windows:?}");
        }
        // `data` carries `$path` with no field of its own to print.
        let (lib, _) = generate(
            &schema,
            &serde_json::json!({ "grid": { "a": { "x": "1" } } }),
        );
        assert!(
            lib.contains("#let data = {(\"$path\": \"\", \"$cards\": (), \"grid\": "),
            "{lib}"
        );
    }

    #[test]
    fn meta_literal_carries_the_address_tables() {
        let schema = main_fields(&[
            "subject: { type: text }",
            "refs: { type: array, items: { type: text } }",
        ]);
        let (lib, _) = generate(&schema, &serde_json::json!({}));
        assert!(lib.contains("#let _qm-meta = ("));
        // A scalar is a leaf, and a primitive-element array offers its index
        // step onto one: neither carries a `props` entry.
        assert!(
            lib.contains("\"props\": (\"refs\": (\"item\": (:),), \"subject\": (:),)"),
            "{lib}"
        );
    }

    /// A matrix's held set lowers its roster members in roster order and its
    /// added items after them sorted, each against its own node. Each member
    /// carries `$path` and the matrix none, and the address tables are the
    /// schema's alone, the added step and the roster included, whatever the
    /// data holds.
    #[test]
    fn a_matrix_lowers_in_roster_order_under_static_tables() {
        let schema = main_fields(&[&format!(
            "quals: {{ type: matrix, open: true, members: {{ dco: DCO, cyber: Cyber }}, \
             properties: {{ detail: {RICHTEXT} }} }}"
        )]);
        let data = serde_json::json!({
            "quals": {
                "wing_ig": { "title": "Wing IG", "detail": content("81 TRW") },
                "cyber": { "detail": content("") },
                "aide": { "title": "Aide", "detail": content("") },
            }
        });
        let (lib, windows) = generate(&schema, &data);

        let at = |key: &str| {
            lib.find(&format!("\"{key}\": {{"))
                .unwrap_or_else(|| panic!("{key} in {lib}"))
        };
        assert!(
            at("cyber") < at("aide") && at("aide") < at("wing_ig"),
            "{lib}"
        );
        let paths: Vec<&str> = windows.iter().map(|w| w.path.as_str()).collect();
        for path in ["quals.wing_ig.detail", "quals.wing_ig.title"] {
            assert!(paths.contains(&path), "{path} in {paths:?}");
        }
        assert!(lib.contains("#let data = {(\"$path\": \"\", \"$cards\": (), \"quals\": {(\"cyber\": {(\"$path\": \"quals.cyber.\""), "{lib}");

        let tables = |lib: &str| {
            lib.lines()
                .find(|l| l.starts_with("#let _qm-meta"))
                .expect("the address tables")
                .to_string()
        };
        let (bare, _) = generate(&schema, &serde_json::json!({}));
        assert_eq!(tables(&lib), tables(&bare));
        for piece in [
            "\"roster\": ((\"dco\", \"DCO\",), (\"cyber\", \"Cyber\",),)",
            "\"added\": (\"props\": (\"detail\": (:), \"title\": (:),),)",
        ] {
            assert!(tables(&lib).contains(piece), "{piece} in {}", tables(&lib));
        }
    }

    /// Slots are located in the raw template only.
    #[test]
    fn data_containing_placeholder_text_cannot_hijack_the_splice() {
        let schema = main_fields(&["pick: { type: enum, values: [a] }"]);
        let data = serde_json::json!({
            "pick": "quoting the template: {content_blocks} and {data_literal}"
        });
        let (lib, _) = generate(&schema, &data);
        let payload = lib.find("quoting the template").expect("payload present");
        let data_binding = lib.find("#let data =").expect("data binding present");
        assert!(
            payload > data_binding,
            "the payload sits inside the data literal, after the real slot"
        );
    }

    /// A reorder-only `update` must be a `Source::replace` no-op.
    #[test]
    fn reordered_input_emits_byte_identical_source() {
        let schema = main_fields(&[
            &format!("intro: {RICHTEXT}"),
            &format!("note: {RICHTEXT}"),
            "issued: { type: date }",
            "extra: { type: object, properties: { x: { type: integer }, y: { type: integer } } }",
        ]) + "  note:\n    body:\n    fields:\n      on: { type: date }\n      tag: { type: text }\n";
        let a = serde_json::json!({
            "intro": content("The intro."),
            "note": content("The note."),
            "issued": "2026-01-02",
            "extra": { "x": 1, "y": 2 },
            "$cards": [ { "$kind": "note", "$body": content("Card body"), "on": "2027-03-04", "tag": "t" } ]
        });
        let b = serde_json::json!({
            "$cards": [ { "tag": "t", "on": "2027-03-04", "$body": content("Card body"), "$kind": "note" } ],
            "extra": { "y": 2, "x": 1 },
            "issued": "2026-01-02",
            "note": content("The note."),
            "intro": content("The intro.")
        });

        let (lib_a, win_a) = generate(&schema, &a);
        let (lib_b, win_b) = generate(&schema, &b);
        assert_eq!(lib_a, lib_b, "reordered input must emit identical source");
        let wa: Vec<_> = win_a.iter().map(|w| (&w.path, w.block.clone())).collect();
        let wb: Vec<_> = win_b.iter().map(|w| (&w.path, w.block.clone())).collect();
        assert_eq!(wa, wb, "windows must be identical too");
    }

    #[test]
    fn lit_serializes_the_json_value_model() {
        assert_eq!(lit(&serde_json::json!(null)), "none");
        assert_eq!(lit(&serde_json::json!(true)), "true");
        assert_eq!(lit(&serde_json::json!(42)), "42");
        assert_eq!(
            lit(&serde_json::json!(i64::MIN)),
            "(-9223372036854775807 - 1)"
        );
        assert_eq!(lit(&serde_json::json!(1.5)), "float(\"1.5\")");
        assert_eq!(lit(&serde_json::json!("hi")), "\"hi\"");
        assert_eq!(lit(&serde_json::json!([])), "()");
        assert_eq!(lit(&serde_json::json!([1])), "(1,)");
        assert_eq!(lit(&serde_json::json!({})), "(:)");
        assert_eq!(lit(&serde_json::json!({ "a": 1 })), "(\"a\": 1,)");
    }
}
