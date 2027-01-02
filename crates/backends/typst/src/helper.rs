//! Generates the virtual `@local/quillmark-helper` package that provides
//! document data to Typst plates.
//!
//! `lib.typ` is regenerated per render as pure source text: no runtime data
//! processing. Why each type lowers to its native value and why ink is keyed
//! by schema address instead of carried on the value: `prose/INVARIANTS.md`
//! § "The Typst backend".
//!
//! Output is **canonical**: dict keys emit in sorted order at every level (via
//! [`sorted`]), so equal plates produce byte-equal source regardless of the
//! document's field order. `$cards` array order is semantic and preserved. A
//! matrix keeps its plate's member order, the roster's and then the ids', which
//! no document's key order moves.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::emit::{
    Emission, EmitError, SegmentMap, emit_content, emit_content_lines, escape_string,
};
use crate::families::Families;
use crate::index::DocIndex;
use quillmark_content::model::Content;
use quillmark_core::attachment::Resolution;
use quillmark_core::document::BIBLIOGRAPHY_KEY;
use quillmark_core::path::DocPath;
use quillmark_core::plate::{Field, Member, Plate, PlateCard, Slot, Value};
use quillmark_core::quill::{
    CalendarDate, CalendarDateTime, CardSchema, ChildStep, FieldSchema, FieldType, ImageRef,
    PLATE_PATH_KEY as PATH_KEY, QuillConfig, Shape, TITLE_KEY, VARIANT_DISCRIMINANT_KEY,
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
/// every entry of the `_qm-ink` table. `address_tables` is [`address_tables`] of
/// the plate's quill. `Err` only on a content past the nesting bound, which
/// import already refuses ([`EmitError`]).
pub fn generate_lib_typ(
    plate: &Plate<'_>,
    address_tables: &str,
    families: &Families,
    images: &Resolution,
    index: &DocIndex,
) -> Result<(String, Vec<ContentMap>), EmitError> {
    let mut cg = Codegen::new(images, index);
    let data_literal = cg.emit_data(plate)?;
    let ink_literal = ink_literal(cg.ink);
    let bibliography = index.bibliography().map_or_else(
        || "none".to_string(),
        |source| format!("bytes(\"{}\")", escape_string(source)),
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
            + bibliography.len(),
    );
    let mut cursor = 0usize;
    let mut blocks_at = 0usize;
    let mut ink_at = 0usize;
    for (slot, value) in [
        ("{version}", HELPER_VERSION),
        ("{version}", HELPER_VERSION),
        ("{meta_literal}", address_tables),
        ("{offered_literal}", offered_literal.as_str()),
        ("{bibliography}", bibliography.as_str()),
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

    /// The data cell of `content` at `address` and, where it is not blank, the
    /// block binding the cell references. A blank content lowers to `""`, not a
    /// block. `inline` lowers to pure inline markup, with no block terminator to
    /// warn inside a paragraph.
    fn content(
        &mut self,
        address: &str,
        at: &DocPath,
        content: &Content,
        inline: bool,
    ) -> Result<(String, Option<Frag>), EmitError> {
        if content.is_blank() {
            return Ok((EMPTY.to_string(), None));
        }
        let emit = if inline {
            emit_content_lines
        } else {
            emit_content
        };
        let scope = format!("_qm_c{}", self.counter);
        let draw = crate::emit::Draw {
            images: self.images,
            field: address,
            index: self.index,
            at,
            labels: &Default::default(),
        };
        let emission = emit(content, &scope, Some(draw))?;
        let mut id = self.content_block(address, emission, inline && content.is_lines());
        if let Some(label) = self.index.title_name(at) {
            let label = escape_string(&label);
            self.blocks
                .push_str(&format!("#let {id}_l = _qm-title(\"{label}\", {id})\n"));
            id.push_str("_l");
        }
        let ink = Frag::from(id.clone());
        self.ink.push((address.to_string(), ink.clone()));
        Ok((id, Some(ink)))
    }

    fn slot(&mut self, slot: &Slot, inline: bool) -> Result<String, EmitError> {
        let (cell, _) = self.content(&slot.address, &slot.path, &slot.content, inline)?;
        Ok(cell)
    }

    /// The `data` dictionary. Every `$` key sorts ahead of the fields.
    fn emit_data(&mut self, plate: &Plate<'_>) -> Result<String, EmitError> {
        let card = &plate.document;
        let mut dict = Container::default();
        if plate.bibliography.is_some() {
            dict.push(BIBLIOGRAPHY_KEY, "_qm-bibliography".to_string());
        }
        if let Some(body) = &card.body {
            dict.push("$body", self.slot(body, false)?);
        }
        let cards = plate.cards.iter().enumerate();
        let cards = cards
            .map(|(i, card)| self.emit_card(card, &format!("data.at(\"$cards\").at({i})")))
            .collect::<Result<_, _>>()?;
        dict.push("$cards", wrap_array(cards));
        dict.push("$quill", string_literal(&plate.quill));
        self.title_and_fields(card, "data", &mut dict)?;
        Ok(dict.finish(Some("")))
    }

    fn emit_card(&mut self, card: &PlateCard<'_>, access: &str) -> Result<String, EmitError> {
        let mut dict = Container::default();
        if let Some(body) = &card.body {
            dict.push("$body", self.slot(body, false)?);
        }
        dict.push("$kind", string_literal(&card.schema.name));
        self.title_and_fields(card, access, &mut dict)?;
        Ok(dict.finish(Some(&card.address)))
    }

    fn title_and_fields(
        &mut self,
        card: &PlateCard<'_>,
        access: &str,
        dict: &mut Container,
    ) -> Result<(), EmitError> {
        if let Some(title) = &card.title {
            dict.push(TITLE_KEY, self.slot(title, true)?);
        }
        self.fields(&card.fields, access, dict)
    }

    fn fields(
        &mut self,
        fields: &[Field<'_>],
        access: &str,
        dict: &mut Container,
    ) -> Result<(), EmitError> {
        for field in sorted(fields) {
            let (cell, _) = self.emit_field(field, &member_access(access, &field.name))?;
            dict.push(&field.name, cell);
        }
        Ok(())
    }

    /// Lower one field into its data expression and the ink an array of it
    /// holds in its place, `None` where it has none. `access` is the expression
    /// reading the field off `data`, so every `_qm-ink` entry reads the value
    /// the data literal holds.
    fn emit_field(
        &mut self,
        field: &Field<'_>,
        access: &str,
    ) -> Result<(String, Option<Frag>), EmitError> {
        let address = field.address.as_str();
        Ok(match &field.value {
            Value::None => {
                match &field.schema.r#type {
                    FieldType::Date | FieldType::DateTime => self.no_date(address),
                    FieldType::Image => self.no_image(address),
                    FieldType::Number
                    | FieldType::Integer
                    | FieldType::Boolean
                    | FieldType::Enum { .. }
                    | FieldType::Text { .. }
                    | FieldType::RichText { .. }
                    | FieldType::Array
                    | FieldType::Object
                    | FieldType::Matrix { .. } => {}
                }
                (NONE.to_string(), None)
            }
            Value::Text(content) | Value::RichText(content) => {
                self.content(address, &field.path, content, holds_lines(field.schema))?
            }
            Value::Integer(number) | Value::Number(number) => {
                self.printed(address, access, number_literal(number))
            }
            Value::Boolean(answer) => self.printed(address, access, answer.to_string()),
            Value::Enum(member) => self.choice(address, access, member),
            Value::Variant { chosen, fields } => {
                let mut cells = Container::default();
                self.fields(fields, access, &mut cells)?;
                let (cell, _) = self.choice(
                    &format!("{address}.{VARIANT_DISCRIMINANT_KEY}"),
                    &member_access(access, VARIANT_DISCRIMINANT_KEY),
                    chosen,
                );
                cells.push(VARIANT_DISCRIMINANT_KEY, cell);
                cells.sort();
                (cells.finish(Some(address)), None)
            }
            Value::Date(date) => self.date(address, access, date.map(date_literal)),
            Value::DateTime(at) => self.date(address, access, at.map(datetime_literal)),
            Value::Image(image) => self.image(address, image.as_ref()),
            Value::Array(elements) => {
                let mut cells = Vec::with_capacity(elements.len());
                let mut inks = Vec::with_capacity(elements.len());
                for (i, element) in elements.iter().enumerate() {
                    let (cell, ink) = self.emit_field(element, &format!("{access}.at({i})"))?;
                    cells.push(cell);
                    inks.push(ink.unwrap_or_else(|| Frag::from(NONE)));
                }
                let ink = has_ink(field.schema).then(|| Frag::wrap(inks, "()"));
                if let Some(ink) = &ink {
                    self.ink.push((address.to_string(), ink.clone()));
                }
                (wrap_array(cells), ink)
            }
            Value::Object(fields) => {
                let mut dict = Container::default();
                self.fields(fields, access, &mut dict)?;
                (dict.finish(Some(address)), None)
            }
            // A matrix's own dictionary keeps exactly its members as keys:
            // `roster` reads it through the dictionary declaring it.
            Value::Matrix(members) => {
                let mut dict = Container::default();
                for member in members.iter().filter(|member| member.held) {
                    let cell = self.emit_member(member, &member_access(access, &member.id))?;
                    dict.push(&member.id, cell);
                }
                (dict.finish(None), None)
            }
        })
    }

    fn emit_member(&mut self, member: &Member<'_>, access: &str) -> Result<String, EmitError> {
        let mut dict = Container::default();
        self.fields(&member.fields, access, &mut dict)?;
        Ok(dict.finish(Some(&member.address)))
    }

    /// A scalar cell, whose ink is the value as Typst prints it.
    fn printed(&mut self, address: &str, access: &str, cell: String) -> (String, Option<Frag>) {
        let ink = Frag::window(address, format!("[#({access})]"));
        self.ink.push((address.to_string(), ink.clone()));
        (cell, Some(ink))
    }

    /// An enum's cell. The blank has no ink.
    fn choice(&mut self, address: &str, access: &str, member: &str) -> (String, Option<Frag>) {
        match member {
            "" => (EMPTY.to_string(), None),
            member => self.printed(address, access, string_literal(member)),
        }
    }

    /// The native cell, `none` where the date is blank, so a plate's `!= none`
    /// guard reads it, and the ink that displays it by a pattern.
    fn date(
        &mut self,
        address: &str,
        access: &str,
        date: Option<String>,
    ) -> (String, Option<Frag>) {
        let Some(date) = date else {
            self.no_date(address);
            return (NONE.to_string(), None);
        };
        // The window covers exactly the `text(..)` call: the node whose span the
        // produced glyphs carry.
        let text = |args: &str| Frag::window(address, format!("text({access}.display({args}))"));
        let mut entry = Frag::from("(..args) => ");
        entry.append(text("..args"));
        self.ink.push((address.to_string(), entry));
        (date, Some(text("")))
    }

    /// A blank date's ink, which still answers a pattern.
    fn no_date(&mut self, address: &str) {
        self.ink
            .push((address.to_string(), Frag::from("(..args) => none")));
    }

    fn no_image(&mut self, address: &str) {
        self.ink.push((
            address.to_string(),
            Frag::from("(decorative: false, ..args) => none"),
        ));
    }

    /// An image's data cell, its alt text and nothing a plate could hand to
    /// Typst's own `image`, and the ink an array of images holds in its place.
    /// The `_qm-ink` entry takes `decorative` and `image`'s own arguments, and
    /// draws only a key this compile may draw; any other answers `none`.
    fn image(&mut self, address: &str, image: Option<&ImageRef>) -> (String, Option<Frag>) {
        let Some(image) = image else {
            self.no_image(address);
            return (NONE.to_string(), None);
        };
        let data = format!("(alt: \"{}\")", escape_string(&image.alt));
        let Some((slot, format)) = self.images.drawable(&image.src) else {
            self.no_image(address);
            return (data, None);
        };
        let file = attachment_file(slot);
        let alt = match image.alt.as_str() {
            "" => "none".to_string(),
            alt => format!("\"{}\"", escape_string(alt)),
        };
        let mark = |decorative: &str, alt_arg: &str, args: &str| {
            let mut out = Frag::from(format!(
                "_qm-image-mark({decorative}, \"{}\", ",
                escape_string(address)
            ));
            out.append(Frag::window(
                address,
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
        self.ink.push((address.to_string(), entry));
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

/// Whether a field `schema` declares has ink: every type a plate prints, and an
/// array of them. A container does not; it carries `$path` for its own cells'
/// ink to address by.
fn has_ink(schema: &FieldSchema) -> bool {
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
        FieldType::Array => schema.items.as_deref().is_some_and(has_ink),
        FieldType::Object | FieldType::Matrix { .. } => false,
    }
}

/// Whether a content field holds lines alone, which lower with no break at the
/// value's end.
fn holds_lines(schema: &FieldSchema) -> bool {
    matches!(
        schema.r#type,
        FieldType::Text {
            shape: Shape::Line | Shape::Lines
        } | FieldType::RichText {
            shape: Shape::Line | Shape::Lines
        }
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

/// A dictionary under construction, each key as its literal.
#[derive(Default)]
struct Container {
    items: Vec<(String, String)>,
}

impl Container {
    fn push(&mut self, key: &str, expr: String) {
        self.items.push((string_literal(key), expr));
    }

    fn sort(&mut self) {
        self.items.sort_by(|a, b| a.0.cmp(&b.0));
    }

    fn literal(self) -> String {
        wrap_dict(
            self.items
                .into_iter()
                .map(|(key, expr)| format!("{key}: {expr}"))
                .collect(),
        )
    }

    /// The prefix of the addresses below `address` leads as `$path`, for
    /// `ink(dict, key)` and `roster(dict, key)` to address by. The `{..}` code
    /// block is a unit Typst's incremental reparser swaps alone, so a value edit
    /// inside a card or a row reparses that block, not the whole literal.
    fn finish(mut self, address: Option<&str>) -> String {
        if let Some(address) = address {
            let prefix = match address {
                "" => EMPTY.to_string(),
                address => string_literal(&format!("{address}.")),
            };
            self.items.insert(0, (string_literal(PATH_KEY), prefix));
        }
        format!("{{{}}}", self.literal())
    }
}

/// Each address a plate of `config` may write, as the `_qm-meta` literal
/// `_qm-node` walks: the schema pruned to the steps an address takes. A node
/// offers a property step (`props`), an index step (`item`), a matrix its
/// `roster` and, where it is open, an `added` step for any other member id, and
/// an image field the `image` that marks it. A leaf is the empty dictionary.
pub fn address_tables(config: &QuillConfig) -> String {
    let mut document = card_addresses(&config.document);
    if config.bibliography.is_some() {
        document.insert(BIBLIOGRAPHY_KEY, wrap_dict(Vec::new()));
    }
    let kinds = config.card_kinds.iter();
    let kinds = kinds.map(|card| (card.name.as_str(), props_node(card_addresses(card))));
    node([
        ("cards", node(kinds.collect::<BTreeMap<_, _>>())),
        ("fields", props_node(document)),
    ])
}

fn card_addresses(card: &CardSchema) -> BTreeMap<&str, String> {
    let fields = card.fields.iter();
    let mut out: BTreeMap<&str, String> = fields
        .map(|(name, field)| (name.as_str(), address_node(field)))
        .collect();
    if let Some(title) = &card.title {
        out.insert(TITLE_KEY, address_node(title.field()));
    }
    if card.body_enabled() {
        out.insert("$body", wrap_dict(Vec::new()));
    }
    out
}

fn address_node(field: &FieldSchema) -> String {
    match &field.r#type {
        FieldType::Matrix { roster, .. } => {
            let mut steps = Vec::new();
            if let Some(added) = &field.added_item {
                steps.push(("added", address_node(added)));
            }
            if let Some(member) = field.member.as_deref().filter(|_| !roster.is_empty()) {
                let member = address_node(member);
                let props: BTreeMap<&str, String> = roster
                    .keys()
                    .map(|id| (id.as_str(), member.clone()))
                    .collect();
                steps.push(("props", node(props)));
            }
            let pairs = roster
                .iter()
                .map(|(id, title)| wrap_array(vec![string_literal(id), string_literal(title)]));
            steps.push(("roster", wrap_array(pairs.collect())));
            node(steps)
        }
        FieldType::Image => node([("image", true.to_string())]),
        FieldType::Text { .. }
        | FieldType::RichText { .. }
        | FieldType::Number
        | FieldType::Integer
        | FieldType::Boolean
        | FieldType::Date
        | FieldType::DateTime
        | FieldType::Enum { .. }
        | FieldType::Array
        | FieldType::Object => {
            let mut item = None;
            let mut props = BTreeMap::new();
            for (step, child) in field.children() {
                match step {
                    ChildStep::Items => item = Some(address_node(child)),
                    ChildStep::Property(name)
                    | ChildStep::Column(name)
                    | ChildStep::Variant { name, .. } => {
                        props.insert(name, address_node(child));
                    }
                }
            }
            if field.is_variant_bearing() {
                props.insert(VARIANT_DISCRIMINANT_KEY, wrap_dict(Vec::new()));
            }
            match item {
                Some(item) => node([("item", item)]),
                None => props_node(props),
            }
        }
    }
}

fn props_node(props: BTreeMap<&str, String>) -> String {
    match props.is_empty() {
        true => wrap_dict(Vec::new()),
        false => node([("props", node(props))]),
    }
}

fn node<'a>(entries: impl IntoIterator<Item = (&'a str, String)>) -> String {
    let mut out = Container::default();
    for (key, value) in entries {
        out.push(key, value);
    }
    out.literal()
}

const NONE: &str = "none";
const EMPTY: &str = "\"\"";

fn string_literal(s: &str) -> String {
    format!("\"{}\"", escape_string(s))
}

/// An integral `i64` as an int literal, any other number as `float("..")`: a
/// Typst float literal takes no exponent, and the constructor parses every
/// finite `f64`.
fn number_literal(n: &serde_json::Number) -> String {
    match n.as_i64() {
        // Typst lexes a negative literal as unary `-` over an unsigned
        // magnitude, and `i64::MIN`'s magnitude overflows i64, so it would not
        // round-trip as a literal.
        Some(i64::MIN) => "(-9223372036854775807 - 1)".to_string(),
        Some(i) => i.to_string(),
        None => format!(
            "float(\"{}\")",
            n.as_f64().expect("json numbers are finite")
        ),
    }
}

fn date_literal(date: CalendarDate) -> String {
    let (year, month, day) = (date.year(), date.month(), date.day());
    format!("datetime(year: {year}, month: {month}, day: {day})")
}

fn datetime_literal(at: CalendarDateTime) -> String {
    let date = at.date();
    let (year, month, day) = (date.year(), date.month(), date.day());
    let (hour, minute, second) = (at.hour(), at.minute(), at.second());
    format!(
        "datetime(year: {year}, month: {month}, day: {day}, \
         hour: {hour}, minute: {minute}, second: {second})"
    )
}

fn member_access(access: &str, key: &str) -> String {
    format!("{access}.at({})", string_literal(key))
}

/// `fields` by name, so the generated source is a function of the plate's
/// values: a reorder-only `update` produces byte-identical `lib.typ` and comemo
/// reuses the whole compile.
fn sorted<'p, 'q>(fields: &'p [Field<'q>]) -> Vec<&'p Field<'q>> {
    let mut fields: Vec<_> = fields.iter().collect();
    fields.sort_by(|a, b| a.name.cmp(&b.name));
    fields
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

    use crate::test_support::{content, plate, quill};
    use serde_json::json;

    /// [`generate_lib_typ`] of the document of a quill declaring `schema` that
    /// holds `data` and names no family, image or label.
    fn generate(schema: &str, data: &serde_json::Value) -> (String, Vec<ContentMap>) {
        let quill = quill(schema, "", &[]);
        generate_lib_typ(
            &plate(&quill, data),
            &address_tables(quill.config()),
            &Families::default(),
            &Resolution::default(),
            &DocIndex::default(),
        )
        .expect("generates")
    }

    /// A `schema:` block of the document fields `fields`, one flow mapping a line.
    fn document(fields: &str) -> String {
        let fields: String = fields
            .lines()
            .map(|field| format!("      {}\n", field.trim()))
            .collect();
        format!("schema:\n  document:\n    fields:\n{fields}")
    }

    const INTRO: &str = "intro: { type: richtext, shape: blocks }";

    #[test]
    fn content_field_becomes_a_referenced_block_with_a_bracket_window() {
        let data = json!({ "intro": content("A **bold** intro.") });
        let (lib, windows) = generate(&document(INTRO), &data);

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
        let rt = quillmark_content::markdown::from_markdown("Hello **bold**.\n\nSecond para.")
            .expect("import")
            .content;
        let data = json!({ "intro": rt.to_value() });
        let (lib, windows) = generate(&document(INTRO), &data);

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
    fn date_fields_lower_to_native_datetimes_beside_a_display_closure() {
        let schema = document(
            "issued: { type: date }
             at: { type: datetime }
             signed: { type: date }",
        );
        let data = json!({ "issued": "2026-07-03", "at": "2026-07-03T09:30" });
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
        let schema = document(
            "stamps: { type: array, items: { type: date } }
             contact: { type: object, properties: { reply_by: { type: date }, note: { type: richtext, shape: blocks } } }
             rows: { type: array, items: { type: object, properties: { on: { type: date }, notes: { type: richtext, shape: blocks } } } }",
        );
        let data = json!({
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
        let schema = "schema:\n  document: {}\n  note:\n    body: {}\n    fields:\n      on: { type: date }\n";
        let data = json!({
            "$cards": [
                { "$kind": "note", "$body": content("First body"), "on": "2026-01-02" },
                { "$kind": "note", "$body": content("Second body") }
            ]
        });
        let (lib, windows) = generate(schema, &data);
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

    /// Every printable address but a blank string's has one `_qm-ink` entry read
    /// off `data`, a blank date's answering `none`, an array's is its elements'
    /// ink, and every dictionary but a matrix carries `$path`. Each scalar entry is windowed on the
    /// address it prints, the array's beside its elements' rather than around
    /// them.
    #[test]
    fn the_ink_table_keys_each_printable_address_and_windows_its_glyphs() {
        let schema = document(
            "subject: { type: enum, values: [Widgets] }
             count: { type: integer }
             due: { type: date? }
             tags: { type: array, items: { type: enum, values: [a] } }
             unit: { type: enum, values: [m] }
             rows: { type: array, items: { type: object, properties: { org: { type: enum, values: [AFRL] } } } }
             grid: { type: object, properties: { x: { type: enum, values: [\"1\"] } } }",
        );
        let data = json!({
            "subject": "Widgets",
            "count": -3,
            "tags": ["a", ""],
            "rows": [{ "org": "AFRL" }],
            "grid": { "x": "1" },
        });
        let (lib, windows) = generate(&schema, &data);

        assert!(
            lib.contains(r#"#let data = {("$path": "", "$cards": (), "$quill": "t@0.1", "count": -3, "due": none, "grid": {("$path": "grid.", "x": "1",)}, "rows": ({("$path": "rows.0.", "org": "AFRL",)},), "subject": "Widgets","#),
            "{lib}"
        );
        let table = lib
            .lines()
            .find(|l| l.starts_with("#let _qm-ink"))
            .expect("the ink table");
        for entry in [
            r#""count": [#(data.at("count"))]"#,
            r#""due": (..args) => none"#,
            r#""rows.0.org": [#(data.at("rows").at(0).at("org"))]"#,
            r#""tags": ([#(data.at("tags").at(0))], none,)"#,
            r#""tags.0": [#(data.at("tags").at(0))]"#,
        ] {
            assert!(table.contains(entry), "{entry} in {table}");
        }
        for blank in ["unit", "tags.1"] {
            assert!(
                !table.contains(&format!("\"{blank}\":")),
                "{blank} in {table}"
            );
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
            ("grid.x", r#"[#(data.at("grid").at("x"))]"#),
            ("rows.0.org", r#"[#(data.at("rows").at(0).at("org"))]"#),
        ] {
            assert!(windows.contains(&expected), "{expected:?} in {windows:?}");
        }
    }

    /// A matrix's held set lowers its roster members in roster order and its
    /// added items after them sorted, each against its own node. Each member
    /// carries `$path` and the matrix none, and the address tables are the
    /// schema's alone, the added step and the roster included.
    #[test]
    fn a_matrix_lowers_in_roster_order_under_static_tables() {
        let schema = document(
            "quals: { type: matrix, open: true, members: { dco: DCO, cyber: Cyber }, properties: { detail: { type: richtext, shape: blocks } } }",
        );
        let data = json!({
            "quals": {
                "wing_ig": { "title": "Wing IG", "detail": content("81 TRW") },
                "cyber": {},
                "aide": { "title": "Aide" },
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
        assert!(
            lib.contains("\"quals\": {(\"cyber\": {(\"$path\": \"quals.cyber.\""),
            "{lib}"
        );

        let tables = lib
            .lines()
            .find(|l| l.starts_with("#let _qm-meta"))
            .expect("the address tables");
        for piece in [
            "\"roster\": ((\"dco\", \"DCO\",), (\"cyber\", \"Cyber\",),)",
            "\"added\": (\"props\": (\"detail\": (:), \"title\": (:),),)",
        ] {
            assert!(tables.contains(piece), "{piece} in {tables}");
        }
    }

    /// Slots are located in the raw template only.
    #[test]
    fn data_containing_placeholder_text_cannot_hijack_the_splice() {
        let alt = "quoting the template: {content_blocks} and {data_literal}";
        let data = json!({ "logo": { "src": "a.png", "alt": alt } });
        let (lib, _) = generate(&document("logo: { type: image }"), &data);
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
        let schema = "schema:\n  document:\n    fields:\n      lead: { type: richtext, shape: blocks }\n      note: { type: richtext, shape: blocks }\n      issued: { type: date }\n      extra: { type: object, properties: { x: { type: integer }, y: { type: integer } } }\n  note:\n    body: {}\n    fields:\n      on: { type: date }\n      tag: { type: text }\n";
        let a = json!({
            "lead": content("The lead."),
            "note": content("The note."),
            "issued": "2026-01-02",
            "extra": { "x": 1, "y": 2 },
            "$cards": [ { "$kind": "note", "$body": content("Card body"), "on": "2027-03-04", "tag": "t" } ]
        });
        let b = json!({
            "$cards": [ { "tag": "t", "on": "2027-03-04", "$body": content("Card body"), "$kind": "note" } ],
            "extra": { "y": 2, "x": 1 },
            "issued": "2026-01-02",
            "note": content("The note."),
            "lead": content("The lead.")
        });

        let (lib_a, win_a) = generate(schema, &a);
        let (lib_b, win_b) = generate(schema, &b);
        assert_eq!(lib_a, lib_b, "reordered input must emit identical source");
        let wa: Vec<_> = win_a.iter().map(|w| (&w.path, w.block.clone())).collect();
        let wb: Vec<_> = win_b.iter().map(|w| (&w.path, w.block.clone())).collect();
        assert_eq!(wa, wb, "windows must be identical too");
    }
}
