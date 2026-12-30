use crate::error::{WasmError, js_err};
use crate::types::Diagnostic;
#[cfg(feature = "render")]
use crate::types::{
    ChangeSet, ContentHit, FieldRegion, QuillCheck, RenderOptions, RenderResult, TypstWorkspace,
};
use js_sys::{Array, Uint8Array};
#[cfg(feature = "render")]
use quillmark_content::units::Utf16;
#[cfg(feature = "render")]
use serde::Serialize;
use std::collections::HashMap;
#[cfg(feature = "render")]
use tsify::Ts;
use wasm_bindgen::prelude::*;

mod content;

#[wasm_bindgen(typescript_custom_section)]
const METADATA_TS: &'static str = r#"
/** UI layout hints for a single field. Display order is not a hint: key order
 * in the schema's `fields`/`properties` objects is the ordering contract. */
export interface QuillFieldUi {
    /** The id of the card group holding the field, a key of the card's
     *  `ui.groups`. */
    group?: string;
    compact?: boolean;
    /** Label for an `enum`'s blank option. Absent, the consumer supplies a
     *  conventional label of its own. */
    blank_title?: string;
    /** The control the field asks for, where the shape admits more than one.
     *  `"table"` is valid only on an `array` whose `items` is an `object`.
     *  Every column is a leaf, a contract refused at load as
     *  `quill::table_column_not_leaf`. It is a request: a consumer that
     *  cannot draws its own choice for the type. */
    layout?: "table";
}

/** One group in a card's `ui.groups`: a display-label override for the
 * group id (the map key). An empty object carries no override, and the
 * consumer derives the label from the id (`memo_for` → "Memo For"). */
export interface QuillGroupUi {
    title?: string;
}

/** UI layout hints for a card (the document card or a named card kind). */
export interface QuillCardUi {
    /** The card's groups keyed by id, each holding at least one field, which
     * names it in its `ui.group`. Key order is the display-order contract, as
     * with `fields`. Absent when the card declares no groups. */
    groups?: Record<string, QuillGroupUi>;
}

/** A card kind's body. Present, the kind takes prose; absent, consumers
 *  accept and store no body for it. */
export interface QuillCardBody {
    /** What the body holds, for the writer. */
    description?: string;
    /** A made-up body in markdown, which `exampleDocument()` commits. */
    example?: string;
}

export type QuillFieldType = "number" | "integer" | "boolean" | "array" | "object" | "date" | "datetime" | "text" | "richtext" | "enum" | "matrix" | "image";

/** Schema entry for a single field declared in a quill's `Quill.yaml`.
 *
 * `default` is the value an unanswered cell renders. An absent field without a
 * `default` blank-fills. `example` is a made-up value of the same type, which
 * answers no cell: `exampleDocument()` commits it.
 */
export interface QuillFieldSchema {
    /** A trailing `?` marks the cell optional: unanswered, it renders `none`
     *  rather than its type's blank, and it never carries a `default`. A
     *  consumer offers a way back to unanswered (`removeField`) on such a cell. */
    type: QuillFieldType | `${Exclude<QuillFieldType, "object" | "matrix">}?`;
    /** The field's label, a literal. Absent, the consumer humanizes the key
     *  (`memo_for` → "Memo For"). Never present on an array's `items`. */
    title?: string;
    description?: string;
    default?: unknown;
    example?: unknown;
    /** The closed set of allowed values. Required on `type: "enum"`, and valid
     *  nowhere else. */
    values?: string[];
    /** Per-member field sets on a `type: "enum"` field that is a card's own
     *  field or a typed dictionary's property, keyed by member: the fields that
     *  exist only where the discriminant holds that member. Declaring it makes
     *  the field stored as a container, `{value: <member>, …that member's
     *  fields}`, rather than a bare string. */
    variants?: Record<string, Record<string, QuillFieldSchema>>;
    /** The roster of a `type: "matrix"` field, required there and valid
     *  nowhere else: member id to display title, key order the display order.
     *  A member is held by being present in the document, as a mapping of the
     *  field's `properties` (the columns) or a bare `true`; unticking removes
     *  it. Its own address `<field>.<member id>` is the tick, and each column
     *  addresses one step further down. */
    members?: Record<string, string>;
    /** `true` on a `type: "matrix"` field admitting items a document adds
     *  beside the roster: each keyed by a snake_case id and carrying a
     *  `title` string, not blank, beside the columns, held by being present.
     *  Valid only on a matrix. */
    open?: boolean;
    ui?: QuillFieldUi;
    properties?: Record<string, QuillFieldSchema>;
    items?: QuillFieldSchema;
    /** A `number` or `integer` field's least value. Valid only on those
     *  types: a value below it refuses with `validation::out_of_range` and
     *  does not render. */
    min?: number;
    /** On a `number` or `integer`, the greatest value, refused past it as
     *  `min` is. On an `array` the element cap, and on a `text` or `richtext`
     *  field the character cap (Unicode scalar values of its plain text,
     *  trailing line breaks aside): a document over a cap warns
     *  `validation::cardinality` or `validation::over_length` and renders.
     *  Valid only on those types. */
    max?: number;
    /** How much a `text` or `richtext` value holds, valid nowhere else.
     *  Absent, the field is one line, with no break, container or island.
     *  `"lines"` admits line breaks and paragraphs. `"blocks"`, on a
     *  `richtext` only, admits lists, headings, quotes, code, rules and
     *  tables too. */
    shape?: "lines" | "blocks";
}

/** What a kind says of its title, one line of text. A kind that says nothing
 *  of it has a title all the same. */
export interface QuillCardTitle {
    description?: string;
    example?: string | Content;
    /** The character cap, warned past it as a field's `max` is. */
    max?: number;
}

/** Schema entry for the document card or a named card kind. */
export interface QuillCardSchema {
    /** The kind's label, a literal. Absent, the consumer humanizes the kind
     *  name. An instance is labelled by its title. */
    label?: string;
    title?: QuillCardTitle;
    description?: string;
    fields: Record<string, QuillFieldSchema>;
    ui?: QuillCardUi;
    /** Present when the kind takes prose. */
    body?: QuillCardBody;
    /** What `seedCard` writes into a new card of this kind where the
     *  document's `$seed` carries no entry for it: the `$seed[kind]` shape, fields plus
     *  an optional `$title` and `$body`. The title is under `$title` alone;
     *  a `title` key names a field. Never present on `document`. */
    seed?: Record<string, unknown>;
}

/** What a quill says of its document's bibliography. */
export interface QuillBibliography {
    /** What the document cites, for the writer. */
    description?: string;
    /** Made-up works as BibTeX, which `exampleDocument()` commits. */
    example?: string;
}

/** Schema entry for the document card, and for what a document has once. */
export interface QuillDocumentSchema extends QuillCardSchema {
    /** Present when the quill's plate draws a bibliography. */
    bibliography?: QuillBibliography;
}

/**
 * Document schema returned by `Quill.schema`, shaped as the `schema:` block
 * of `Quill.yaml` is: `document` and each card kind as peers keyed by kind name,
 * `document` first and the kinds in declaration order. The user-fillable fields
 * only: the quill reference (`${metadata.name}@${metadata.version}`) and
 * card-kind discriminators are document-level metadata, not schema fields.
 */
export type QuillSchema = { document: QuillDocumentSchema } & Record<string, QuillCardSchema>;

/**
 * One card of an `AuthoringDocument`: its kind, its title as Markdown, its
 * fields in the values form and its body as Markdown. A title is under `fields`
 * where the kind declares a field named `title`. `null` anywhere a value goes is absent.
 */
export interface AuthoringCard {
    kind: string;
    title?: string | null;
    fields?: Record<string, unknown> | null;
    body?: string | null;
}

/**
 * The JSON a model reads and writes, described by `Quill.authoringSchema`:
 * the document card's title, fields and body, the document's bibliography as
 * BibTeX, and the composable cards in order.
 */
export interface AuthoringDocument {
    title?: string | null;
    fields?: Record<string, unknown> | null;
    body?: string | null;
    bibliography?: string | null;
    cards?: AuthoringCard[] | null;
}

/**
 * Identity snapshot mirroring the `quill:` section of `Quill.yaml`. The schema
 * lives on `Quill.schema`; output formats are a resolved-backend capability read
 * from `Engine.supportedFormats`, not part of this config snapshot.
 */
export interface QuillMetadata {
    name: string;
    version: string;
    backend: string;
    author: string;
    description: string;
    /** An SPDX license expression; absent when the quill declares none. */
    license?: string;
    /** An absolute `http(s)` URL; absent when the quill declares none. */
    homepage?: string;
}
"#;

/// Mirrors `quillmark_core::document::CardWire`. `CardInput` is referenced by
/// name via `unchecked_param_type`.
#[wasm_bindgen(typescript_custom_section)]
const CARD_TS: &'static str = r#"
/**
 * A path to a value nested inside a field `value`: `string` keys and
 * `number` array indices, e.g. `["addr", "street"]` or `["recipients", 0, "name"]`.
 */
export type PathStep = string | number;

/** A field or comment entry in a `Card.payloadItems` list. */
export type PayloadItem =
    | {
          type: "field";
          key: string;
          value: unknown;
      }
    | { type: "comment"; text: string; inline?: boolean };

/**
 * A single card block, as read back from a document. Every `Card` is a valid
 * `CardInput`, so a card read from one document pushes straight into another.
 *
 * `$` system entries are hoisted to named fields: `kind`,
 * `id` (the `$id`, composable cards only), `quill` (`$quill`
 * `name@version`, document card only), `ext` (`$ext`), and `seed` (the `$seed`
 * per-kind overlay map, document card only). `title` is the card's title, one line of
 * `Content`, absent where it has none, and `label` what a reference in any card names
 * it by, `{#label}` on its line (composable cards only). `payloadItems` carries user fields and
 * comments in order.
 */
export interface Card {
    kind: string;
    id?: string;
    quill?: string;
    title?: Content;
    label?: string;
    ext?: Record<string, unknown>;
    seed?: Record<string, unknown>;
    payloadItems: PayloadItem[];
    /**
     * The card body as canonical `Content`, never a markdown string. For the
     * markdown projection call `exportMarkdown(card.body)`.
     */
    body: Content;
}

/**
 * What `writer.addCard` answers: the placed card's `$id`, and the fields'
 * `parse::dropped_construct` warnings then the body import's, anchored under
 * the placed card.
 */
export interface CardAdded {
    id: string;
    warnings: Diagnostic[];
}

/**
 * The receipt of a writer's `set` and `setAll`. `droppedAnchors` names every
 * anchor the written fields held that none of them holds now, as the selector
 * `reattach` takes, read off the stored value. `warnings` holds a
 * `parse::dropped_construct` per construct a `richtext` markdown string
 * dropped, at the string's path.
 */
export interface FieldsSet {
    droppedAnchors: AnchorContext[];
    warnings: Diagnostic[];
}

/**
 * A card written *into* a document, accepted by `doc.unchecked.insertCard`. Like
 * `Card`, but `title` and `body` also take a markdown `string`, and every field but `kind`
 * is optional (defaulting to no payload items and an empty body). A card
 * without an `id` is minted one where it is placed; one whose `id` is not a
 * card id, or is held by another card of the document, is refused.
 */
export interface CardInput {
    kind: string;
    id?: string;
    quill?: string;
    title?: Content | string;
    label?: string;
    ext?: Record<string, unknown>;
    seed?: Record<string, unknown>;
    payloadItems?: PayloadItem[];
    body?: Content | string;
}

/**
 * A write address: one navigation concept for the whole `Document` surface. An
 * absent `field` targets the card body; an absent `card` targets the document card.
 * A composable card is named by its `$id` (`card.id`) or by its index: `{}` is
 * the document-card body; `{ card: "c3xk7p" }` the body of the card holding that
 * id, wherever it sits; `{ card: 2 }` the body of the card at index 2;
 * `{ field: "intro" }` the document card's `intro` field; `{ card: "c3xk7p",
 * field: "intro" }` a card field. The field `title` is the card's title. An id
 * no card holds throws `edit::unknown_card_id`.
 *
 * The content writes (`apply`, `revise`, `replace`) take a
 * card by `$id` only, and throw on an index: a card moved or inserted between
 * a writer's read and its write shifts an index onto another card, and an
 * equal body there would pass the `base` check.
 *
 * On the `Addr`-taking verbs a **bare string** is shorthand for `{ field: name }`
 * (`doc.removeField("qty")`); a bare number is *not* an addr.
 *
 * `doc.pathFor(addr)` mints the address as its canonical `DocPath` string, the
 * anchor `Diagnostic.path` carries and `session.locate` / `session.fieldBoxes`
 * take. A card path is kind-qualified, so a hand-built one needs the card's
 * kind, and a wrong-kind path matches nothing silently.
 *
 * An `Addr` names a field, never a value inside one: every verb that takes one
 * would then carry an element axis it cannot answer. The one read that reaches
 * inside takes the path as its own argument, `reader.getContentAt(addr, path)`.
 */
export interface Addr {
    card?: string | number;
    field?: string;
}

/**
 * A card-only address, taken by the card-scoped verbs (`storeExt`, `getExt`, `commitFields`, …). An absent `card` targets the document card,
 * a string the card holding that `$id`, a number the card at that
 * index; a present `field` throws.
 */
export interface CardAddr {
    card?: string | number;
}

/**
 * What a `revise`'s writer read, its optional last argument: `baseHash`, the
 * hash the writer read (`writer.hashAt`). A value that hashes otherwise throws
 * `edit::stale_base`, its `args.current` the hash now, and leaves the value
 * unchanged. A key present with no value throws.
 */
export interface BaseOptions {
    baseHash?: string;
}

/**
 * What a `reviseDocument`'s writer read, its optional last argument:
 * `baseHash`, the document's hash the writer read (`writer.hash`). A document
 * that hashes otherwise throws `edit::stale_base`.
 */
export interface DocumentBaseOptions {
    baseHash?: string;
}

/**
 * The receipt of `writer.reviseDocument`. `droppedAnchors` names every
 * anchor the write did not keep, a table cell's included, as the selector
 * `reattach` takes, read off the stored document. `warnings` are the parse's, then each revised
 * content field's `parse::dropped_construct`, then the writer's `conform::*`.
 * A field that lands rather than revises, on an inserted card or over no stored
 * content, reports no drop. `from` names, for each composable card of the
 * revised document, the index of the stored card it revises, or `null` for an
 * inserted card; a stored card no entry names was removed, and only cards of
 * one kind pair.
 */
export interface DocumentRevised {
    droppedAnchors: AnchorContext[];
    warnings: Diagnostic[];
    from: (number | null)[];
}

/** What `toMarkdown` and `exportMarkdown` read: `annotated` spells each
 * anchor and each island markdown cannot hold for a revise to read back. */
export interface MarkdownOptions {
    annotated?: boolean;
}

export interface Document {
    /**
     * The markdown of the whole document, or with `addr` of the body or content
     * field there alone: a cold read, which drops every anchor and gives each
     * island the markdown that re-mints it. A re-parse lands a `Document` equal
     * to this one by value and by type but for content; `toStored` keeps both.
     * At an address an absent field reads as the empty content, and a
     * `codec: "plain"` field as its literal text. Throws on an out-of-range
     * card, a malformed field name, or a present field value that is not
     * content.
     */
    toMarkdown(addr?: Addr | string, opts?: { annotated?: false }): string;
    /**
     * The annotated read, what a revise reads back: the markdown with a tag at
     * each anchor and a token for each island it cannot spell, and every anchor
     * listed with its path. At an address, each anchor names that address.
     */
    toMarkdown(addr: Addr | string | undefined, opts: { annotated: true }): AnnotatedMarkdown;
}

/**
 * The annotated read `toMarkdown` returns: its markdown with a
 * `<qm-anchor ref="…"></qm-anchor>` at each prose anchor's start its line
 * can hold, and a `<qm-island ref="…"></qm-island>` token for each island
 * whose markdown does not read back, which every revise reads back; and every
 * anchor of every body and content field, spelled or not, a table cell's or
 * a note's listed unspelled. Each names the `path` of its body or field and
 * the text of the `line` its start sits on, island slots removed, or of its
 * cell.
 */
export interface AnnotatedMarkdown {
    markdown: string;
    anchors: DocumentAnchor[];
}

/**
 * What `exportMarkdown(content, { annotated: true })` answers: the
 * annotated markdown, and every anchor of the value with the text of the
 * `line` its start sits on, island slots removed, or of its cell.
 */
export interface AnnotatedExport {
    markdown: string;
    anchors: { id: string; line: string }[];
}

export interface DocumentAnchor {
    id: string;
    path: string;
    /** The `$id` of the card `path` names; absent on the document card. */
    cardId?: string;
    line: string;
}

/**
 * An anchor's context at its address (`anchorContexts`, `anchorContext`,
 * `reattach`): the text-quote selector a host stores beside a comment thread.
 * `path` is the body or content value's `DocPath` string. `quote` is the
 * anchored text as stored, an inline island its `U+FFFC` island character, a hard break
 * its `U+2028` and a block break its `\n`, empty for a point; `prefix` and `suffix` are up to 32 scalar values
 * of stored text on each side, cut at the value's edges or a cell's. `cardId` is the `$id`
 * of the card `path` names, absent on the document card: `reattach` finds the card
 * by it wherever the card now sits, and orphans the selector where no card of
 * the path's kind holds it.
 */
export interface AnchorContext {
    id: string;
    path: string;
    cardId?: string;
    quote: string;
    prefix: string;
    suffix: string;
}

/**
 * The receipt of `reattach`: each selector given, in order, either reattached
 * with its context as read after the write, or orphaned as given.
 */
export interface Reattached {
    reattached: AnchorContext[];
    orphaned: AnchorContext[];
}

/**
 * A markdown import (`importMarkdown`): the canonical `content`, and one
 * `parse::dropped_construct` warning per construct it dropped, with no `path`.
 */
export interface Imported {
    content: Content;
    warnings: Diagnostic[];
}

"#;

/// `Engine`: a backend registry and render dispatcher. Render build only:
/// the core build constructs and validates quills without it.
#[cfg(feature = "render")]
#[wasm_bindgen]
pub struct Engine {
    inner: quillmark::Engine,
}

#[wasm_bindgen]
pub struct Quill {
    inner: quillmark::Quill,
}

/// What a quill's directory holds that is not the quill: the reserved set
/// (`.git`, `target`, `node_modules` and `out` at the root, `.gitignore`
/// anywhere) and the gitignore patterns `quill.exclude` lists. From
/// [`Quill.excludeOf`](Quill::exclude_of).
#[wasm_bindgen]
pub struct QuillExclude {
    inner: quillmark_core::quill::QuillExclude,
}

#[wasm_bindgen]
impl QuillExclude {
    /// Whether `path`, relative to the quill root and `/`-separated, is left
    /// out of the quill. A path under a directory left out is left out.
    #[wasm_bindgen(js_name = excludes)]
    pub fn excludes(
        &self,
        path: &str,
        #[wasm_bindgen(js_name = isDirectory)] is_directory: bool,
    ) -> bool {
        self.inner.excludes(path, is_directory)
    }
}

/// Live render session: every read serves the current compile. `update(doc)`
/// recompiles a whole document in place, transactionally — on throw the reads
/// keep serving the last-good compile. Geometry is per-compile, so re-read it
/// after each committed `update`.
///
/// A zero-page document yields a valid session (`pageCount === 0`) whose
/// `paint(ctx, 0)` and `pageSize(0)` throw as any out-of-range page does; branch
/// on `pageCount === 0` rather than catching.
#[cfg(feature = "render")]
#[wasm_bindgen]
pub struct LiveSession {
    inner: quillmark_core::session::LiveSession,
    backend_id: String,
    /// Resolves a geometry region's plate-space per-kind ordinal to its
    /// `DocPath` absolute index. Refreshed on every committed `update`.
    card_kinds: Vec<Option<String>>,
}

#[cfg(feature = "render")]
fn card_kinds_of(doc: &quillmark_core::document::Document) -> Vec<Option<String>> {
    doc.cards()
        .iter()
        .map(|c| c.kind().map(String::from))
        .collect()
}

#[wasm_bindgen]
pub struct Document {
    inner: quillmark_core::document::Document,
    parse_warnings: Vec<quillmark_core::error::Diagnostic>,
}

#[cfg(feature = "render")]
#[wasm_bindgen(typescript_custom_section)]
const FONT_FACE_TS: &'static str = r#"
/** One face a session sets text in, with what an editor needs for an
 * `@font-face` rule: the family, the CSS weight and style, and the font file.
 * `index` is the face's place in `data` where the file is a collection. */
export interface FontFace {
    family: string;
    weight: number;
    style: "normal" | "italic" | "oblique";
    index: number;
    data: Uint8Array;
}
"#;

/// `bytes` copied once, straight into the buffer the font library keeps:
/// linear memory never shrinks, so a staging copy would stay its high-water
/// mark.
#[cfg(feature = "render")]
fn arc_of(bytes: &Uint8Array) -> std::sync::Arc<[u8]> {
    let mut out: std::sync::Arc<[u8]> = std::iter::repeat_n(0, bytes.length() as usize).collect();
    bytes.copy_to(std::sync::Arc::get_mut(&mut out).expect("a fresh buffer is unshared"));
    out
}

#[cfg(feature = "render")]
#[wasm_bindgen]
impl Engine {
    /// An engine whose sessions also set text in `fonts`, the host's font
    /// library: each a `.ttf`, `.otf`, `.ttc` or `.otc` file, parsed once
    /// here. A file in another format throws `engine::font_unsupported`, and
    /// one holding no readable face `engine::font_unreadable`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Uint8Array[] | undefined")] fonts: JsValue,
    ) -> Result<Engine, JsValue> {
        let fonts: Vec<std::sync::Arc<[u8]>> = if fonts.is_undefined() || fonts.is_null() {
            Vec::new()
        } else if Array::is_array(&fonts) {
            Array::from(&fonts)
                .iter()
                .map(|font| match font.dyn_into::<Uint8Array>() {
                    Ok(bytes) => Ok(arc_of(&bytes)),
                    Err(_) => {
                        Err(WasmError::from("fonts: every entry is a Uint8Array").to_js_value())
                    }
                })
                .collect::<Result<_, _>>()?
        } else {
            return Err(WasmError::from("fonts: expected an array of Uint8Array").to_js_value());
        };
        let inner = quillmark::Engine::with_fonts(fonts).map_err(js_err)?;
        Ok(Engine { inner })
    }

    /// The text faces a `font_family` mark may set in a session of `quill`:
    /// the host library's, in library order.
    #[wasm_bindgen(js_name = fontFaces, unchecked_return_type = "FontFace[]")]
    pub fn font_faces(&self, quill: &Quill) -> Result<JsValue, JsValue> {
        let faces = self.inner.font_faces(&quill.inner).map_err(js_err)?;
        let out = Array::new();
        // The faces of one collection share its bytes, which cross once.
        let mut file: Option<(*const u8, Uint8Array)> = None;
        for face in faces {
            let data = match &file {
                Some((at, array)) if *at == face.data.as_ptr() => array.clone(),
                _ => {
                    let array = Uint8Array::from(&face.data[..]);
                    file = Some((face.data.as_ptr(), array.clone()));
                    array
                }
            };
            let entry = js_sys::Object::new();
            let set = |key: &str, value: JsValue| js_sys::Reflect::set(&entry, &key.into(), &value);
            set("family", face.family.into())?;
            set("weight", face.weight.into())?;
            set("style", face.style.into())?;
            set("index", face.index.into())?;
            set("data", data.into())?;
            out.push(&entry);
        }
        Ok(out.into())
    }

    /// Open a live render session for `doc` against `quill`'s backend, on the
    /// render date `today` (`YYYY-MM-DD`, default the local date), drawing
    /// its images from `attachments`, the bytes under each key
    /// `quill.references(doc)` names. A key that is not an attachment key
    /// throws `image::invalid_key`.
    #[wasm_bindgen(js_name = open)]
    pub fn open(
        &self,
        quill: &Quill,
        doc: &Document,
        today: Option<String>,
        #[wasm_bindgen(
            unchecked_optional_param_type = "Map<string, Uint8Array> | Record<string, Uint8Array>"
        )]
        attachments: JsValue,
    ) -> Result<LiveSession, JsValue> {
        let today = render_date(today)?;
        let attachments = attachments_from_js(&attachments)?;
        let session = self
            .inner
            .open_with(&quill.inner, &doc.inner, today, attachments)
            .map_err(js_err)?;
        Ok(LiveSession {
            inner: session,
            backend_id: quill.inner.backend_id().to_string(),
            card_kinds: card_kinds_of(&doc.inner),
        })
    }

    /// Render `doc` against `quill` in one shot: `open` + `LiveSession.render`,
    /// with every `quill.validate` warning in `warnings`, a decline among the
    /// compile's and the rest ahead of them; the load's stay on `doc.warnings`.
    /// An unset `output_format` falls back to the backend's first supported
    /// format. `today` and `attachments` read as on `open`.
    #[wasm_bindgen(js_name = render)]
    pub fn render(
        &self,
        quill: &Quill,
        doc: &Document,
        opts: Option<Ts<RenderOptions>>,
        today: Option<String>,
        #[wasm_bindgen(
            unchecked_optional_param_type = "Map<string, Uint8Array> | Record<string, Uint8Array>"
        )]
        attachments: JsValue,
    ) -> Result<Ts<RenderResult>, JsValue> {
        let rust_opts = render_options_or_throw(
            opts,
            "the render date is the trailing argument: engine.render(quill, doc, options, today)",
        )?;
        let today = render_date(today)?;
        let attachments = attachments_from_js(&attachments)?;
        let result = self
            .inner
            .render_in(
                &quill.inner,
                &doc.inner,
                today,
                attachments,
                &rust_opts,
                Utf16,
            )
            .map_err(js_err)?;
        let kinds: Vec<Option<&str>> = doc.inner.cards().iter().map(|c| c.kind()).collect();
        render_result_to_ts(result, &kinds)
    }

    /// Check `quill` alone: its load warnings and backend files, then its
    /// empty document, blank form and example rendered in the backend's first
    /// format. Every diagnostic on the example is an error, a warning
    /// included. `today` reads as on `open`. The judgment every shell that
    /// checks a quill makes, the native CLI's `check` among them.
    #[wasm_bindgen(js_name = check)]
    pub fn check(&self, quill: &Quill, today: Option<String>) -> Result<Ts<QuillCheck>, JsValue> {
        let check = self.inner.check(&quill.inner, render_date(today)?);
        to_ts_or_throw(&QuillCheck {
            covered: check.covered.iter().map(|c| c.to_string()).collect(),
            diagnostics: diags(check.diagnostics),
        })
    }

    /// The output formats `quill`'s backend can emit; resolves the backend but
    /// compiles nothing. Throws `engine::backend_not_found` when no registered
    /// backend matches the quill's declared one.
    #[wasm_bindgen(js_name = supportedFormats, unchecked_return_type = "OutputFormat[]")]
    pub fn supported_formats(&self, quill: &Quill) -> Result<JsValue, JsValue> {
        let formats = self.inner.supported_formats(&quill.inner).map_err(js_err)?;
        let out: Vec<crate::types::OutputFormat> = formats.iter().map(|f| (*f).into()).collect();
        serialize_or_throw(&out, "supportedFormats")
    }
}

#[wasm_bindgen]
impl Quill {
    /// Build a quill from a file tree. Pure: the declared backend is resolved
    /// later, at render time. Accepts a `Map<string, Uint8Array>` or a plain
    /// object.
    #[wasm_bindgen(js_name = fromTree)]
    pub fn from_tree(
        #[wasm_bindgen(unchecked_param_type = "Map<string, Uint8Array>")] tree: JsValue,
    ) -> Result<Quill, JsValue> {
        let root = file_tree_from_js_tree(&tree)?;
        let quill = quillmark::Quill::from_tree(root)
            .map_err(|diags| WasmError { diagnostics: diags }.to_js_value())?;
        Ok(Quill { inner: quill })
    }

    /// What a directory whose `Quill.yaml` reads `quillYaml` holds that is not
    /// the quill, for a walk to skip before it reads a file. Lenient: a
    /// manifest that does not parse leaves the reserved set, and
    /// [`fromTree`](Self::from_tree) reports what is wrong with it.
    /// `fromTree` drops the same paths from any tree it is handed.
    #[wasm_bindgen(js_name = excludeOf)]
    pub fn exclude_of(#[wasm_bindgen(js_name = quillYaml)] quill_yaml: &str) -> QuillExclude {
        QuillExclude {
            inner: quillmark_core::quill::QuillExclude::of_manifest(quill_yaml),
        }
    }

    /// Flatten this quill back into its canonical file tree, the inverse of
    /// [`fromTree`](Self::from_tree). Keys are `"/"`-joined relative paths.
    ///
    /// This is how a quill crosses a WASM linear-memory boundary as data: a
    /// `Quill` built in one build cannot be passed to an engine in another, so
    /// the `@quillmark/wasm` runtime layer re-feeds this tree to the backend
    /// build's `Quill.fromTree` on demand.
    #[wasm_bindgen(js_name = toTree, unchecked_return_type = "Map<string, Uint8Array>")]
    pub fn to_tree(&self) -> JsValue {
        let map = js_sys::Map::new();
        for (path, contents) in self.inner.to_tree() {
            let bytes = Uint8Array::from(contents.as_slice());
            map.set(&JsValue::from_str(&path), &bytes);
        }
        map.into()
    }

    /// Read a `.quill` bundle, the zip archive holding one quill's file tree.
    /// Pure, as [`fromTree`](Self::from_tree) is. A bundle outside the format
    /// throws one `quill::bundle_*` diagnostic.
    #[wasm_bindgen(js_name = fromBundle)]
    pub fn from_bundle(bytes: &[u8]) -> Result<Quill, JsValue> {
        let quill = quillmark::Quill::from_bundle(bytes)
            .map_err(|diags| WasmError { diagnostics: diags }.to_js_value())?;
        Ok(Quill { inner: quill })
    }

    /// This quill's file tree as a `.quill` bundle, the bytes
    /// [`fromBundle`](Self::from_bundle) reads.
    #[wasm_bindgen(js_name = toBundle)]
    pub fn to_bundle(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .to_bundle()
            .map_err(|diags| WasmError { diagnostics: diags }.to_js_value())
    }

    /// The *declared* backend identifier (e.g. `"typst"`): intent, not a
    /// resolved capability. Capability is read from the engine.
    #[wasm_bindgen(getter, js_name = backendId)]
    pub fn backend_id(&self) -> String {
        self.inner.backend_id().to_string()
    }

    /// The advisory diagnostics of the load that produced this quill: what is
    /// wrong with it short of refusing it. A quill that loads clean answers
    /// `[]`.
    #[wasm_bindgen(getter, js_name = warnings, unchecked_return_type = "Diagnostic[]")]
    pub fn warnings(&self) -> Result<JsValue, JsValue> {
        serialize_or_throw(&diags(self.inner.warnings().iter().cloned()), "warnings")
    }

    /// JSON Schema (draft 2020-12) of the quill's authoring document: the
    /// shape `fromAuthoring` takes and `toAuthoring` returns, every content
    /// leaf a Markdown or literal string, each card kind under `$defs`
    /// selected by `kind`.
    #[wasm_bindgen(getter, js_name = authoringSchema, unchecked_return_type = "Record<string, unknown>")]
    pub fn authoring_schema(&self) -> Result<JsValue, JsValue> {
        serialize_or_throw(&self.inner.config().authoring_schema(), "authoringSchema")
    }

    /// `doc` as an authoring document: every field in the values form (each
    /// content leaf its codec's text), every title and body as Markdown, each
    /// card `{kind, title, fields, body}`, a title under `fields` where the kind
    /// declares a field of that name. Sparse: an absent or `null` field stays absent. A
    /// content leaf that decodes under neither encoding exports as stored.
    #[wasm_bindgen(js_name = toAuthoring, unchecked_return_type = "AuthoringDocument")]
    pub fn to_authoring(&self, doc: &Document) -> Result<JsValue, JsValue> {
        serialize_or_throw(&self.inner.to_authoring(&doc.inner), "toAuthoring")
    }

    /// A document from an authoring document, conformed against this quill:
    /// the JSON twin of `parse`. A `null` is absent; the document carries this
    /// quill's `$quill`. A value the schema refuses lands with a `conform::*`
    /// warning on `doc.warnings`, and `validate` reports the rest at document
    /// paths. Throws, with every error found, on a value that is not the
    /// authoring document's shape (`authoring::invalid_shape`) or a name or
    /// kind no card can store (`edit::*`).
    #[wasm_bindgen(js_name = fromAuthoring)]
    pub fn from_authoring(
        &self,
        #[wasm_bindgen(unchecked_param_type = "AuthoringDocument")] value: JsValue,
    ) -> Result<Document, JsValue> {
        let value = js_value_to_json(value, "fromAuthoring")?;
        let parsed = self.inner.from_authoring(&value).map_err(js_err)?;
        Ok(Document {
            inner: parsed.document,
            parse_warnings: parsed.warnings,
        })
    }

    /// Document schema for the quill: the user-fillable fields plus their `ui`
    /// hints. Key order in `fields`/`properties` is declaration order, the
    /// ordering contract.
    #[wasm_bindgen(getter, js_name = schema, unchecked_return_type = "QuillSchema")]
    pub fn schema(&self) -> Result<JsValue, JsValue> {
        let value = self.inner.config().schema();
        serialize_or_throw(&value, "schema")
    }

    /// Identity snapshot of the `quill:` section of `Quill.yaml`. Pure config:
    /// output formats are a resolved-backend capability read from
    /// `Engine.supportedFormats`, not part of this.
    #[wasm_bindgen(getter, js_name = metadata, unchecked_return_type = "QuillMetadata")]
    pub fn metadata(&self) -> Result<JsValue, JsValue> {
        let config = self.inner.config();

        let mut value = serde_json::json!({
            "name": config.name,
            "version": config.version,
            "backend": config.backend,
            "author": config.author,
            "description": config.description,
        });
        if let Some(license) = &config.license {
            value["license"] = license.as_str().into();
        }
        if let Some(homepage) = &config.homepage {
            value["homepage"] = homepage.as_str().into();
        }

        serialize_or_throw(&value, "metadata")
    }

    /// Validate `doc` against this quill's schema, returning every diagnostic:
    /// an error blocks a render, a warning does not. Returns the schema's
    /// `validation::*`, a markdown string's `parse::dropped_construct` and the
    /// backend's `backend::declined_construct`.
    #[wasm_bindgen(js_name = validate, unchecked_return_type = "Diagnostic[]")]
    pub fn validate(&self, doc: &Document) -> Result<JsValue, JsValue> {
        let diags = self.inner.validate(&doc.inner);
        serialize_or_throw(&diags, "validate")
    }

    /// Every attachment key `doc` names, each once, in document order: what a
    /// host fetches and passes to `engine.open` or `session.attach`. A
    /// default naming an image counts; a document that does not compile names
    /// none.
    #[wasm_bindgen(js_name = references)]
    pub fn references(&self, doc: &Document) -> Vec<String> {
        self.inner.references(&doc.inner)
    }

    /// Parse `markdown` and conform it against this quill: the primary ingestion
    /// path, and the bound twin of the schema-free `Document.parse`. The
    /// returned document is in its stored form (a content field as a
    /// content object, a `text` field's under `codec: "plain"`), so `getStored`
    /// answers by the field's declared codec, not by how the document was built.
    ///
    /// Parse warnings and the `conform::*` diagnostics both land on
    /// `doc.warnings`. Throws on a parse failure, or when `markdown` declares a
    /// `$quill` this quill does not answer to. To open a document whose `$quill`
    /// is stale, use `Document.parse`, `setQuillRef`, then `quill.conform`.
    #[wasm_bindgen(js_name = parse)]
    pub fn parse(&self, markdown: &str) -> Result<Document, JsValue> {
        let parsed = self
            .inner
            .parse(markdown)
            .map_err(|e| js_err(e.to_diagnostics()))?;
        Ok(Document {
            inner: parsed.document,
            parse_warnings: parsed.warnings,
        })
    }

    /// Land `doc`'s declared content fields in their stored form **in
    /// place**, returning the `conform::*` diagnostics for values that would not
    /// commit. The read-repair verb for a document that arrived through the
    /// transport input path (`Document.parse`, `fromStored`, a stored row).
    ///
    /// It also writes the title a row stored before 0.155 never set, where the
    /// quill has a `default:` for it. The row cannot be told apart once it is
    /// stored again, so conform it before `toStored`.
    ///
    /// Idempotent: an equal value is not rewritten, so YAML comments and stored
    /// bytes survive. A value the strict write refuses stays as authored with a
    /// diagnostic. Throws when `doc` declares a different `$quill`, before any
    /// mutation.
    #[wasm_bindgen(js_name = conform, unchecked_return_type = "Diagnostic[]")]
    pub fn conform(&self, doc: &mut Document) -> Result<JsValue, JsValue> {
        let diags = self
            .inner
            .conform(&mut doc.inner)
            .map_err(WasmError::from)
            .map_err(|e| e.to_js_value())?;
        serialize_or_throw(&diags, "conform")
    }

    /// What a backend reads of `doc` on `today`, as JSON: every declared
    /// field blank-filled, a `text` or `richtext` value as a content object and
    /// a date as its string. An undeclared key and a card of an undeclared kind
    /// are absent; `validate` warns of each. Throws what a render's compile
    /// throws on an invalid document. `today` reads as on `Engine.open`.
    #[wasm_bindgen(js_name = compileData, unchecked_return_type = "Record<string, unknown>")]
    pub fn compile_data(&self, doc: &Document, today: Option<String>) -> Result<JsValue, JsValue> {
        let data = self
            .inner
            .compile_data(&doc.inner, render_date(today)?)
            .map_err(js_err)?;
        serialize_or_throw(&data, "compileData")
    }

    /// The resolved-value view of `doc`: the ABI under `reader.resolve()`. For
    /// every declared field, the value the render projection would use and the
    /// `FieldSource` it came from (`"authored" | "default" | "blank"`). The
    /// card body is a `body` sibling on its card, never a row in `fields`, and
    /// `null` when the kind enables no body. Value and provenance only;
    /// diagnostics stay `validate`'s. `today` reads as on `Engine.open`.
    #[wasm_bindgen(js_name = _resolve, skip_typescript, unchecked_return_type = "Resolved")]
    pub fn resolve(&self, doc: &Document, today: Option<String>) -> Result<JsValue, JsValue> {
        let states = self.inner.resolve(&doc.inner, render_date(today)?);
        serialize_or_throw(&states, "resolve")
    }

    /// The empty document: a document card carrying this quill's `$quill` and
    /// the kind `document`, no field committed, no composable card, no body. The
    /// type-minimal valid input, and the document a plate is bound to render
    /// (the plate contract). `new Document(ref)` is the same document
    /// reached by spelling the reference.
    #[wasm_bindgen(js_name = emptyDocument)]
    pub fn empty_document(&self) -> Document {
        Document {
            inner: self.inner.empty_document(),
            parse_warnings: Vec::new(),
        }
    }

    /// The quill's example document, `undefined` when no field or body declares
    /// an example: the seeded document with every declared `example` committed
    /// as its cell's value and each kind's `body.example` as its body. A
    /// filled-in page whose values are made up to show the quill in use, never
    /// kept.
    #[wasm_bindgen(js_name = exampleDocument)]
    pub fn example_document(&self) -> Option<Document> {
        self.inner.example_document().map(|inner| Document {
            inner,
            parse_warnings: Vec::new(),
        })
    }

    /// Seed a starter `Document` from the schema: the document card plus one instance
    /// of each composable card kind, each carrying its kind's `seed` and every
    /// other field absent (interpolated at render as `default:`, else the
    /// field's blank).
    #[wasm_bindgen(js_name = seedDocument)]
    pub fn seed_document(&self) -> Document {
        Document {
            inner: self.inner.seed_document(),
            parse_warnings: Vec::new(),
        }
    }

    /// Seed a starter composable `Card` of the given kind (carries its kind),
    /// committing an optional per-kind seed `overlay`'s fields, `$title` and
    /// `$body` in place of the kind's own `seed`, else that seed's. The title
    /// is read under `$title` alone; a `title` key names a field. `undefined`
    /// when `cardKind` is not declared in this quill's schema.
    ///
    /// Pass `document.seedOverlay(cardKind)` as `overlay` so a card added to a
    /// template-derived document inherits its curated starting values; omit it
    /// for a card carrying the kind's seed alone.
    ///
    /// A card of a kind that prints a title starts with one: the seed's
    /// `$title`, else the kind's label. A `$title` of `""` starts it untitled.
    #[wasm_bindgen(js_name = seedCard, unchecked_return_type = "Card | undefined")]
    pub fn seed_card(
        &self,
        card_kind: &str,
        #[wasm_bindgen(unchecked_param_type = "Record<string, unknown> | undefined")]
        overlay: JsValue,
    ) -> Result<JsValue, JsValue> {
        let overlay = if overlay.is_undefined() || overlay.is_null() {
            None
        } else {
            let json = js_value_to_json(overlay, "seedCard")?;
            quillmark_core::document::SeedOverlay::from_json(&json)
        };
        match self.inner.seed_card(card_kind, overlay.as_ref()) {
            Some(core_card) => card_to_js(&core_card),
            None => Ok(JsValue::UNDEFINED),
        }
    }
}

#[wasm_bindgen]
impl Document {
    /// A blank document: a document card carrying only `$quill`, an empty body, and
    /// no composable cards. Absent fields resolve at render time (`default`, else
    /// the field's blank), so nothing the caller did not set reaches the output.
    /// For one instance of every card kind use `Quill.seedDocument()`. Throws on
    /// an invalid quill reference.
    #[wasm_bindgen(constructor)]
    pub fn new(quill_ref: &str) -> Result<Document, JsValue> {
        let qr: quillmark_core::version::QuillReference = quill_ref
            .parse()
            .map_err(|e: String| invalid_quill_reference("Document", quill_ref, &e))?;
        Ok(Document {
            inner: quillmark_core::document::Document::new(qr),
            parse_warnings: Vec::new(),
        })
    }

    /// Parse a whole document's markdown, quill-free: the document-level
    /// import, its content read cold, no anchor in it. `quill.parse` is the
    /// same parse conformed to a quill; a revise is the import that keeps
    /// anchors. Throws on parse errors.
    #[wasm_bindgen(js_name = parse)]
    pub fn parse(markdown: &str) -> Result<Document, JsValue> {
        let output = quillmark_core::document::Document::parse(markdown)
            .map_err(WasmError::from)
            .map_err(|e| e.to_js_value())?;

        Ok(Document {
            inner: output.document,
            parse_warnings: output.warnings,
        })
    }

    /// Reconstruct a `Document` from a versioned storage DTO string produced by
    /// [`toStored`](Document::to_stored). Its `warnings` hold a
    /// `content::noncanonical_read` at each body or field whose content value
    /// the read rewrote to its canonical form, which storing the document
    /// again writes. Throws if `json` is not a valid storage DTO (malformed
    /// JSON, unknown `schema`, missing fields, or unparseable quill reference).
    #[wasm_bindgen(js_name = fromStored)]
    pub fn from_stored(json: &str) -> Result<Document, JsValue> {
        let parsed = quillmark_core::document::Document::from_stored(json).map_err(|e| {
            WasmError::from(format!("fromStored: invalid storage DTO: {e}")).to_js_value()
        })?;
        Ok(Document {
            inner: parsed.document,
            parse_warnings: parsed.warnings,
        })
    }

    /// Read the storage version tag from a raw storage DTO string without a full
    /// parse, or `undefined`. A tag this build does not read, newer or retired,
    /// comes back as-is, which tells a version mismatch from a corrupt payload
    /// when `fromStored` throws. This is the storage version, not a field schema, though the JSON
    /// key is spelled `"schema"`: that is the DTO's serde tag.
    #[wasm_bindgen(js_name = storageVersionOf)]
    pub fn storage_version_of(json: &str) -> Option<String> {
        quillmark_core::document::peek_storage_version(json)
    }

    /// The newest storage version this build writes via
    /// [`toStored`](Document::to_stored). The tag advances only when the wire
    /// format changes, not on every release.
    #[wasm_bindgen(js_name = currentStorageVersion)]
    pub fn current_storage_version() -> String {
        quillmark_core::document::STORAGE_V0_157_0.to_string()
    }

    /// The canonical `$quill` reference grammar as author-facing text: the same
    /// text the `parse::invalid_quill_reference` hint carries. Drive validation
    /// messages from this instead of re-stating the rule.
    #[wasm_bindgen(js_name = quillRefHint)]
    pub fn quill_ref_hint() -> String {
        quillmark_core::version::quill_ref_hint().to_string()
    }

    /// The one markdown export: the document, or with `addr` the value
    /// there, cold or annotated (`MarkdownOptions`). Typed by the `Document`
    /// interface's overloads.
    #[wasm_bindgen(js_name = toMarkdown, skip_typescript)]
    pub fn to_markdown(&self, addr: JsValue, opts: JsValue) -> Result<JsValue, JsValue> {
        let annotated = markdown_options(&opts, "toMarkdown")?;
        if addr.is_undefined() || addr.is_null() {
            if !annotated {
                return Ok(JsValue::from_str(&self.inner.to_markdown()));
            }
            let read = self.inner.to_markdown_annotated();
            let js = AnnotatedMarkdownJs {
                markdown: read.markdown,
                anchors: read.anchors.into_iter().map(Into::into).collect(),
            };
            return serialize_or_throw(&js, "toMarkdown");
        }
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let card = self.addr_card_ref(&addr)?;
        let base = self.addr_base(&addr);
        let target = quillmark_core::document::Target::from(addr.field.as_deref());
        let content = card.read(target).map_err(|e| edit_error_to_js(&e, &base))?;
        if !annotated {
            return Ok(JsValue::from_str(&quillmark_content::markdown::to_text(
                &content,
            )));
        }
        let read = quillmark_content::markdown::to_text_annotated(&content);
        let path = match &addr.field {
            None => base.body(),
            Some(field) => base.field(field),
        };
        let card_id = card.id().map(str::to_string);
        let js = AnnotatedMarkdownJs {
            markdown: read.markdown,
            anchors: read
                .anchors
                .into_iter()
                .map(|a| DocumentAnchorJs {
                    id: a.id,
                    path: path.to_string(),
                    card_id: card_id.clone(),
                    line: a.line,
                })
                .collect(),
        };
        serialize_or_throw(&js, "toMarkdown")
    }

    /// With no `addr`, the hash of the document's stored form, the quill-free
    /// twin of `writer.hash()`: equal documents hash alike, whatever order a
    /// store kept their keys in. With one, the hash of the `Content` at
    /// `addr`, the `base` a write to it names. Throws as `read`.
    #[wasm_bindgen(js_name = hash)]
    pub fn hash(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<String, JsValue> {
        if addr.is_undefined() {
            return Ok(self.inner.hash());
        }
        self.hash_at(addr)
    }

    /// The hash of the body or richtext field at `addr`, the `baseHash` a
    /// revise at `addr` checks: the hash of its content, an absent field the
    /// empty content. An absent `addr.field` reads the body, an absent
    /// `addr.card` the document card. Richtext only; the
    /// typed `writer.hashAt` reads a field of any type through its schema.
    /// Throws on an out-of-range card, a malformed field name, or a present
    /// non-content field value.
    #[wasm_bindgen(js_name = hashAt)]
    pub fn hash_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<String, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        self.addr_card_ref(&addr)?
            .hash_of(quillmark_core::document::Target::from(
                addr.field.as_deref(),
            ))
            .map_err(|e| edit_error_to_js(&e, &self.addr_base(&addr)))
    }

    /// Every anchor of every body and content value with its context, a table
    /// cell's or a note's included, in the order the annotated `toMarkdown` lists
    /// anchors: the selector a host stores beside a comment thread and hands
    /// back to `reattach`.
    #[wasm_bindgen(js_name = anchorContexts, unchecked_return_type = "AnchorContext[]")]
    pub fn anchor_contexts(&self) -> Result<JsValue, JsValue> {
        let js: Vec<AnchorContextJs> = self
            .inner
            .anchor_contexts()
            .into_iter()
            .map(Into::into)
            .collect();
        serialize_or_throw(&js, "anchorContexts")
    }

    /// The context of the anchor `id`, or `undefined` where no body or
    /// content value holds one.
    #[wasm_bindgen(js_name = anchorContext, unchecked_return_type = "AnchorContext | undefined")]
    pub fn anchor_context(&self, id: &str) -> Result<JsValue, JsValue> {
        match self.inner.anchor_context(id) {
            Some(selector) => serialize_or_throw(&AnchorContextJs::from(selector), "anchorContext"),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Re-add anchors a write dropped, each at the `path` its selector names,
    /// where its `quote` is found exactly once with its context agreeing: four
    /// scalar values of quote or more, or a table's island character alone, eight of
    /// context on each side or the whole context where the value's edge cut
    /// it, and an empty quote a point where the two meet. Never a nearest match. Returns the `Reattached`
    /// receipt.
    ///
    /// A path naming no body or content value orphans its selector, and
    /// nothing remaps a card index. An id live anywhere in the document, a
    /// table cell's included, is answered as reattached and not written. Each
    /// id is answered once, by its first selector. `changes` maps a path to the
    /// `applied` of the write that dropped its anchors, and a match there must
    /// overlap text that write inserted.
    ///
    /// Throws on a selector or change that is not one, or a `path` that does
    /// not parse.
    #[wasm_bindgen(js_name = reattach, unchecked_return_type = "Reattached")]
    pub fn reattach(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "AnchorContext[]")] selectors: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "Record<string, Change>")] changes: JsValue,
    ) -> Result<JsValue, JsValue> {
        let invalid = |e: String| WasmError::from(format!("reattach: {e}")).to_js_value();
        let parse_path = |path: &str| {
            path.parse::<quillmark_core::path::DocPath>()
                .map_err(|e| invalid(format!("invalid path {path:?}: {e}")))
        };
        let selectors: Vec<AnchorContextJs> =
            serde_json::from_value(js_value_to_json(selectors, "reattach")?)
                .map_err(|e| invalid(format!("selectors must be AnchorContext[]: {e}")))?;
        let selectors = selectors
            .into_iter()
            .map(|s| {
                let path = parse_path(&s.path)?;
                Ok(quillmark_core::document::AnchorSelector::new(
                    s.id, path, s.quote, s.prefix, s.suffix,
                )
                .with_card_id(s.card_id))
            })
            .collect::<Result<Vec<_>, JsValue>>()?;
        let mut by_path = std::collections::HashMap::new();
        if !changes.is_undefined() && !changes.is_null() {
            let changes = match js_value_to_json(changes, "reattach")? {
                serde_json::Value::Object(changes) => changes,
                _ => return Err(invalid("changes must be a Record<string, Change>".into())),
            };
            for (path, change) in changes {
                let change = quillmark_content::change::Change::from_value(&change)
                    .map_err(|e| invalid(format!("changes[{path:?}] is not a Change: {e}")))?;
                by_path.insert(parse_path(&path)?, change);
            }
        }
        let out = self
            .inner
            .reattach_in(&selectors, &by_path, quillmark_content::units::Utf16);
        let js = ReattachedJs {
            reattached: out.reattached.into_iter().map(Into::into).collect(),
            orphaned: out.orphaned.into_iter().map(Into::into).collect(),
        };
        serialize_or_throw(&js, "reattach")
    }

    /// Serialize this document to a versioned storage DTO string. Prefer it over
    /// `toMarkdown` for persistence: the wire format is frozen per `schema`
    /// version and the output is byte-deterministic within one, so equal
    /// documents hash equal. Parse-time `warnings` are excluded.
    #[wasm_bindgen(js_name = toStored)]
    pub fn to_stored(&self) -> String {
        // Infallible: derived `Serialize` into a `String` buffer, no `io::Write`.
        serde_json::to_string(&self.inner).expect("Document serialization is infallible")
    }

    /// [`toStored`](Document::to_stored) for the render build's memory, which a
    /// stored row alone would reach without the titles an older row is owed.
    #[wasm_bindgen(js_name = _toCrossing, skip_typescript)]
    pub fn to_crossing(&self) -> String {
        let owed = self.inner.owed_titles();
        format!("{}\n{}", serde_json::json!(owed), self.to_stored())
    }

    #[wasm_bindgen(js_name = _fromCrossing, skip_typescript)]
    pub fn from_crossing(crossing: &str) -> Result<Document, JsValue> {
        let malformed = || WasmError::from("not a document crossing".to_string()).to_js_value();
        let (owed, stored) = crossing.split_once('\n').ok_or_else(malformed)?;
        let owed: Vec<usize> = serde_json::from_str(owed).map_err(|_| malformed())?;
        let mut doc = Document::from_stored(stored)?;
        doc.inner.owe_titles(&owed);
        Ok(doc)
    }

    #[wasm_bindgen(js_name = clone)]
    pub fn clone_doc(&self) -> Document {
        Document {
            inner: self.inner.clone(),
            parse_warnings: self.parse_warnings.clone(),
        }
    }

    #[wasm_bindgen(getter, js_name = quillRef)]
    pub fn quill_ref(&self) -> String {
        self.inner.quill_reference().to_string()
    }

    /// The works the document cites, as BibTeX source: `$bibliography` in its
    /// markdown. `undefined` where it has none.
    #[wasm_bindgen(getter, js_name = bibliography)]
    pub fn bibliography(&self) -> Option<String> {
        self.inner.bibliography().map(str::to_string)
    }

    /// The hash of the bibliography, the `baseHash` `setBibliography` checks.
    #[wasm_bindgen(js_name = bibliographyHash)]
    pub fn bibliography_hash(&self) -> String {
        self.inner.bibliography_hash()
    }

    /// The document card. Allocates and serializes on each call.
    #[wasm_bindgen(getter, js_name = documentCard, unchecked_return_type = "Card")]
    pub fn document_card(&self) -> Result<JsValue, JsValue> {
        card_to_js(self.inner.document_card())
    }

    #[wasm_bindgen(getter, js_name = cards, unchecked_return_type = "Card[]")]
    pub fn cards(&self) -> Result<JsValue, JsValue> {
        let cards: Vec<quillmark_core::document::CardWire> =
            self.inner.cards().iter().map(Into::into).collect();
        serialize_or_throw(&cards, "cards")
    }

    /// Read the **verbatim stored value** at `addr`: a field's raw payload value,
    /// or the body content when `addr.field` is absent. A bare string is `Addr`
    /// shorthand for `{ field }`. Needs no schema: the read echo of the verbatim
    /// `store*` write, distinct from the interpreted
    /// [`reader.get`](Self::reader_get). Reads are total over the field axis — an
    /// absent field is `undefined` — and only an out-of-range `addr.card` throws
    /// `edit::index_out_of_range`.
    ///
    /// A content field in its stored form holds the canonical content object, a `text`
    /// field's spelling `codec: "plain"`. A document from the bound input path (`quill.parse` / `quill.conform`)
    /// is in its stored form; one from the transport input path may stay as authored until it is
    /// conformed, and this read reports what is there. For the `Content` either
    /// way use `reader.getContent`.
    ///
    /// The body arm is typed `Content`; a field arm echoes the stored bytes
    /// unread, which is the contract and why it is `unknown`. An integer past
    /// 2^53 reads as a `bigint`, on which `JSON.stringify` throws.
    #[wasm_bindgen(js_name = getStored, unchecked_return_type = "unknown")]
    pub fn get_stored(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let card = self.addr_card_ref(&addr)?;
        match &addr.field {
            None => content::content_out(card.body(), "getStored"),
            Some(field) => match card.payload().get(field) {
                Some(v) => {
                    let mut v = v.as_json().clone();
                    content::payload_out(&mut v);
                    serialize_or_throw(&v, "getStored")
                }
                None => Ok(JsValue::UNDEFINED),
            },
        }
    }

    /// Interpreted read at `addr`, resolving the field's declared `type` from
    /// `quill`: the stable ABI under the runtime `reader.get`. The schema-plane
    /// twin of [`getStored`](Self::get_stored) — a `richtext` field returns its
    /// markdown projection, every other declared type its canonical value
    /// verbatim.
    ///
    /// A bare string is `Addr` shorthand for `{ field }`; `{ card, field }`
    /// targets a composable card. An **absent** field returns `undefined`, and an
    /// absent `addr.field` reads the body markdown. An undeclared name throws
    /// `edit::unknown_field` (the authority `Document.toMarkdown` lacks), a `richtext`
    /// value that does not decode throws `edit::field_decode`, and an
    /// out-of-range `addr.card` throws.
    ///
    /// The `quill` handle is passed per call because a `Document` carries only a
    /// `$quill` reference, not the resolved schema.
    #[wasm_bindgen(js_name = _readerGet, skip_typescript, unchecked_return_type = "unknown")]
    pub fn reader_get(
        &self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let base = self.addr_base(&addr);
        let reader = quill.inner.reader(&self.inner);
        let target = quillmark_core::document::Target::from(addr.field.as_deref());
        let read = reader
            .at(addr.card)
            .and_then(|r| r.get(target))
            .map_err(|e| edit_error_to_js(&e, &base))?;
        match read {
            None => Ok(JsValue::UNDEFINED),
            Some(v) => serialize_or_throw(v.as_json(), "reader.get"),
        }
    }

    /// Interpreted **`Content`** read at `addr`: the stable ABI under the runtime
    /// `reader.getContent`. Where [`reader.get`](Self::reader_get) projects, this
    /// decodes the stored value through the codec the field's declared type names
    /// and returns canonical `Content`. Total over the storage form: a committed
    /// field and a parsed one both read back as a `Content`, so a content editor
    /// stops branching on how the document was built.
    ///
    /// A bare string is `Addr` shorthand for `{ field }`. An **absent** field
    /// returns `undefined`, and an absent `addr.field` reads the body `Content`.
    /// Throws `edit::unknown_field` for an undeclared name,
    /// `edit::field_not_content` for a declared type that is not a content leaf
    /// (`array<richtext>` carries content and still has no one `Content`),
    /// `edit::field_decode` for a value that decodes under neither encoding, and
    /// `edit::index_out_of_range` for a bad `addr.card`.
    #[wasm_bindgen(js_name = _readerGetContent, skip_typescript, unchecked_return_type = "Content | undefined")]
    pub fn reader_get_content(
        &self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let base = self.addr_base(&addr);
        match &addr.field {
            None => content::content_out(self.addr_card_ref(&addr)?.body(), "reader.getContent"),
            Some(field) => {
                let reader = quill.inner.reader(&self.inner);
                let read = reader
                    .at(addr.card)
                    .and_then(|r| r.get_content(field))
                    .map_err(|e| edit_error_to_js(&e, &base))?;
                match read {
                    None => Ok(JsValue::UNDEFINED),
                    Some(content) => content::content_out(&content, "reader.getContent"),
                }
            }
        }
    }

    /// Interpreted **`Content`** read of a value nested inside the composite
    /// field at `addr`: the stable ABI under the runtime `reader.getContentAt`,
    /// and [`reader.getContent`](Self::reader_get_content) with the path spelled
    /// out. `path` is a `PathStep[]` from the field to the leaf — `[0]` an
    /// element of an `array<richtext>`, `["motto"]` an `object`'s content
    /// property, `[1, "notes"]` a leaf under both, `["controlled_by"]` a
    /// variant's cell.
    ///
    /// The codec is the leaf's declared type's, so the caller stops deciding
    /// what an element's stored bytes mean. Total over the storage form, as the
    /// whole-field read is. What it answers is a legal write input: the anchors
    /// and island ids the values form cannot carry ride back through
    /// `writer.set` of the whole field.
    ///
    /// `undefined` when the field is absent **and when `path` names nothing in
    /// the stored value**: a repeater's row index goes stale between derive and
    /// read, and absence there is a read, not a fault. Throws
    /// `edit::unknown_field` for an undeclared name at any depth,
    /// `edit::field_not_content` when `path` resolves to no content leaf,
    /// `edit::field_decode` for a value that decodes under neither encoding
    /// (anchored at the addressed path), and `edit::index_out_of_range` for a
    /// bad `addr.card`. A body address throws: a body has no nested content
    /// address.
    #[wasm_bindgen(js_name = _readerGetContentAt, skip_typescript, unchecked_return_type = "Content | undefined")]
    pub fn reader_get_content_at(
        &self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
        #[wasm_bindgen(unchecked_param_type = "PathStep[]")] path: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let field = addr.require_field("reader.getContentAt")?.to_string();
        let at = path_from_js(&path, "reader.getContentAt")?;
        let base = self.addr_base(&addr);
        let reader = quill.inner.reader(&self.inner);
        let read = reader
            .at(addr.card)
            .and_then(|r| r.get_content_at(&field, &at))
            .map_err(|e| edit_error_to_js(&e, &base))?;
        match read {
            None => Ok(JsValue::UNDEFINED),
            Some(content) => content::content_out(&content, "reader.getContentAt"),
        }
    }

    /// The whole `$ext` map at `addr` (a card address, absent `card` = document card), or
    /// `undefined` when the card carries none: the `$ext` read that avoids
    /// serializing the whole card. Throws on a present `field` or an
    /// out-of-range card.
    #[wasm_bindgen(js_name = getExt, unchecked_return_type = "Record<string, unknown> | undefined")]
    pub fn get_ext(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "CardAddr")] addr: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js(&addr, &self.inner)?;
        addr.require_card_only("getExt")?;
        match self.addr_card_ref(&addr)?.ext() {
            Some(map) => serialize_or_throw(map, "getExt"),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Number of composable cards, excluding the document card.
    #[wasm_bindgen(getter, js_name = cardCount)]
    pub fn card_count(&self) -> usize {
        self.inner.cards().len()
    }

    /// A single composable card, by index or by `$id`, so reading one need not
    /// materialize every card via [`cards`](Self::cards). An index past the
    /// last throws `edit::index_out_of_range`, an id no card holds
    /// `edit::unknown_card_id`, and anything else `runtime::not_an_index`.
    #[wasm_bindgen(js_name = card, unchecked_return_type = "Card")]
    pub fn card(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] card: JsValue,
    ) -> Result<JsValue, JsValue> {
        card_to_js(self.card_or_throw(card_index(&card, &self.inner, "card")?)?)
    }

    /// The `$id` of the composable card at `index`, without serializing the
    /// card. An out-of-range `index` throws `edit::index_out_of_range`.
    #[wasm_bindgen(js_name = cardId)]
    pub fn card_id(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] index: JsValue,
    ) -> Result<String, JsValue> {
        Ok(self
            .card_or_throw(position(&index, "cardId")?)?
            .id()
            .expect("a placed composable card holds an $id")
            .to_string())
    }

    /// The document card's `$seed[kind]` overlay object, or `undefined`. Feeds
    /// `quill.seedCard(kind, overlay)` without serializing the whole document card,
    /// and keeps `seedCard` pure: the quill never reads the document.
    #[wasm_bindgen(js_name = seedOverlay, unchecked_return_type = "Record<string, unknown> | undefined")]
    pub fn seed_overlay(&self, kind: &str) -> Result<JsValue, JsValue> {
        match self
            .inner
            .document_card()
            .seed()
            .and_then(|seed| seed.get(kind))
        {
            Some(overlay) => serialize_or_throw(overlay, "seedOverlay"),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// `addr`'s canonical `DocPath` string, the anchor `Diagnostic.path` carries:
    /// `pathFor()` is `document.body`, `pathFor("intro")` `document.intro`,
    /// `pathFor({card: 2})` `cards.<kind>[2].body`.
    ///
    /// The kind is the card's stored kind verbatim, not `validate`'s
    /// declared-kind filter, since a `Document` holds a `$quill` reference and no
    /// schema. That is the one edge where this path and a `validate` diagnostic
    /// path differ for the same card.
    ///
    /// **Total on the index axis**, unlike the `Addr` reads, which throw there:
    /// an out-of-range `{card: 7, field: "from"}` renders `cards[7].from`, which
    /// parses back and resolves to nothing rather than mis-targeting. Only a
    /// malformed address throws, or a card id no card holds.
    #[wasm_bindgen(js_name = pathFor)]
    pub fn path_for(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<String, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let base = self.addr_base(&addr);
        Ok(match &addr.field {
            Some(field) => base.field(field),
            None => base.body(),
        }
        .to_string())
    }

    /// The composable card's own path, `cards.<kind>[index]`: the root
    /// [`pathFor`](Self::path_for) extends, for anchoring the card rather than
    /// one of its fields. The card is named by index or by `$id`. Total on the
    /// index axis; out of range renders `cards[index]`.
    #[wasm_bindgen(js_name = cardPath)]
    pub fn card_path(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] card: JsValue,
    ) -> Result<String, JsValue> {
        Ok(self
            .addr_base(&Addr {
                card: Some(card_index(&card, &self.inner, "cardPath")?),
                field: None,
            })
            .to_string())
    }

    /// Structural equality, excluding parse-time `warnings`.
    #[wasm_bindgen(js_name = equals)]
    pub fn equals(&self, other: &Document) -> bool {
        self.inner == other.inner
    }

    /// The non-fatal diagnostics of the load that produced this document: parse
    /// warnings, plus `conform::*` warnings when it came through `quill.parse`.
    /// Session state, not document value: `equals` and the storage DTO exclude
    /// it. `fromStored` sets it to the stored value's anchor id
    /// collisions, and `writer.reviseDocument` clears it.
    #[wasm_bindgen(getter, js_name = warnings, unchecked_return_type = "Diagnostic[]")]
    pub fn warnings(&self) -> Result<JsValue, JsValue> {
        serialize_or_throw(&diags(self.parse_warnings.iter().cloned()), "warnings")
    }

    /// The ABI under `doc.unchecked.storeField`: store a field at `addr` with
    /// no schema in play, deferring coercion to render; the typed write is
    /// `writer.set`. A bare string is `Addr` shorthand for `{ field }`; `{
    /// card: 2, field: "qty" }` targets a composable card. Each content value
    /// in `value`, at any depth, decodes as a body write's does and stores in
    /// its canonical form, throwing `edit::field_decode` where one does not. A
    /// body address throws: write a body with `writer.revise` / `replace`.
    /// Throws on an out-of-range card or a malformed name.
    #[wasm_bindgen(js_name = _uncheckedStoreField, skip_typescript)]
    pub fn store_field(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
        value: JsValue,
    ) -> Result<(), JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let field = addr.require_field("storeField")?.to_string();
        let mut json = js_value_to_json(value, "storeField")?;
        content::payload_in(&mut json, "storeField")?;
        let qv = quillmark_core::value::QuillValue::from_json(json);
        let base = self.addr_base(&addr);
        self.inner
            .unchecked()
            .store_field(addr.card, &field, qv)
            .map_err(|e| value_error_to_js(&e, &base, Some(&field)))
    }

    /// Remove a field at `addr`, returning the removed value or `undefined`. A
    /// bare string is `Addr` shorthand for `{ field }`. A body address throws, as
    /// does an out-of-range card or a malformed name.
    #[wasm_bindgen(js_name = removeField)]
    pub fn remove_field(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let field = addr.require_field("removeField")?.to_string();
        let base = self.addr_base(&addr);
        let removed = self
            .addr_card_mut(&addr)?
            .remove_field(&field)
            .map_err(|e| edit_error_to_js(&e, &base))?;
        Ok(match removed {
            Some(v) => {
                let mut v = v.into_json();
                content::payload_out(&mut v);
                serialize_or_throw(&v, "removeField")?
            }
            None => JsValue::UNDEFINED,
        })
    }

    /// Replace the opaque `$ext` map on the card `addr` targets (absent `card` =
    /// document card). `value` must be a plain object. `$ext` carries out-of-band consumer
    /// state and never reaches the rendered output. The whole map is the write,
    /// so a consumer holding one namespace merges the rest:
    /// `{...doc.getExt(addr), [ns]: v}`. Throws on a present `field` or an
    /// out-of-range card.
    #[wasm_bindgen(js_name = storeExt)]
    pub fn store_ext(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "CardAddr")] addr: JsValue,
        value: JsValue,
    ) -> Result<(), JsValue> {
        let addr = Addr::from_js(&addr, &self.inner)?;
        addr.require_card_only("storeExt")?;
        let map = js_value_to_object(&value, "storeExt")?;
        let base = self.addr_base(&addr);
        self.addr_card_mut(&addr)?
            .store_ext(map)
            .map_err(|e| edit_error_to_js(&e, &base))
    }

    /// Remove the `$ext` map on the card `addr` targets entirely, returning the
    /// previous map or `undefined`. Discards every namespace at once. Throws on
    /// a present `field` or an out-of-range card.
    #[wasm_bindgen(js_name = removeExt, unchecked_return_type = "Record<string, unknown> | undefined")]
    pub fn remove_ext(
        &mut self,
        #[wasm_bindgen(unchecked_optional_param_type = "CardAddr")] addr: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js(&addr, &self.inner)?;
        addr.require_card_only("removeExt")?;
        ext_map_to_js(self.addr_card_mut(&addr)?.remove_ext())
    }

    /// Merge a card-kind's seed `overlay` into the document card's `$seed` map
    /// under `cardKind`, preserving sibling kinds; `$seed` is document-card-only, so this
    /// takes no address. Sets the starting values new cards of that kind spawn
    /// with. Throws if `overlay` cannot be serialized or nests too deep.
    #[wasm_bindgen(js_name = storeSeedOverlay)]
    pub fn store_seed_overlay(&mut self, card_kind: &str, overlay: JsValue) -> Result<(), JsValue> {
        let json = js_value_to_json(overlay, "storeSeedOverlay")?;
        // `$seed` is config-space, so an error here carries no field anchor.
        self.inner
            .document_card_mut()
            .store_seed_overlay(card_kind, json)
            .map_err(|e| edit_error_to_js(&e, &quillmark_core::path::DocPath::new()))
    }

    /// Remove `cardKind` from the document card's `$seed` map, returning its overlay
    /// or `undefined`; drops `$seed` entirely once empty. Sibling kinds survive.
    #[wasm_bindgen(js_name = removeSeedOverlay)]
    pub fn remove_seed_overlay(&mut self, card_kind: &str) -> Result<JsValue, JsValue> {
        json_value_to_js(
            self.inner
                .document_card_mut()
                .remove_seed_overlay(card_kind),
        )
    }

    /// Replace the document's bibliography with BibTeX source, stored as given.
    /// `null` or blank text removes it. `opts` names the hash the writer read
    /// (`bibliographyHash`): a bibliography that hashes otherwise throws
    /// `edit::stale_base` and is left unchanged.
    #[wasm_bindgen(js_name = setBibliography)]
    pub fn set_bibliography(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string | null")] text: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "BaseOptions")] opts: JsValue,
    ) -> Result<(), JsValue> {
        let base = base_hash(opts, "setBibliography")?;
        let text = match text {
            text if text.is_null() => None,
            text => Some(text.as_string().ok_or_else(|| {
                WasmError::from("setBibliography: the text must be a string or null").to_js_value()
            })?),
        };
        self.inner
            .set_bibliography(text.as_deref(), base.as_deref())
            .map_err(|e| edit_error_to_js(&e, &quillmark_core::path::DocPath::document()))
    }

    /// Replace the QUILL reference string. Throws if `ref_str` is invalid.
    #[wasm_bindgen(js_name = setQuillRef)]
    pub fn set_quill_ref(&mut self, ref_str: &str) -> Result<(), JsValue> {
        let qr: quillmark_core::version::QuillReference = ref_str
            .parse()
            .map_err(|e: String| invalid_quill_reference("setQuillRef", ref_str, &e))?;
        self.inner.set_quill_ref(qr);
        Ok(())
    }

    /// The ABI under `writer.revise`: **revise** the body or content field at
    /// `addr` from authored text, typed *and* anchor-preserving. The codec is
    /// the declared type's, the body's being `richtext`: `richtext` imports the
    /// markdown, `text` takes the literal text and drops nothing. The text is
    /// diffed against the current value, surviving anchors ride the diff, and a field's
    /// result is schema-conformed, so a one-paragraph `richtext` field rejects a
    /// multi-block result with `edit::field_not_single_line`. Returns the
    /// `Receipt` a content write answers: `applied`, the change from the value
    /// before, which `mapPos` maps a position through (a `text` field's is one
    /// splice over its literal text), and a `parse::dropped_construct` warning
    /// per construct the import dropped, its `path` the address written. An
    /// absent `addr.field` targets the body, an absent `addr.card` the document card
    /// .
    ///
    /// `opts` names the hash the writer read (`BaseOptions`): a value that
    /// hashes otherwise throws `edit::stale_base`.
    ///
    /// An undeclared name throws `edit::unknown_field`; an out-of-range card,
    /// a malformed field name, or an over-nested markdown input throws.
    #[wasm_bindgen(js_name = _revise, skip_typescript, unchecked_return_type = "Receipt")]
    pub fn revise(
        &mut self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "BaseOptions")] opts: JsValue,
    ) -> Result<JsValue, JsValue> {
        let read = base_hash(opts, "revise")?;
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let base = self.addr_base(&addr);
        let card_id = self.addr_card_ref(&addr)?.id().map(str::to_string);
        let target = quillmark_core::document::Target::from(addr.field.as_deref());
        let mut writer = quill.inner.writer(&mut self.inner);
        let receipt = match addr.card {
            None => writer.revise(target, text, read.as_deref()),
            Some(index) => writer
                .card(index)
                .map_err(|e| edit_error_to_js(&e, &base))?
                .revise(target, text, read.as_deref()),
        }
        .map_err(|e| value_error_to_js(&e, &base, addr.field.as_deref()))?;
        let path = match &addr.field {
            None => base.body(),
            Some(field) => base.field(field),
        };
        let receipt = content::receipt_js(
            receipt.in_units(quillmark_content::units::Utf16),
            &path,
            card_id,
        );
        serialize_or_throw(&receipt, "revise")
    }

    /// The ABI under `writer.reviseDocument`: a whole-document revise, then
    /// conform against `quill`. Throws when `markdown` declares a `$quill` this quill
    /// does not answer to, before any mutation.
    #[wasm_bindgen(js_name = _reviseDocument, skip_typescript, unchecked_return_type = "DocumentRevised")]
    pub fn revise_document_abi(
        &mut self,
        quill: &Quill,
        markdown: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "DocumentBaseOptions")] opts: JsValue,
    ) -> Result<JsValue, JsValue> {
        let read = base_hash(opts, "reviseDocument")?;
        let mut writer = quill.inner.writer(&mut self.inner);
        let revised = match read.as_deref() {
            None => writer.revise_document(markdown),
            Some(read) => writer.revise_document_against(read, markdown),
        }
        .map_err(|e| js_err(e.to_diagnostics()))?;
        self.parse_warnings.clear();
        serialize_or_throw(&DocumentRevisedJs::from(revised), "reviseDocument")
    }

    /// The ABI under `writer.hash`: the hash of the document as `quill`
    /// conforms it, the `baseHash` `writer.reviseDocument` checks. Throws when
    /// the document declares a `$quill` this quill does not answer to.
    #[wasm_bindgen(js_name = _hash, skip_typescript)]
    pub fn hash_abi(&mut self, quill: &Quill) -> Result<String, JsValue> {
        quill
            .inner
            .writer(&mut self.inner)
            .hash()
            .map_err(|e| js_err(e.to_diagnostics()))
    }

    /// The ABI under `writer.hashAt`: the body's hash, or a field's through its
    /// schema (a `richtext` or `text` field its content however it is stored, any
    /// other type its stored value), the `baseHash` `writer.revise` checks. An
    /// undeclared name throws `edit::unknown_field`, an out-of-range card throws.
    #[wasm_bindgen(js_name = _hashAt, skip_typescript)]
    pub fn hash_at_abi(
        &mut self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
    ) -> Result<String, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let base = self.addr_base(&addr);
        let target = quillmark_core::document::Target::from(addr.field.as_deref());
        let mut writer = quill.inner.writer(&mut self.inner);
        match addr.card {
            None => writer.hash_of(target),
            Some(index) => writer
                .card(index)
                .map_err(|e| edit_error_to_js(&e, &base))?
                .hash_of(target),
        }
        .map_err(|e| edit_error_to_js(&e, &base))
    }

    /// Typed field write at `addr`, resolving the field's schema `type` from
    /// `quill`: the stable ABI under the runtime `writer.set`. One verb for every
    /// field type; the schema carries the one-line constraint, so no type token
    /// is passed.
    ///
    /// A bare string is `Addr` shorthand for `{ field }`. A body address throws,
    /// having no field schema. A declared field is strict-committed, so a
    /// mismatch throws now rather than at render, and an undeclared name throws
    /// `edit::unknown_field` rather than falling to the opaque store — use
    /// `doc.unchecked.storeField` for that. Also throws
    /// `edit::field_coercion_failed` / `edit::field_decode` /
    /// `edit::field_not_single_line` on a typed mismatch,
    /// `edit::invalid_field_name` on a malformed name, and
    /// `edit::index_out_of_range` on an out-of-range card.
    ///
    /// The `quill` handle is passed per call because a `Document` carries only a
    /// `$quill` reference, not the resolved schema.
    ///
    /// Content written over content, at any depth of the value, lands a string
    /// as `revise` does and an object as `replace` does,
    /// `edit::drops_ext_island` included.
    /// Returns a `FieldsSet`: each anchor dropped, and a
    /// `parse::dropped_construct` warning per construct a `richtext` markdown
    /// string dropped, at the string's path.
    #[wasm_bindgen(js_name = _commitField, skip_typescript, unchecked_return_type = "FieldsSet")]
    pub fn commit_field(
        &mut self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "Addr | string")] addr: JsValue,
        value: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js_or_string(&addr, &self.inner)?;
        let field = addr.require_field("commitField")?.to_string();
        let mut json = js_value_to_json(value, "commitField")?;
        content::payload_in(&mut json, "commitField")?;
        let qv = quillmark_core::value::QuillValue::from_json(json);
        let base = self.addr_base(&addr);
        let mut writer = quill.inner.writer(&mut self.inner);
        let set = match addr.card {
            None => writer.set(&field, qv),
            Some(index) => writer
                .card(index)
                .map_err(|e| edit_error_to_js(&e, &base))?
                .set(&field, qv),
        }
        .map_err(|e| value_error_to_js(&e, &base, Some(&field)))?;
        serialize_or_throw(&FieldsSetJs::from(set), "commitField")
    }

    /// Batched twin of [`commitField`](Document::commit_field): typed-commit
    /// several fields on the card `addr` targets atomically. `addr` is a **card
    /// address** (absent = document card; a present `field` throws). Nothing is
    /// applied on error, and the thrown error carries one `diagnostics` entry per
    /// offending field, including
    /// `edit::unknown_field` for undeclared names. Throws on an out-of-range
    /// card. Returns one `FieldsSet` for the batch, its warnings in batch order.
    #[wasm_bindgen(js_name = _commitFields, skip_typescript, unchecked_return_type = "FieldsSet")]
    pub fn commit_fields(
        &mut self,
        quill: &Quill,
        #[wasm_bindgen(unchecked_param_type = "CardAddr")] addr: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Record<string, unknown>")] fields: JsValue,
    ) -> Result<JsValue, JsValue> {
        let addr = Addr::from_js(&addr, &self.inner)?;
        addr.require_card_only("commitFields")?;
        let batch = js_value_to_field_batch(&fields, "commitFields")?;
        let base = self.addr_base(&addr);
        let mut writer = quill.inner.writer(&mut self.inner);
        let set = match addr.card {
            None => writer.set_all(batch),
            Some(index) => writer
                .card(index)
                .map_err(|e| edit_error_to_js(&e, &base))?
                .set_all(batch),
        }
        .map_err(|errs| edit_errors_to_js(errs, &base))?;
        serialize_or_throw(&FieldsSetJs::from(set), "commitFields")
    }

    /// Build a composable card of `kind`, typed-commit `fields` onto it, set its
    /// body from optional markdown, and place it: the ABI under `writer.addCard`.
    /// `at` absent appends, a number inserts at that index (`0..=cards.length`).
    /// Transactional: the card is committed in full before it joins the document,
    /// so a rejected field (or an invalid kind, body, or out-of-range `at`)
    /// leaves the document untouched. Field errors throw the same per-field
    /// bundle as [`commitFields`](Self::commit_fields); an invalid kind or body,
    /// or a bad position, throws a single-entry bundle keyed `$kind` / `$body`.
    /// The card's `$id` mints as `unchecked.insertCard` mints one. Returns a
    /// `CardAdded`: that id, and
    /// the fields' `parse::dropped_construct` warnings, then the body
    /// import's, anchored under the placed card.
    #[wasm_bindgen(js_name = _addCard, skip_typescript, unchecked_return_type = "CardAdded")]
    pub fn add_card(
        &mut self,
        quill: &Quill,
        kind: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "Record<string, unknown>")] fields: Option<
            JsValue,
        >,
        #[wasm_bindgen(unchecked_optional_param_type = "string")] body: Option<String>,
        #[wasm_bindgen(unchecked_optional_param_type = "number")] at: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let at = at.map(|at| position(&at, "addCard")).transpose()?;
        let batch = match fields {
            Some(f) => js_value_to_field_batch(&f, "addCard")?,
            None => Vec::new(),
        };
        // The card is built before it joins the document, so field errors anchor
        // at bare names (empty base).
        let added = quill
            .inner
            .writer(&mut self.inner)
            .add_card(kind, batch, body.as_deref(), at)
            .map_err(|errs| edit_errors_to_js(errs, &quillmark_core::path::DocPath::new()))?;
        serialize_or_throw(
            &CardAddedJs {
                id: added.id,
                warnings: diags(added.warnings),
            },
            "addCard",
        )
    }

    /// The ABI under `doc.unchecked.insertCard`: place a card whole, `at`
    /// absent appending and a number inserting at that index (in
    /// `0..=cards.length`), and answer its `$id`. Accepts any `CardInput`,
    /// including a card read back out of a document; its fields' content
    /// values decode as its body does. A card spelling no `id` mints one.
    /// Throws if `card.kind` is not a valid kind name, if `at` is out of
    /// range, or `edit::too_many_cards` if the document holds 1,000 cards.
    #[wasm_bindgen(js_name = _uncheckedInsertCard, skip_typescript)]
    pub fn insert_card(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "CardInput")] card: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "number")] at: Option<JsValue>,
    ) -> Result<String, JsValue> {
        let at = at.map(|at| position(&at, "insertCard")).transpose()?;
        let core_card = js_to_card(&card)?;
        // A kind error anchors at the target slot; an append has no slot yet, so
        // its kind error carries no anchor.
        let base = at.map_or_else(quillmark_core::path::DocPath::new, |i| {
            quillmark_core::path::DocPath::card(None, i)
        });
        self.inner
            .unchecked()
            .insert_card(at, core_card)
            .map_err(|e| edit_error_to_js(&e, &base))
    }

    /// Remove a composable card, named by index or by `$id`, and return it, or
    /// `undefined` where the index is past the last. An id no card holds throws
    /// `edit::unknown_card_id`, and anything else `runtime::not_an_index`.
    #[wasm_bindgen(js_name = removeCard, unchecked_return_type = "Card | undefined")]
    pub fn remove_card(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] card: JsValue,
    ) -> Result<JsValue, JsValue> {
        let index = card_index(&card, &self.inner, "removeCard")?;
        match self.inner.remove_card(index) {
            Some(core_card) => card_to_js(&core_card),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Set the label a reference names a card by, `{#label}` on its line, the
    /// card named by index or by `$id`. `null` removes it. A label another card
    /// or heading holds is taken: a render warns of it. What is no label throws
    /// `edit::invalid_label`.
    #[wasm_bindgen(js_name = setCardLabel)]
    pub fn set_card_label(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] card: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string | null")] label: JsValue,
    ) -> Result<(), JsValue> {
        let index = card_index(&card, &self.inner, "setCardLabel")?;
        let label = match label {
            label if label.is_null() => None,
            label => Some(label.as_string().ok_or_else(|| {
                WasmError::from("setCardLabel: the label must be a string or null").to_js_value()
            })?),
        };
        let kind = self.inner.cards().get(index).and_then(|card| card.kind());
        let base = quillmark_core::path::DocPath::card(kind, index);
        self.inner
            .set_card_label(index, label.as_deref())
            .map_err(|e| edit_error_to_js(&e, &base))
    }

    /// Move a card, named by index or by `$id`, to position `to`. Its own
    /// position is a no-op.
    #[wasm_bindgen(js_name = moveCard)]
    pub fn move_card(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] from: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] to: JsValue,
    ) -> Result<(), JsValue> {
        let from = card_index(&from, &self.inner, "moveCard")?;
        let to = position(&to, "moveCard")?;
        self.inner
            .move_card(from, to)
            .map_err(|e| edit_error_to_js(&e, &quillmark_core::path::DocPath::new()))
    }
}

impl Document {
    fn card_mut_or_throw(
        &mut self,
        index: usize,
    ) -> Result<quillmark_core::document::CardMut<'_>, JsValue> {
        let len = self.inner.cards().len();
        self.inner
            .card_mut(index)
            .ok_or_else(|| index_out_of_range(index, len))
    }

    fn card_or_throw(&self, index: usize) -> Result<&quillmark_core::document::Card, JsValue> {
        let len = self.inner.cards().len();
        self.inner
            .cards()
            .get(index)
            .ok_or_else(|| index_out_of_range(index, len))
    }

    fn addr_card_mut(
        &mut self,
        addr: &Addr,
    ) -> Result<quillmark_core::document::CardMut<'_>, JsValue> {
        match addr.card {
            None => Ok(self.inner.document_card_mut()),
            Some(index) => self.card_mut_or_throw(index),
        }
    }

    fn addr_card_ref(&self, addr: &Addr) -> Result<&quillmark_core::document::Card, JsValue> {
        match addr.card {
            None => Ok(self.inner.document_card()),
            Some(index) => self.card_or_throw(index),
        }
    }

    /// The `DocPath` card root an [`Addr`] targets, computed before the mutable
    /// borrow so every addressed mutator can pass it to [`edit_error_to_js`].
    fn addr_base(&self, addr: &Addr) -> quillmark_core::path::DocPath {
        match addr.card {
            None => quillmark_core::path::DocPath::document(),
            Some(index) => quillmark_core::path::DocPath::card(
                self.inner.cards().get(index).and_then(|c| c.kind()),
                index,
            ),
        }
    }
}

/// An [`Addr`] as it crosses, its card named by index or by `$id`.
/// [`Addr::from_js`] refuses an unknown key through [`reject_unknown_keys`].
#[derive(serde::Deserialize, Default)]
struct AddrJs {
    #[serde(default)]
    card: Option<CardSel>,
    #[serde(default)]
    field: Option<String>,
}

/// How an `Addr` names its card: a composable card's index, or its `$id`.
enum CardSel {
    Index(usize),
    Id(String),
}

impl<'de> serde::Deserialize<'de> for CardSel {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Sel;
        impl serde::de::Visitor<'_> for Sel {
            type Value = CardSel;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a card index or a card id")
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<CardSel, E> {
                usize::try_from(v)
                    .map(CardSel::Index)
                    .map_err(|_| E::custom("card index out of range"))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<CardSel, E> {
                usize::try_from(v)
                    .map(CardSel::Index)
                    .map_err(|_| E::custom("a card index is not negative"))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<CardSel, E> {
                Ok(CardSel::Id(v.to_string()))
            }
        }
        d.deserialize_any(Sel)
    }
}

/// An address resolved against its document: `card` the composable card's
/// index, `None` the document card.
#[derive(Default)]
struct Addr {
    card: Option<usize>,
    field: Option<String>,
}

impl Addr {
    /// `undefined`/`null`/`{}` all mean the document-card body. Rejects a stray key
    /// first so a swapped-arg call (`storeExt(ext, {})`) throws instead of
    /// parsing as the empty document-card address and writing an empty value. A
    /// card id resolves to its card's index, an id no card holds throwing
    /// `edit::unknown_card_id`.
    fn from_js(value: &JsValue, doc: &quillmark_core::document::Document) -> Result<Addr, JsValue> {
        let (card, field) = Addr::parse(value)?;
        let card = match card {
            None => None,
            Some(CardSel::Index(index)) => Some(index),
            Some(CardSel::Id(id)) => Some(card_by_id(doc, &id)?),
        };
        Ok(Addr { card, field })
    }

    /// A bare string is shorthand for `{ field: name }`; a bare number is not an
    /// addr.
    fn from_js_or_string(
        value: &JsValue,
        doc: &quillmark_core::document::Document,
    ) -> Result<Addr, JsValue> {
        match value.as_string() {
            Some(field) => Ok(Addr {
                card: None,
                field: Some(field),
            }),
            None => Addr::from_js(value, doc),
        }
    }

    /// The address of a content write, which names a composable card by its
    /// `$id` alone: an index another writer's move or insert can shift would
    /// land the write on another card.
    fn for_write(
        value: &JsValue,
        doc: &quillmark_core::document::Document,
        verb: &str,
    ) -> Result<Addr, JsValue> {
        if value.as_string().is_none() && matches!(Addr::parse(value)?.0, Some(CardSel::Index(_))) {
            return Err(WasmError::from(format!(
                "{verb}: a content write names its card by `$id` (`{{ card: card.id }}`), not by index"
            ))
            .to_js_value());
        }
        Addr::from_js_or_string(value, doc)
    }

    fn parse(value: &JsValue) -> Result<(Option<CardSel>, Option<String>), JsValue> {
        if value.is_undefined() || value.is_null() {
            return Ok((None, None));
        }
        reject_unknown_keys(value, &["card", "field"], "addr", |k| {
            format!("addr has unknown key `{k}`; an address takes only `card` and `field`")
        })?;
        reject_unreadable(value, "addr")?;
        let addr: AddrJs = serde_wasm_bindgen::from_value(value.clone()).map_err(|e| {
            WasmError::from(format!("addr must be an Addr object: {e}")).to_js_value()
        })?;
        Ok((addr.card, addr.field))
    }

    fn require_field(&self, ctx: &str) -> Result<&str, JsValue> {
        self.field.as_deref().ok_or_else(|| {
            WasmError::from(format!(
                "{ctx}: a body address (no `field`) is not a field write, \
                 write the body with replace / writer.revise"
            ))
            .to_js_value()
        })
    }

    /// TS types cannot police this — an `Addr` variable flows into a `CardAddr`
    /// parameter — so the runtime check is the contract.
    fn require_card_only(&self, ctx: &str) -> Result<(), JsValue> {
        if self.field.is_some() {
            return Err(WasmError::from(format!(
                "{ctx}: a card address takes only `card`, not `field`"
            ))
            .to_js_value());
        }
        Ok(())
    }
}

/// Import a markdown string: the markdown codec's import, pure and document-free. Returns the
/// canonical `content` and a `parse::dropped_construct` warning per construct
/// the import dropped, with no `path`. `replace(addr, importMarkdown(md).content)`
/// spells the cold write; prefer `revise` for edit semantics.
/// With `shape`, the read of a `richtext` field of that shape: under `"line"`
/// and `"lines"` the syntax of a block is its characters, and under `"line"`
/// a newline is a space. Absent, the value holds every block.
/// Throws on an over-nested input, and `edit::input_too_large` on one past
/// 10 MiB.
#[wasm_bindgen(js_name = importMarkdown, unchecked_return_type = "Imported")]
pub fn import_markdown(
    markdown: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "\"line\" | \"lines\" | \"blocks\"")]
    shape: Option<String>,
) -> Result<JsValue, JsValue> {
    use quillmark_content::markdown::Admit;
    let admit = match shape.as_deref() {
        None | Some("blocks") => Admit::Blocks,
        Some("lines") => Admit::Lines,
        Some("line") => Admit::Line,
        Some(other) => {
            return Err(WasmError::from(format!(
                "importMarkdown: unknown shape '{other}': expected line, lines or blocks"
            ))
            .to_js_value());
        }
    };
    let imported = quillmark_content::markdown::from_markdown_admitting(markdown, admit).map_err(
        |e| match e {
            quillmark_content::markdown::ImportError::TooLarge { .. } => WasmError {
                diagnostics: vec![
                    quillmark_core::document::EditError::import(e).to_diagnostic(None),
                ],
            }
            .to_js_value(),
            e => WasmError::from(format!("importMarkdown: {e}")).to_js_value(),
        },
    )?;
    let out = ImportedJs {
        content: imported
            .content
            .to_value_in(quillmark_content::units::Utf16),
        warnings: diags(quillmark_core::document::dropped_constructs(
            imported.warnings,
            None,
        )),
    };
    serialize_or_throw(&out, "importMarkdown")
}

/// The one content export: `rt`'s markdown, a `codec: "plain"` value's
/// literal text. Cold, it answers the string and drops every anchor;
/// `opts.annotated` answers `{ markdown, anchors }`, the markdown spelling
/// each anchor and each island markdown cannot hold, which a revise reads
/// back, and `anchors` listing every anchor, a cell's or a note's unspelled.
/// Throws if `rt` is not canonical content.
#[wasm_bindgen(js_name = exportMarkdown, unchecked_return_type = "string | AnnotatedExport")]
pub fn export_markdown(
    #[wasm_bindgen(unchecked_param_type = "Content")] rt: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "MarkdownOptions")] opts: JsValue,
) -> Result<JsValue, JsValue> {
    let annotated = markdown_options(&opts, "exportMarkdown")?;
    let content = content::content_in(rt, "exportMarkdown")?;
    if !annotated {
        return Ok(JsValue::from_str(&quillmark_content::markdown::to_text(
            &content,
        )));
    }
    let read = quillmark_content::markdown::to_text_annotated(&content);
    let out = serde_json::json!({
        "markdown": read.markdown,
        "anchors": read.anchors.into_iter().map(|a| serde_json::json!({ "id": a.id, "line": a.line })).collect::<Vec<_>>(),
    });
    serialize_or_throw(&out, "exportMarkdown")
}

/// `MarkdownOptions.annotated`, false where `opts` is absent.
fn markdown_options(opts: &JsValue, verb: &str) -> Result<bool, JsValue> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Opts {
        annotated: Option<bool>,
    }
    if opts.is_undefined() || opts.is_null() {
        return Ok(false);
    }
    let opts: Opts =
        serde_json::from_value(js_value_to_json(opts.clone(), verb)?).map_err(|e| {
            WasmError::from(format!("{verb}: options must be MarkdownOptions: {e}")).to_js_value()
        })?;
    Ok(opts.annotated.unwrap_or(false))
}

/// The hash a revise's writer read, off a `BaseOptions` or a
/// `DocumentBaseOptions`.
fn base_hash(opts: JsValue, verb: &str) -> Result<Option<String>, JsValue> {
    if opts.is_undefined() || opts.is_null() {
        return Ok(None);
    }
    let invalid = |e: String| WasmError::from(format!("{verb}: {e}")).to_js_value();
    if !opts.is_object() {
        return Err(invalid("options must be an object".into()));
    }
    let keys = keys_of(&opts).map_err(|e| {
        invalid(format!(
            "reading the options throws: {}",
            thrown_message(&e)
        ))
    })?;
    for key in keys.iter() {
        let key = key.as_string().unwrap_or_default();
        if key != "baseHash" {
            return Err(invalid(format!(
                "unknown option `{key}`; expected baseHash"
            )));
        }
    }
    if !js_sys::Reflect::has(&opts, &"baseHash".into()).unwrap_or(false) {
        return Ok(None);
    }
    // A key that is present but holds nothing is a caller bug (a lookup that
    // found nothing, a missing `await`), and would otherwise fall through to an
    // unguarded write.
    let hash = js_sys::Reflect::get(&opts, &"baseHash".into()).unwrap_or(JsValue::UNDEFINED);
    if hash.is_undefined() || hash.is_null() {
        return Err(invalid(
            "baseHash must be given a value when present".into(),
        ));
    }
    hash.as_string()
        .map(Some)
        .ok_or_else(|| invalid("baseHash must be a string".into()))
}

/// The canonical form of `rt`, read without a document: the one spelling
/// `replace` and every other content input path take. Marks are cut, unioned and
/// sorted, anchors and containers ordered, an unused container dropped, island
/// props normalized, and a table cell or footnote note of several paragraphs
/// joined with hard breaks, so the answer's `text` is `rt.text` but for those breaks. Throws
/// where `rt` is not a valid value once normalized.
#[wasm_bindgen(js_name = normalize, unchecked_return_type = "Content")]
pub fn normalize(
    #[wasm_bindgen(unchecked_param_type = "Content")] rt: JsValue,
) -> Result<JsValue, JsValue> {
    content::content_out(&content::content_normalized(rt, "normalize")?, "normalize")
}

#[derive(serde::Serialize)]
struct CardAddedJs {
    id: String,
    warnings: Vec<Diagnostic>,
}

#[derive(serde::Serialize)]
struct ImportedJs {
    content: serde_json::Value,
    warnings: Vec<Diagnostic>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AnchorContextJs {
    id: String,
    path: String,
    #[serde(rename = "cardId", default, skip_serializing_if = "Option::is_none")]
    card_id: Option<String>,
    quote: String,
    prefix: String,
    suffix: String,
}

impl From<quillmark_core::document::AnchorSelector> for AnchorContextJs {
    fn from(s: quillmark_core::document::AnchorSelector) -> Self {
        AnchorContextJs {
            id: s.id,
            path: s.path.to_string(),
            card_id: s.card_id,
            quote: s.quote,
            prefix: s.prefix,
            suffix: s.suffix,
        }
    }
}

#[derive(serde::Serialize)]
struct ReattachedJs {
    reattached: Vec<AnchorContextJs>,
    orphaned: Vec<AnchorContextJs>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentRevisedJs {
    dropped_anchors: Vec<AnchorContextJs>,
    warnings: Vec<Diagnostic>,
    from: Vec<Option<usize>>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct FieldsSetJs {
    dropped_anchors: Vec<AnchorContextJs>,
    warnings: Vec<Diagnostic>,
}

impl From<quillmark_core::writer::FieldsSet> for FieldsSetJs {
    fn from(set: quillmark_core::writer::FieldsSet) -> Self {
        FieldsSetJs {
            dropped_anchors: set.dropped_anchors.into_iter().map(Into::into).collect(),
            warnings: diags(set.warnings),
        }
    }
}

#[derive(serde::Serialize)]
struct AnnotatedMarkdownJs {
    markdown: String,
    anchors: Vec<DocumentAnchorJs>,
}

#[derive(serde::Serialize)]
struct DocumentAnchorJs {
    id: String,
    path: String,
    #[serde(rename = "cardId", skip_serializing_if = "Option::is_none")]
    card_id: Option<String>,
    line: String,
}

impl From<quillmark_core::document::DocumentAnchor> for DocumentAnchorJs {
    fn from(a: quillmark_core::document::DocumentAnchor) -> Self {
        DocumentAnchorJs {
            id: a.id,
            path: a.path.to_string(),
            card_id: a.card_id,
            line: a.line,
        }
    }
}

impl From<quillmark_core::document::DocumentRevised> for DocumentRevisedJs {
    fn from(revised: quillmark_core::document::DocumentRevised) -> Self {
        DocumentRevisedJs {
            dropped_anchors: revised
                .dropped_anchors
                .into_iter()
                .map(Into::into)
                .collect(),
            warnings: diags(revised.warnings),
            from: revised.from,
        }
    }
}

fn diags(ds: impl IntoIterator<Item = quillmark_core::error::Diagnostic>) -> Vec<Diagnostic> {
    ds.into_iter().map(Into::into).collect()
}

/// Whether `content` satisfies the one-line constraint of `text` and
/// `richtext`: one `Para` line, in no container, with no island but an
/// inline equation. Judged on the normalized content, which is what a write
/// stores. Throws if `content` is not canonical content.
#[wasm_bindgen(js_name = isInline)]
pub fn is_inline(
    #[wasm_bindgen(unchecked_param_type = "Content")] content: JsValue,
) -> Result<bool, JsValue> {
    Ok(content::content_in(content, "isInline")?.is_inline())
}

/// Whether `content` is what a field of `shape: lines` holds: every block a
/// paragraph in no container, with no island but an inline equation. Judged on
/// the normalized content, which is what a write stores. Throws if `content` is
/// not canonical content.
#[wasm_bindgen(js_name = isLines)]
pub fn is_lines(
    #[wasm_bindgen(unchecked_param_type = "Content")] content: JsValue,
) -> Result<bool, JsValue> {
    Ok(content::content_in(content, "isLines")?.is_lines())
}

/// Whether `content` satisfies the `text` constraint: no marks, no
/// islands, every line a `Para` in no container. Judged on the normalized
/// content, which is what a write stores. Throws if `content` is not canonical
/// content.
#[wasm_bindgen(js_name = isPlain)]
pub fn is_plain(
    #[wasm_bindgen(unchecked_param_type = "Content")] content: JsValue,
) -> Result<bool, JsValue> {
    Ok(content::content_in(content, "isPlain")?.is_plain())
}

/// Whether `key` is an attachment key: segments of ASCII letters, digits,
/// `.`, `-` and `_`, joined by `/`, none empty, `.` or `..`, at most 255
/// bytes. A reference holding any other string draws nothing and warns
/// `image::invalid_key`, and `attach` refuses it.
#[wasm_bindgen(js_name = isAttachmentKey)]
pub fn is_attachment_key(key: &str) -> bool {
    quillmark_core::attachment::is_key(key)
}

#[wasm_bindgen(typescript_custom_section)]
const DOCPATH_TS: &'static str = r#"
/**
 * One segment of a parsed `Diagnostic.path` (see `parseDocPath`). The head
 * carries the document-model root: `document` (only before `body`), a `card`
 * (`kind: null` is the unknown-kind `cards[i]` form), or a `field`; the tail is
 * a card's `title`, `field` / `index`, or a terminal `body` or `bibliography`.
 */
export type DocPathSeg =
    | { seg: "document" }
    | { seg: "card"; kind: string | null; index: number }
    | { seg: "field"; name: string }
    | { seg: "index"; index: number }
    | { seg: "title" }
    | { seg: "body" }
    | { seg: "bibliography" };
"#;

#[wasm_bindgen(typescript_custom_section)]
const RESOLVED_TS: &'static str = r#"
/**
 * The commitment-ladder source that produced a `ResolvedField.value`.
 *
 * A container has no source of its own — it is a namespace, and its value is the
 * composition of its cells' — so it reports the strongest source that contributed:
 * `authored` if the document wrote any of it, else `default` if any cell below
 * resolved to one, else `blank`.
 */
export type FieldSource = "authored" | "default" | "blank";

/**
 * One resolved row: its `name`, the value the render projection would use, and
 * the `FieldSource` it came from. Rows are an ordered array, so declaration
 * order is structural rather than object-key order.
 */
export interface ResolvedField {
    name: string;
    value: unknown;
    source: FieldSource;
}

/**
 * The document card's resolved rows in declaration order, plus its title row,
 * `null` when the document card describes no title, and its body row, `null` when it
 * enables no body.
 */
export interface ResolvedDocumentCard {
    title: ResolvedField | null;
    fields: ResolvedField[];
    body: ResolvedField | null;
}

/**
 * One composable card's resolved rows in declaration order, with its authored
 * `kind` (an undeclared one included), its document-array `index`, its title
 * row, `null` when the kind describes no title, and its body row, `null` when
 * the kind enables no body.
 */
export interface ResolvedCard {
    kind: string;
    index: number;
    title: ResolvedField | null;
    fields: ResolvedField[];
    body: ResolvedField | null;
}

/**
 * The resolved-value view (`Quill.resolve`): the document card and every composable
 * card. Value and provenance only; diagnostics stay `Quill.validate`'s.
 */
export interface Resolved {
    documentCard: ResolvedDocumentCard;
    cards: ResolvedCard[];
}
"#;

/// Parse a canonical document-model `Diagnostic.path` (`cards.<kind>[<i>].<field>`,
/// `document.body`, `recipients[0].name`) into structured `DocPathSeg` segments, so
/// a consumer routes on segments instead of regexing the string. Throws on a
/// malformed path.
#[wasm_bindgen(js_name = parseDocPath, unchecked_return_type = "DocPathSeg[]")]
pub fn parse_doc_path(path: &str) -> Result<JsValue, JsValue> {
    let doc_path = path
        .parse::<quillmark_core::path::DocPath>()
        .map_err(|e| js_err(e.to_string()))?;
    // Via `serde_json::Value` so the tagged segments cross as plain objects,
    // sidestepping serde-wasm-bindgen's tagged-enum handling; nullable because
    // the `DocPathSeg` contract is `kind: string | null`.
    let json = serde_json::to_value(&doc_path)
        .map_err(|e| WasmError::from(format!("parseDocPath: {e}")).to_js_value())?;
    serialize_or_throw(&json, "parseDocPath")
}

/// Serialize structured `DocPathSeg` segments back to the canonical path
/// string: the inverse of `parseDocPath`. Throws on a segment array the
/// deserializer rejects, and on an empty one.
#[wasm_bindgen(js_name = formatDocPath)]
pub fn format_doc_path(
    #[wasm_bindgen(unchecked_param_type = "DocPathSeg[]")] segs: JsValue,
) -> Result<String, JsValue> {
    let json = js_value_to_json(segs, "formatDocPath")?;
    let doc_path: quillmark_core::path::DocPath = serde_json::from_value(json)
        .map_err(|e| WasmError::from(format!("formatDocPath: {e}")).to_js_value())?;
    if doc_path.segs().is_empty() {
        return Err(WasmError::from("formatDocPath: empty path").to_js_value());
    }
    Ok(doc_path.to_string())
}

/// Render a diagnostic as the CLI and Python's `str(diagnostic)` render it:
/// the severity tag and the message, the code parenthesised after them, then
/// location, path and hint each on an indented line of its own. Core owns the
/// one printer, `fmt_pretty`, so a consumer surfacing diagnostics reads it here
/// rather than keeping a copy of the layout that drifts from the CLI's.
///
/// Takes the `Diagnostic` shape every read hands back. Throws on a value that
/// is not one — a missing `severity` or `message`, or a `severity` outside the
/// two-value ladder.
#[wasm_bindgen(js_name = formatDiagnostic)]
pub fn format_diagnostic(
    #[wasm_bindgen(unchecked_param_type = "Diagnostic")] diagnostic: JsValue,
) -> Result<String, JsValue> {
    let json = js_value_to_json(diagnostic, "formatDiagnostic")?;
    let diag: quillmark_core::error::Diagnostic = serde_json::from_value(json)
        .map_err(|e| WasmError::from(format!("formatDiagnostic: {e}")).to_js_value())?;
    Ok(diag.fmt_pretty())
}

/// The `$quill` reference refusal: one code and one hint for every input path that
/// parses one, `ctx` naming the input path.
fn invalid_quill_reference(ctx: &str, value: &str, reason: &str) -> JsValue {
    let diag = quillmark_core::error::Diagnostic::new(
        quillmark_core::error::Severity::Error,
        format!("{}: invalid reference '{}': {}", ctx, value, reason),
    )
    .with_code("parse::invalid_quill_reference".to_string())
    .with_hint(quillmark_core::version::quill_ref_hint().to_string());
    WasmError {
        diagnostics: vec![diag],
    }
    .to_js_value()
}

/// The index of the card whose `$id` is `id`, throwing
/// `edit::unknown_card_id` where no card holds it.
fn card_by_id(doc: &quillmark_core::document::Document, id: &str) -> Result<usize, JsValue> {
    doc.card_index(id).ok_or_else(|| {
        edit_error_to_js(
            &quillmark_core::document::EditError::UnknownCardId(id.to_string()),
            &quillmark_core::path::DocPath::new(),
        )
    })
}

/// The composable card a card verb names, by index or by `$id`. A `usize`
/// parameter would read what is neither as a number, an id as card 0, and act
/// on that card.
fn card_index(
    card: &JsValue,
    doc: &quillmark_core::document::Document,
    verb: &str,
) -> Result<usize, JsValue> {
    match card.as_string() {
        Some(id) => card_by_id(doc, &id),
        None => {
            whole_number(card).ok_or_else(|| not_an_index(card, verb, "a card's index or `$id`"))
        }
    }
}

/// A card's position, which only a number names.
fn position(value: &JsValue, verb: &str) -> Result<usize, JsValue> {
    whole_number(value).ok_or_else(|| not_an_index(value, verb, "a card's index"))
}

fn whole_number(value: &JsValue) -> Option<usize> {
    let n = value.as_f64()?;
    (n >= 0.0 && n.fract() == 0.0 && n <= u32::MAX as f64).then_some(n as usize)
}

fn not_an_index(value: &JsValue, verb: &str, expected: &str) -> JsValue {
    let got = match (value.as_f64(), value.as_string()) {
        (Some(n), _) => n.to_string(),
        (_, Some(s)) => format!("{s:?}"),
        _ if value.is_null() => "null".to_string(),
        _ => value.js_typeof().as_string().unwrap_or_default(),
    };
    js_err(vec![
        quillmark_core::error::Diagnostic::new(
            quillmark_core::error::Severity::Error,
            format!("{verb}: expected {expected}, got {got}"),
        )
        .with_code("runtime::not_an_index".to_string()),
    ])
}

fn index_out_of_range(index: usize, len: usize) -> JsValue {
    edit_error_to_js(
        &quillmark_core::document::EditError::IndexOutOfRange { index, len },
        &quillmark_core::path::DocPath::new(),
    )
}

/// Maps `EditError` to a JS `Error` carrying one diagnostic, its `DocPath`
/// anchored relative to `base` (the card root the mutator ran against).
fn edit_error_to_js(
    err: &quillmark_core::document::EditError,
    base: &quillmark_core::path::DocPath,
) -> JsValue {
    WasmError {
        diagnostics: vec![err.to_diagnostic(err.doc_path(base))],
    }
    .to_js_value()
}

/// [`edit_error_to_js`] for a write of one value of the card at `base`, the
/// body where `field` is `None`: a refusal of the value anchors at it.
fn value_error_to_js(
    err: &quillmark_core::document::EditError,
    base: &quillmark_core::path::DocPath,
    field: Option<&str>,
) -> JsValue {
    WasmError {
        diagnostics: vec![err.to_diagnostic(err.value_path(base, field))],
    }
    .to_js_value()
}

/// Maps a `WireError` to a JS `Error` carrying one diagnostic, under the code
/// the addressed mutator onto the same violation mints. The card is not placed,
/// so the diagnostic carries no `path`.
fn wire_error_to_js(err: &quillmark_core::document::WireError) -> JsValue {
    WasmError {
        diagnostics: vec![err.to_diagnostic()],
    }
    .to_js_value()
}

/// Batched twin of [`edit_error_to_js`]: one diagnostic per offending field.
fn edit_errors_to_js(
    errors: Vec<(String, quillmark_core::document::EditError)>,
    base: &quillmark_core::path::DocPath,
) -> JsValue {
    let diagnostics = errors
        .into_iter()
        .map(|(name, err)| err.to_diagnostic(Some(base.field(&name))))
        .collect();
    WasmError { diagnostics }.to_js_value()
}

/// Key order is preserved (`preserve_order` is on workspace-wide), so field
/// insertion order follows the object's.
fn js_value_to_field_batch(
    value: &JsValue,
    ctx: &str,
) -> Result<Vec<(String, quillmark_core::value::QuillValue)>, JsValue> {
    match js_value_to_json(value.clone(), ctx)? {
        serde_json::Value::Object(map) => map
            .into_iter()
            .map(|(name, mut v)| {
                content::payload_in(&mut v, ctx)?;
                Ok((name, quillmark_core::value::QuillValue::from_json(v)))
            })
            .collect(),
        _ => Err(WasmError::from(format!("{}: fields must be a plain object", ctx)).to_js_value()),
    }
}

/// Read a `PathStep[]` in-field path: a string is an object key, a non-negative
/// integer an array index. A malformed step throws rather than being dropped —
/// a silently skipped step reads a different address and never says so. Flat by
/// construction, so no depth guard applies.
fn path_from_js(
    value: &JsValue,
    ctx: &str,
) -> Result<Vec<quillmark_core::value::PathSegment>, JsValue> {
    let steps = match is_array(value) {
        Ok(true) => items_of(value).ok(),
        _ => None,
    };
    let steps = steps.ok_or_else(|| {
        js_err(format!(
            "{ctx}: `path` must be an array of string keys and non-negative integer indices"
        ))
    })?;
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            if let Some(key) = step.as_string() {
                return Ok(quillmark_core::value::PathSegment::Key(key));
            }
            match whole_number(&step) {
                Some(index) => Ok(quillmark_core::value::PathSegment::Index(index)),
                None => Err(WasmError::from(format!(
                    "{ctx}: `path[{i}]` must be a string key or a non-negative integer index"
                ))
                .to_js_value()),
            }
        })
        .collect()
}

fn js_value_to_json(value: JsValue, ctx: &str) -> Result<serde_json::Value, JsValue> {
    reject_unreadable(&value, ctx)?;
    serde_wasm_bindgen::from_value(value)
        .map_err(|e| WasmError::from(format!("{}: invalid value: {}", ctx, e)).to_js_value())
}

/// The reads of a caller's value that can run its code, a getter's or a
/// `Proxy` trap's, or throw on a revoked `Proxy`. The `js_sys` bindings of the
/// same functions carry no `catch`, so a throw unwinds through the verb.
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = Array, js_name = isArray)]
    fn is_array(value: &JsValue) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Array, js_name = from)]
    fn items_of(value: &JsValue) -> Result<Array, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Object, js_name = keys)]
    fn keys_of(value: &JsValue) -> Result<Array, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Object, js_name = values)]
    fn values_of(value: &JsValue) -> Result<Array, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Object, js_name = entries)]
    fn entries_of(value: &JsValue) -> Result<Array, JsValue>;
}

/// What a caught throw says.
fn thrown_message(err: &JsValue) -> String {
    match err.dyn_ref::<js_sys::Error>() {
        Some(e) => String::from(e.message()),
        None => err.as_string().unwrap_or_else(|| format!("{err:?}")),
    }
}

/// Refuse a JS value `serde_wasm_bindgen` cannot build safely, before it tries:
///
/// - one whose read throws, since the throw would unwind through the verb and
///   leave its handle borrowed;
/// - one nesting past [`MAX_JSON_DEPTH`](quillmark_content::MAX_JSON_DEPTH):
///   `from_value` recurses one frame per level, so a deep enough input
///   overflows the 1 MB wasm32 stack, and that trap takes the module down
///   rather than surfacing as a catchable error;
/// - one holding a number JSON cannot, which would read as `null`.
///
/// Iterative and early-exiting, so it neither overflows on the input it detects
/// nor walks past the limit. Arrays, plain objects, and `Map`s are the three
/// containers `serde_wasm_bindgen` descends into; each is charged one level.
fn reject_unreadable(value: &JsValue, ctx: &str) -> Result<(), JsValue> {
    const MAX: usize = quillmark_content::MAX_JSON_DEPTH;
    let unreadable = |err: JsValue| {
        let cause = thrown_message(&err);
        WasmError::from(format!("{ctx}: reading the value throws: {cause}")).to_js_value()
    };
    let mut stack: Vec<(JsValue, usize)> = vec![(value.clone(), 0)];
    while let Some((v, depth)) = stack.pop() {
        if let Some(n) = v.as_f64() {
            if !n.is_finite() {
                return Err(not_finite(n, ctx));
            }
            continue;
        }
        if !v.is_object() || v.is_null() {
            continue;
        }
        let children = if is_array(&v).map_err(unreadable)? {
            items_of(&v)
        } else if v.is_instance_of::<js_sys::Map>() {
            items_of(&v).map(|pairs| pairs.iter().map(|p| Array::from(&p).get(1)).collect())
        } else {
            values_of(&v)
        }
        .map_err(unreadable)?;
        if depth + 1 > MAX {
            return Err(
                WasmError::from(format!("{ctx}: value nests deeper than {MAX} levels"))
                    .to_js_value(),
            );
        }
        stack.extend(children.iter().map(|c| (c, depth + 1)));
    }
    Ok(())
}

fn not_finite(n: f64, ctx: &str) -> JsValue {
    js_err(vec![
        quillmark_core::error::Diagnostic::new(
            quillmark_core::error::Severity::Error,
            format!("{ctx}: {n} is not a number a document can hold"),
        )
        .with_code("runtime::not_finite".to_string())
        .with_hint("Pass a finite number, or `null` for no value.".to_string()),
    ])
}

/// Refuse an object that is not plain, naming it `what`, and a key outside
/// `known`, worded by `refusal`. `serde_wasm_bindgen` looks up the fields a
/// struct declares rather than visiting every key, so it never enforces
/// `deny_unknown_fields`: a misspelled optional key would read as absent. The
/// lookup reaches a non-enumerable key and one up the prototype chain, so the
/// walk takes only a plain object, one whose prototype is `null` or has a
/// `null` prototype itself, and reads every own name of it and of that
/// prototype, but a name `Object.prototype` holds: the prototype is any realm's
/// `Object.prototype` or a null-prototype object of defaults. A value that is
/// not an object passes, for the deserializer to refuse. Object-ness is the
/// deserializer's `typeof` test, not `instanceof Object`, which a
/// null-prototype or cross-realm object fails yet deserializes.
fn reject_unknown_keys(
    value: &JsValue,
    known: &[&str],
    what: &str,
    refusal: impl FnOnce(&str) -> String,
) -> Result<(), JsValue> {
    if !value.is_object() {
        return Ok(());
    }
    // A `Proxy` trap's throw returns rather than unwinding through the verb,
    // which would leave its handle borrowed.
    let unreadable = |err: JsValue| {
        let cause = thrown_message(&err);
        WasmError::from(format!(
            "{what} must be a plain object, not one whose read throws: {cause}"
        ))
        .to_js_value()
    };
    let prototype = |o: &JsValue| js_sys::Reflect::get_prototype_of(o).map_err(unreadable);
    let names = |o: &JsValue| -> Result<Vec<String>, JsValue> {
        Ok(js_sys::Reflect::own_keys(o)
            .map_err(unreadable)?
            .iter()
            .filter_map(|key| key.as_string())
            .collect())
    };
    let proto = prototype(value)?;
    if !proto.is_null() && !prototype(&proto)?.is_null() {
        let passed = if value.is_instance_of::<js_sys::Map>() {
            "a `Map`"
        } else {
            "one inheriting from another object"
        };
        return Err(
            WasmError::from(format!("{what} must be a plain object, not {passed}")).to_js_value(),
        );
    }
    let mut keys = names(value)?;
    if !proto.is_null() {
        let object_proto = prototype(&js_sys::Object::new())?;
        let builtin = names(&object_proto)?;
        keys.extend(names(&proto)?.into_iter().filter(|k| !builtin.contains(k)));
    }
    match keys.into_iter().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(WasmError::from(refusal(&k)).to_js_value()),
        None => Ok(()),
    }
}

fn js_value_to_object(
    value: &JsValue,
    ctx: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, JsValue> {
    match js_value_to_json(value.clone(), ctx)? {
        serde_json::Value::Object(map) => Ok(map),
        _ => Err(WasmError::from(format!("{}: $ext must be a plain object", ctx)).to_js_value()),
    }
}

/// Throws rather than falling back to `undefined`, which reads as "property
/// absent" and crashes callers far from the cause. A `serde_json::Value::Null`
/// crosses as `null`, not `undefined`, so an `Option` that crosses absent is
/// skipped when `None` or declared `| null`. An integer past 2^53 crosses as a
/// `bigint`.
fn serialize_or_throw<T: serde::Serialize + ?Sized>(
    value: &T,
    what: &str,
) -> Result<JsValue, JsValue> {
    crate::error::to_js(value)
        .map_err(|e| WasmError::from(format!("{what}: serialization failed: {e}")).to_js_value())
}

/// [`serialize_or_throw`] for a value crossing as its own declared TypeScript
/// type, under that type's `tsify` serialization config.
#[cfg(feature = "render")]
fn to_ts_or_throw<T: tsify::Tsify + Serialize>(value: &T) -> Result<Ts<T>, JsValue> {
    Ts::from_rust(value).map_err(|e| js_err(e.to_string()))
}

#[cfg(feature = "render")]
fn render_result_to_ts(
    result: quillmark_core::error::RenderResult,
    kinds: &[Option<&str>],
) -> Result<Ts<RenderResult>, JsValue> {
    to_ts_or_throw(&RenderResult {
        artifacts: result.artifacts.into_iter().map(Into::into).collect(),
        warnings: diags(result.warnings),
        output_format: result.output_format.into(),
        regions: quillmark_core::region::regions_to_doc_path(result.regions, kinds)
            .into_iter()
            .map(Into::into)
            .collect(),
    })
}

/// The read direction of [`to_ts_or_throw`].
#[cfg(feature = "render")]
fn from_ts_or_throw<T: tsify::Tsify + serde::de::DeserializeOwned>(
    value: &Ts<T>,
) -> Result<T, JsValue>
where
    T::JsType: Clone,
{
    value.to_rust().map_err(|e| js_err(e.to_string()))
}

/// The render date a host supplies: `today` as `YYYY-MM-DD`, else JavaScript's
/// local date.
fn render_date(today: Option<String>) -> Result<quillmark_core::quill::CalendarDate, JsValue> {
    match today {
        Some(s) => s
            .parse::<quillmark_core::quill::CalendarDate>()
            .map_err(|e| js_err(e.to_string())),
        None => {
            let now = js_sys::Date::new_0();
            quillmark_core::quill::CalendarDate::new(
                now.get_full_year() as i32,
                // `get_month` is 0-based.
                now.get_month() as u8 + 1,
                now.get_date() as u8,
            )
            .ok_or_else(|| {
                WasmError::from("the local clock reads no date".to_string()).to_js_value()
            })
        }
    }
}

/// The render verbs' shared argument read: an absent `options` is the default,
/// and a key outside [`RenderOptions::KEYS`] throws. `date_at` names where the
/// verb takes its render date, for a caller who put `today` among the options.
#[cfg(feature = "render")]
fn render_options_or_throw(
    opts: Option<Ts<RenderOptions>>,
    date_at: &str,
) -> Result<quillmark_core::types::RenderOptions, JsValue> {
    let opts = match opts {
        Some(ts) => {
            reject_unknown_keys(
                &ts.js_value(),
                &RenderOptions::KEYS,
                "render options",
                |k| match k {
                    "today" => format!("render options have unknown key `today`; {date_at}"),
                    _ => format!(
                        "render options have unknown key `{k}`; RenderOptions takes only `{}`",
                        RenderOptions::KEYS.join("`, `")
                    ),
                },
            )?;
            reject_unreadable(&ts.js_value(), "render options")?;
            from_ts_or_throw(&ts)?
        }
        None => RenderOptions::default(),
    };
    Ok(opts.into())
}

fn json_value_to_js(value: Option<serde_json::Value>) -> Result<JsValue, JsValue> {
    match value {
        Some(v) => serialize_or_throw(&v, "ext value"),
        None => Ok(JsValue::UNDEFINED),
    }
}

fn ext_map_to_js(
    map: Option<serde_json::Map<String, serde_json::Value>>,
) -> Result<JsValue, JsValue> {
    json_value_to_js(map.map(serde_json::Value::Object))
}

fn card_to_js(card: &quillmark_core::document::Card) -> Result<JsValue, JsValue> {
    let mut wire = quillmark_core::document::CardWire::from(card);
    wire.body = card.body().to_value_in(quillmark_content::units::Utf16);
    if let Some(title) = &mut wire.title {
        content::payload_out(title);
    }
    for item in &mut wire.payload_items {
        if let quillmark_core::document::PayloadItemWire::Field { value, .. } = item {
            content::payload_out(value);
        }
    }
    serialize_or_throw(&wire, "card")
}

fn js_to_card(value: &JsValue) -> Result<quillmark_core::document::Card, JsValue> {
    // A flat `{ kind, fields }` object fails here rather than yielding an empty
    // card. A payload item is an internally tagged enum, read through
    // `deserialize_any` over every key, so its own deny holds without a walk.
    const KEYS: &[&str] = &[
        "kind",
        "id",
        "quill",
        "title",
        "label",
        "ext",
        "seed",
        "payloadItems",
        "body",
    ];
    reject_unknown_keys(value, KEYS, "card", |k| {
        format!(
            "card has unknown field `{k}`; expected a CardInput \
             {{ kind, payloadItems, body, … }}, where each field is \
             a payload item {{ type: 'field', key, value }}"
        )
    })?;
    reject_unreadable(value, "insertCard")?;
    let mut wire: quillmark_core::document::CardWire =
        serde_wasm_bindgen::from_value(value.clone()).map_err(|e| {
            WasmError::from(format!("card must be a Card object: {e}")).to_js_value()
        })?;
    content::payload_in(&mut wire.body, "insertCard")?;
    if let Some(title) = &mut wire.title {
        content::payload_in(title, "insertCard")?;
    }
    for item in &mut wire.payload_items {
        if let quillmark_core::document::PayloadItemWire::Field { value, .. } = item {
            content::payload_in(value, "insertCard")?;
        }
    }
    quillmark_core::document::Card::try_from(wire).map_err(|e| wire_error_to_js(&e))
}

fn file_tree_from_js_tree(tree: &JsValue) -> Result<quillmark_core::quill::FileTreeNode, JsValue> {
    let entries = js_tree_entries(tree, "quill")?;
    let mut root = quillmark_core::quill::FileTreeNode::Directory {
        files: HashMap::new(),
    };

    for (path, value) in entries {
        let bytes = js_bytes_for_tree_entry(&path, value)?;
        root.insert(
            path.as_str(),
            quillmark_core::quill::FileTreeNode::File { contents: bytes },
        )
        .map_err(|e| {
            WasmError::from(format!("Invalid tree path '{}': {}", path, e)).to_js_value()
        })?;
    }

    Ok(root)
}

/// The attachments a host passes beside a document: none when absent.
#[cfg(feature = "render")]
fn attachments_from_js(
    value: &JsValue,
) -> Result<quillmark_core::attachment::Attachments, JsValue> {
    let mut attachments = quillmark_core::attachment::Attachments::new();
    if value.is_undefined() || value.is_null() {
        return Ok(attachments);
    }
    for (key, bytes) in js_tree_entries(value, "attachments")? {
        let bytes = attachment_bytes(&key, bytes)?;
        attachments
            .insert(key, bytes)
            .map_err(|e| WasmError::from(vec![e.to_diagnostic()]).to_js_value())?;
    }
    Ok(attachments)
}

#[cfg(feature = "render")]
fn attachment_bytes(key: &str, bytes: JsValue) -> Result<Vec<u8>, JsValue> {
    match bytes.dyn_into::<Uint8Array>() {
        Ok(bytes) => Ok(bytes.to_vec()),
        Err(_) => Err(js_err(format!("attachment '{key}' is not a Uint8Array"))),
    }
}

fn js_tree_entries(tree: &JsValue, what: &str) -> Result<Vec<(String, JsValue)>, JsValue> {
    let unreadable = |err: JsValue| {
        let cause = thrown_message(&err);
        WasmError::from(format!("reading the {what} throws: {cause}")).to_js_value()
    };
    if tree.is_instance_of::<js_sys::Map>() {
        let mut entries: Vec<(String, JsValue)> = Vec::new();
        for pair in items_of(tree).map_err(unreadable)?.iter() {
            let pair = Array::from(&pair);
            let path = pair.get(0).as_string().ok_or_else(|| {
                WasmError::from(format!("{what} Map key must be a string")).to_js_value()
            })?;
            let value = pair.get(1);
            entries.push((path, value));
        }
        return Ok(entries);
    }

    if tree.is_object() && !tree.is_null() {
        let pairs = entries_of(tree).map_err(unreadable)?;
        let mut entries: Vec<(String, JsValue)> = Vec::with_capacity(pairs.length() as usize);
        for i in 0..pairs.length() {
            let pair = Array::from(&pairs.get(i));
            let path = pair.get(0).as_string().ok_or_else(|| {
                WasmError::from(format!("{what} object key must be a string")).to_js_value()
            })?;
            entries.push((path, pair.get(1)));
        }
        return Ok(entries);
    }

    Err(WasmError::from(format!(
        "{what} requires a Map<string, Uint8Array> or Record<string, Uint8Array>"
    ))
    .to_js_value())
}

fn js_bytes_for_tree_entry(path: &str, value: JsValue) -> Result<Vec<u8>, JsValue> {
    if !value.is_instance_of::<Uint8Array>() {
        return Err(WasmError::from(format!(
            "Invalid tree entry '{}': expected Uint8Array value",
            path
        ))
        .to_js_value());
    }

    let bytes = value.unchecked_into::<Uint8Array>();
    Ok(bytes.to_vec())
}

#[cfg(feature = "render")]
#[wasm_bindgen(typescript_custom_section)]
const CANVAS_PREVIEW_TS: &'static str = r#"
/**
 * Page dimensions in points (1 pt = 1/72 inch). `pageSize` is for callers that
 * need page geometry up-front, e.g. to lay out a scrollable list of canvases.
 */
export interface PageSize {
    widthPt: number;
    heightPt: number;
}

/** A card slot a widget binds that no card of the document fills. */
export interface VacantSlot {
    card: string;
    ordinal: number;
    field: string;
}

/** The standard face a widget sets its value in. */
export type WidgetFace = "helvetica" | "times" | "courier";

/** One box of a link on a page: a link broken over lines is a box a line. */
export interface PageLink {
    page: number;
    rect: [number, number, number, number];
    target: { kind: "url"; url: string } | { kind: "place"; page: number; x: number; y: number };
}

/** One form widget of the current compile. */
export type Widget = {
    field?: string;
    vacant?: VacantSlot;
    page: number;
    rect: [number, number, number, number];
    tooltip?: string;
} & (
    | { kind: "text"; multiline: boolean; maxLen?: number; face: WidgetFace }
    | { kind: "checkbox"; checked: boolean }
    | { kind: "radio"; option: string; checked: boolean }
    | { kind: "choice"; options: string[]; face: WidgetFace }
    | { kind: "signature" }
);

/** How a widget's drawn appearance sets a string, in points in its own box. */
export interface TextFit {
    size: number;
    x: number;
    baseline: number;
    leading: number;
    lines: string[];
    overflows: boolean;
}
"#;

/// A backend plate-space geometry address → its `DocPath` string, keeping the
/// original when it does not fit the geometry grammar.
#[cfg(feature = "render")]
fn plate_to_docpath(addr: &str, kinds: &[Option<&str>]) -> String {
    quillmark_core::region::plate_addr_to_doc_path(addr, kinds)
        .map(|p| p.to_string())
        .unwrap_or_else(|| addr.to_string())
}

#[cfg(feature = "render")]
impl LiveSession {
    /// Built once per query, never per region.
    fn kinds(&self) -> Vec<Option<&str>> {
        self.card_kinds.iter().map(|k| k.as_deref()).collect()
    }

    /// A `DocPath` address (from a consumer) → its plate-space form for the
    /// backend, keeping the original when it does not parse or place.
    fn docpath_to_plate(&self, addr: &str, kinds: &[Option<&str>]) -> String {
        addr.parse::<quillmark_core::path::DocPath>()
            .ok()
            .and_then(|path| self.inner.plate_addr(&path, kinds))
            .unwrap_or_else(|| addr.to_string())
    }
}

#[cfg(feature = "render")]
#[wasm_bindgen]
impl LiveSession {
    #[wasm_bindgen(getter, js_name = pageCount)]
    pub fn page_count(&self) -> usize {
        self.inner.page_count()
    }

    /// Non-fatal diagnostics of the session's **current compile**, refreshed by
    /// each committed `update`; a failed `update` keeps the last-good compile's.
    /// Also appended to `RenderResult.warnings` on each `render()`.
    #[wasm_bindgen(getter, js_name = warnings, unchecked_return_type = "Diagnostic[]")]
    pub fn warnings(&self) -> Result<JsValue, JsValue> {
        serialize_or_throw(&diags(self.inner.warnings().iter().cloned()), "warnings")
    }

    /// Recompile the session against `doc`: the edit verb of a live preview. The
    /// document compiles through the same pipeline as `open`, then swaps in
    /// transactionally — on throw every read keeps serving the last-good compile
    /// and the session recovers on the next successful `update`. On success,
    /// repaint `dirtyPages ∩ visible`.
    ///
    /// Distinct from [`apply`](Document::apply), which edits a document's
    /// content; this recompiles a document the caller already mutated.
    #[wasm_bindgen(js_name = update)]
    pub fn update(&mut self, doc: &Document) -> Result<Ts<ChangeSet>, JsValue> {
        let cs = self.inner.update(&doc.inner).map_err(js_err)?;
        self.card_kinds = card_kinds_of(&doc.inner);
        to_ts_or_throw(&ChangeSet {
            page_count: cs.page_count,
            dirty_pages: cs.dirty_pages,
        })
    }

    /// Supply `bytes` under `key` and recompile, as `update` does. Bytes
    /// already under `key` are replaced; a key that is not an attachment key
    /// throws `image::invalid_key`.
    #[wasm_bindgen(js_name = attach)]
    pub fn attach(
        &mut self,
        key: String,
        #[wasm_bindgen(unchecked_param_type = "Uint8Array")] bytes: JsValue,
    ) -> Result<Ts<ChangeSet>, JsValue> {
        let bytes = attachment_bytes(&key, bytes)?;
        let cs = self.inner.attach(key, bytes).map_err(js_err)?;
        to_ts_or_throw(&ChangeSet {
            page_count: cs.page_count,
            dirty_pages: cs.dirty_pages,
        })
    }

    #[wasm_bindgen(js_name = render)]
    pub fn render(&self, opts: Option<Ts<RenderOptions>>) -> Result<Ts<RenderResult>, JsValue> {
        let rust_opts = render_options_or_throw(
            opts,
            "a session renders on the date it opened with: engine.open(quill, doc, today)",
        )?;

        let result = self.inner.render_in(&rust_opts, Utf16).map_err(js_err)?;
        render_result_to_ts(result, &self.kinds())
    }

    /// Schema-field geometry for this compiled session: each piece of generated
    /// ink's **first placement** (one region per page it touches) plus claim and
    /// widget regions, keyed on the canonical `DocPath` address. A
    /// field may appear more than once, so group by `field` (see `FieldRegion`).
    /// A session-level query: no render, no byte artifact. The click direction is
    /// `fieldAt`. Empty for backends that place no schema fields.
    #[wasm_bindgen(js_name = regions, unchecked_return_type = "FieldRegion[]")]
    pub fn regions(&self) -> Result<JsValue, JsValue> {
        let regions: Vec<FieldRegion> = quillmark_core::region::regions_to_doc_path(
            self.inner.regions_in(Utf16),
            &self.kinds(),
        )
        .into_iter()
        .map(Into::into)
        .collect();
        serialize_or_throw(&regions, "regions")
    }

    /// Every link the current compile draws, in page order, each page's in
    /// paint order.
    #[wasm_bindgen(js_name = links, unchecked_return_type = "PageLink[]")]
    pub fn links(&self) -> Result<JsValue, JsValue> {
        serialize_or_throw(&self.inner.links(), "links")
    }

    /// Every form widget of the current compile, bound or not, in the order
    /// `fit` indexes. `field` is the canonical `DocPath` address; a widget
    /// bound to a card slot the document does not fill carries `vacant` in its
    /// place. Empty for a backend whose preview does not draw its widgets'
    /// values.
    #[wasm_bindgen(js_name = widgets, unchecked_return_type = "Widget[]")]
    pub fn widgets(&self) -> Result<JsValue, JsValue> {
        let widgets =
            quillmark_core::widget::widgets_to_doc_path(self.inner.widgets(), &self.kinds());
        serialize_or_throw(&widgets, "widgets")
    }

    /// How widget `index` of `widgets()` would set `text`, by the layout that
    /// draws its appearance. `undefined` for an index out of range and for a
    /// widget that draws no text.
    #[wasm_bindgen(js_name = fit, unchecked_return_type = "TextFit | undefined")]
    pub fn fit(&self, index: usize, text: &str) -> Result<JsValue, JsValue> {
        match self.inner.fit(index, text) {
            Some(fit) => serialize_or_throw(&fit, "fit"),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// The whole-field highlight boxes for `field`: one union rect per page over
    /// the field's `span`-bearing content segments, the union `regions()` leaves
    /// derived. **Content only**: a field placed solely as a scalar's ink, a
    /// claim or a bound widget carries no `span` and returns `[]`, its box being
    /// a single `regions()` rect. Reflects the current compile.
    #[wasm_bindgen(js_name = fieldBoxes, unchecked_return_type = "FieldRegion[]")]
    pub fn field_boxes(&self, field: &str) -> Result<JsValue, JsValue> {
        let kinds = self.kinds();
        let plate = self.docpath_to_plate(field, &kinds);
        let boxes: Vec<FieldRegion> = quillmark_core::region::regions_to_doc_path(
            self.inner.field_boxes_in(&plate, Utf16),
            &kinds,
        )
        .into_iter()
        .map(Into::into)
        .collect();
        serialize_or_throw(&boxes, "fieldBoxes")
    }

    /// Each address the current compile fills that a reader could want to
    /// click, and the `DocPath` of the region reaching it: the address itself,
    /// the nearest enclosing one a region carries (a row claim reaching its
    /// cells), or `undefined` where no click does. Reflects the current compile.
    #[wasm_bindgen(js_name = coverage, unchecked_return_type = "FieldCoverage[]")]
    pub fn coverage(&self) -> Result<JsValue, JsValue> {
        let kinds = self.kinds();
        let to_doc = |addr: String| {
            quillmark_core::region::plate_addr_to_doc_path(&addr, &kinds)
                .map_or(addr, |path| path.to_string())
        };
        let coverage: Vec<crate::types::FieldCoverage> = self
            .inner
            .coverage()
            .into_iter()
            .map(|c| crate::types::FieldCoverage {
                field: to_doc(c.field),
                covered_by: c.covered_by.map(to_doc),
            })
            .collect();
        serialize_or_throw(&coverage, "coverage")
    }

    /// The schema field whose content is under a point on `page`: the `DocPath`
    /// address to focus in the editor, or `undefined` off any field's ink.
    /// `x`/`y` are PDF points with a **bottom-left** origin, the same space as
    /// `FieldRegion.rect`. A pointer event reports CSS pixels, so divide by the
    /// CSS px per point the page is shown at, `k = canvas.clientWidth /
    /// pageWidthPt`, not by `paint`'s `scale`, which carries `devicePixelRatio`:
    /// `x = e.offsetX / k`, `y = pageHeightPt - e.offsetY / k`.
    /// Unlike `regions()`, *every* placement answers, not just the first.
    ///
    /// `tolPt` is how far off the ink a click still counts, in the same points,
    /// and defaults to `0` — exact. Convert the pointer slack a surface wants
    /// from CSS pixels by the same `k` (`slackPx / k`), so it stays the same
    /// size under the cursor as the page zooms. The nearest placement answers,
    /// so raising it only fills a miss.
    #[wasm_bindgen(js_name = fieldAt)]
    pub fn field_at(&self, page: usize, x: f32, y: f32, tol_pt: Option<f32>) -> Option<String> {
        self.inner
            .field_at(page, x, y, tol_pt.unwrap_or(0.0))
            .map(|f| plate_to_docpath(&f, &self.kinds()))
    }

    /// A point → **content position**: the field *and* a UTF-16 offset into
    /// its `Content`, for placing a caret or mapping a selection into the content
    /// model, or `undefined` off all content ink. `x`/`y`/`tolPt` are PDF
    /// points, bottom-left origin, as in `fieldAt`. The offset is cluster-exact
    /// and degrades to the containing segment's start on origin-less ink.
    ///
    /// `tolPt` earns the most here: the leading between two lines lies inside a
    /// paragraph and on no glyph, and under `tolPt` such a point takes the
    /// nearer line.
    #[wasm_bindgen(js_name = positionAt)]
    pub fn position_at(
        &self,
        page: usize,
        x: f32,
        y: f32,
        tol_pt: Option<f32>,
    ) -> Result<Option<Ts<ContentHit>>, JsValue> {
        self.inner
            .position_at_in(page, x, y, tol_pt.unwrap_or(0.0), Utf16)
            .map(|mut hit| {
                hit.field = plate_to_docpath(&hit.field, &self.kinds());
                to_ts_or_throw(&ContentHit::from(hit))
            })
            .transpose()
    }

    /// A content position → **caret rect**, the reverse of `positionAt`: the box
    /// to draw a caret at, in the same bottom-left PDF-point space as
    /// `FieldRegion.rect`, its `span` collapsed to `[pos, pos]`. `pos` is a
    /// UTF-16 offset into the field's `Content`. `undefined` when the field
    /// places no tracked content, the offset falls inside a character, or it
    /// maps to no drawn glyph.
    #[wasm_bindgen(js_name = locate)]
    pub fn locate(&self, field: &str, pos: usize) -> Result<Option<Ts<FieldRegion>>, JsValue> {
        let kinds = self.kinds();
        let plate = self.docpath_to_plate(field, &kinds);
        self.inner
            .locate_in(&plate, pos, Utf16)
            .map(|mut r| {
                r.field = plate_to_docpath(&r.field, &kinds);
                to_ts_or_throw(&FieldRegion::from(r))
            })
            .transpose()
    }

    /// Page dimensions in points (1 pt = 1/72 inch). Throws if `page` is out of
    /// range, which a zero-page compile makes true of every index.
    #[wasm_bindgen(js_name = pageSize, unchecked_return_type = "PageSize")]
    pub fn page_size(&self, page: usize) -> Result<JsValue, JsValue> {
        let (width_pt, height_pt) = self
            .inner
            .page_size_pt(page)
            .ok_or_else(|| self.page_oob_error("pageSize", page))?;
        serialize_or_throw(
            &PageSize {
                width_pt,
                height_pt,
            },
            "pageSize",
        )
    }

    /// Paint `page` into a `CanvasRenderingContext2D` or
    /// `OffscreenCanvasRenderingContext2D` at `scale` backing-store pixels per
    /// point, reduced where it must be to keep both sides within
    /// `MAX_RASTER_SIDE` (16384 px). The painter owns `canvas.width`/`height`;
    /// consumers own `canvas.style.*`.
    ///
    /// `put_image_data` writes the whole backing store, bypassing the 2D
    /// context's transform, `globalAlpha`, and clip, so each visible page needs
    /// its own `<canvas>`: no compositing, sub-rect, or transform reaches through
    /// this call.
    ///
    /// Throws if `page` is out of range, `ctx` is the wrong type, or `scale` is
    /// not finite and positive or is under `f32::MIN_POSITIVE`
    /// (`backend::invalid_raster_scale`).
    #[wasm_bindgen(js_name = paint)]
    pub fn paint(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D"
        )]
        ctx: JsValue,
        page: usize,
        scale: f64,
    ) -> Result<(), JsValue> {
        let canvas_ctx = CanvasCtx::from_js(&ctx)?;

        let (width_pt, height_pt) = self
            .inner
            .page_size_pt(page)
            .ok_or_else(|| self.page_oob_error("paint", page))?;

        let scale =
            quillmark_core::backend::canvas_scale(scale, width_pt, height_pt).map_err(js_err)?;

        // `page_size_pt(page)` answered, so the page is in range and a raster is
        // owed; a `None` here is a backend bug.
        let (pixel_w, pixel_h, mut rgba) = self
            .inner
            .render_rgba(page, scale)
            .map_err(js_err)?
            .ok_or_else(|| {
                WasmError::from(format!(
                    "paint: backend '{}' returned no raster for page {page}, which is in \
                     range (pageCount={})",
                    self.backend_id,
                    self.inner.page_count()
                ))
                .to_js_value()
            })?;

        canvas_ctx.set_canvas_dims(pixel_w, pixel_h)?;

        let img = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
            wasm_bindgen::Clamped(rgba.as_mut_slice()),
            pixel_w,
            pixel_h,
        )
        .map_err(|e| {
            WasmError::from(format!("paint: ImageData construction failed: {:?}", e)).to_js_value()
        })?;
        canvas_ctx.put_image_data(&img)
    }
}

#[cfg(feature = "render")]
impl LiveSession {
    fn page_oob_error(&self, op: &str, page: usize) -> JsValue {
        WasmError::from(format!(
            "{op}: page index {page} out of range (pageCount={})",
            self.inner.page_count()
        ))
        .to_js_value()
    }
}

#[cfg(feature = "render")]
enum CanvasCtx<'a> {
    OnScreen(&'a web_sys::CanvasRenderingContext2d),
    OffScreen(&'a web_sys::OffscreenCanvasRenderingContext2d),
}

#[cfg(feature = "render")]
impl<'a> CanvasCtx<'a> {
    fn from_js(ctx: &'a JsValue) -> Result<Self, JsValue> {
        if let Some(c) = ctx.dyn_ref::<web_sys::CanvasRenderingContext2d>() {
            return Ok(Self::OnScreen(c));
        }
        if let Some(c) = ctx.dyn_ref::<web_sys::OffscreenCanvasRenderingContext2d>() {
            return Ok(Self::OffScreen(c));
        }
        Err(WasmError::from(
            "paint: ctx must be CanvasRenderingContext2D or OffscreenCanvasRenderingContext2D",
        )
        .to_js_value())
    }

    fn set_canvas_dims(&self, width: u32, height: u32) -> Result<(), JsValue> {
        match self {
            Self::OnScreen(c) => {
                let canvas = c.canvas().ok_or_else(|| {
                    WasmError::from("paint: rendering context has no associated <canvas> element")
                        .to_js_value()
                })?;
                canvas.set_width(width);
                canvas.set_height(height);
            }
            Self::OffScreen(c) => {
                let canvas = c.canvas();
                canvas.set_width(width);
                canvas.set_height(height);
            }
        }
        Ok(())
    }

    fn put_image_data(&self, img: &web_sys::ImageData) -> Result<(), JsValue> {
        match self {
            Self::OnScreen(c) => c.put_image_data(img, 0.0, 0.0),
            Self::OffScreen(c) => c.put_image_data(img, 0.0, 0.0),
        }
    }
}

#[cfg(feature = "render")]
#[derive(Serialize)]
struct PageSize {
    #[serde(rename = "widthPt")]
    width_pt: f32,
    #[serde(rename = "heightPt")]
    height_pt: f32,
}

/// The files Typst's own tooling needs to compile `quill`'s plate against
/// `doc`'s data on `today`, with `engine`'s font library under `fonts/`:
/// `typst watch --root QUILL --package-path DIR/packages --font-path
/// DIR/fonts`. Each of `attachments` a render would draw lands in the
/// helper package, and each image it would not draw warns as a render warns.
/// Under `standalone` the quill's own files are laid beside them, so the
/// directory compiles with Typst alone. Throws
/// `typst::wrong_backend` for a quill of another backend, and each plate
/// refusal a render raises.
#[cfg(feature = "render")]
#[wasm_bindgen(js_name = typstWorkspace)]
pub fn typst_workspace(
    engine: &Engine,
    quill: &Quill,
    doc: &Document,
    standalone: Option<bool>,
    today: Option<String>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "Map<string, Uint8Array> | Record<string, Uint8Array>"
    )]
    attachments: JsValue,
) -> Result<Ts<TypstWorkspace>, JsValue> {
    let attachments = attachments_from_js(&attachments)?;
    let workspace = quillmark::typst::workspace(
        &engine.inner,
        &quill.inner,
        &doc.inner,
        render_date(today)?,
        &attachments,
        standalone.unwrap_or(false),
    )
    .map_err(js_err)?;
    to_ts_or_throw(&TypstWorkspace {
        files: workspace
            .files
            .into_iter()
            .map(|(path, bytes)| {
                let path = path
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                (path, serde_bytes::ByteBuf::from(bytes))
            })
            .collect(),
        plate_file: workspace.plate_file,
        warnings: diags(workspace.warnings),
    })
}
