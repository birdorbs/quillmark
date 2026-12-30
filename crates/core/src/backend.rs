//! The seam between core and an output backend.

use crate::attachment::Attachments;
use crate::error::{Diagnostic, RenderError, RenderResult};
use crate::link::PageLink;
use crate::plate::Plate;
use crate::quill::{BlockConstruct, CalendarDate, FieldSchema, FieldType, Quill, Shape};
use crate::region::{ContentHit, RenderedRegion};
use crate::types::{OutputFormat, RenderOptions};
use crate::widget::{TextFit, Widget};

/// An output backend: what turns a document typed by its quill into a rendered one.
///
/// A backend answers with values. [`compiler`](Self::compiler) reads the quill
/// once, [`Compiler::compile`] turns one [`Plate`] into a [`Compiled`],
/// and [`LiveSession`](crate::session::LiveSession) owns everything between compiles: which compile is
/// served, the attachments, and what an edit changed. So a backend holds no
/// session state and cannot get it wrong.
/// [`LiveSession::open`](crate::session::LiveSession::open) puts one to work.
///
/// An engine starts with the built-in backends, and a host adds others.
pub trait Backend: Send + Sync + std::fmt::Debug {
    /// The backend identifier, e.g. `"typst"`: what a quill's `backend:` names,
    /// so one a quill can spell, a `snake_case` word.
    fn id(&self) -> &str;

    /// The formats a compile renders to, never none: the first is what a render
    /// naming no format gets.
    fn supported_formats(&self) -> &[OutputFormat];

    /// The content constructs the backend typesets nothing for, empty when it
    /// draws them all. The session warns of each one a document holds, under
    /// [`DECLINED_CONSTRUCT`], so name every one the output will lack.
    ///
    /// [`Quill::validate`] runs with no backend at hand and reads the built-in
    /// backends' [`declines`] alone, so another backend's declines are told by a
    /// session and a render, not by a validation.
    fn declines(&self) -> &[BlockConstruct];

    /// Why the backend cannot render `declared`, or `None` where it can. A
    /// refusal fails the quill, so what a backend accepts here it renders.
    ///
    /// Match [`Declared`] and the [`FieldType`] inside it with no wildcard: a
    /// new one then stops the build until the backend answers for it.
    ///
    /// Loading a quill asks the built-in backends' [`refuses`] table, since it
    /// runs with no backend at hand. Another backend is asked when a session
    /// opens.
    fn refuses(&self, declared: Declared<'_>) -> Option<Refusal>;

    /// Read what every compile of `source` shares, compiling nothing.
    ///
    /// The backend pulls whatever static inputs it needs straight from
    /// `source`. There is no universal "template" input: a plate is one
    /// backend's private notion, read by that backend from its own files. What
    /// a host supplies, such as fonts, the backend takes at its construction.
    ///
    /// Loading checks the keys of a built-in backend's `Quill.yaml` section
    /// alone, so another backend refuses here a key it does not read.
    fn compiler(&self, source: &Quill) -> Result<Box<dyn Compiler>, RenderError>;

    /// The text faces a `font_family` mark may set in a session of
    /// `source`: the host library's. None for a backend that reads no fonts.
    fn font_faces(&self, source: &Quill) -> Vec<FontFace> {
        let _ = source;
        Vec::new()
    }
}

/// Something a quill's `schema:` declares, which a backend renders or refuses
/// ([`Backend::refuses`]).
#[derive(Debug, Clone, Copy)]
pub enum Declared<'q> {
    /// A field at any depth. A container is asked about before what it
    /// contains, and a refused one answers for all of it. The members a matrix
    /// holds or a document adds are part of the matrix.
    Field(&'q FieldSchema),
    /// A `title:` on the document card or on a card kind.
    Title,
    /// A `body:` on the document card or on a card kind.
    Body,
    /// The document's `bibliography:`.
    Bibliography,
    /// Any card kind at all.
    CardKinds,
}

/// A backend's answer for a declaration it cannot render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    /// What the backend does instead, the predicate that completes "but the
    /// `<id>` backend …", with no full stop.
    pub why: &'static str,
    /// What the quill's author can write instead, as sentences.
    pub hint: &'static str,
}

/// What one compile reads: the document's half of the input, whole every time.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CompileInput<'a> {
    /// The document, typed by its quill: every value the compile may read, each
    /// with its type and its addresses.
    pub plate: &'a Plate<'a>,
    /// The bytes the plate's image references name. A backend that draws no
    /// images ignores them.
    pub attachments: &'a Attachments,
    /// The render date, which `plate` was built with. A backend whose plates can
    /// ask for the date answers with it.
    pub today: CalendarDate,
}

impl<'a> CompileInput<'a> {
    pub fn new(plate: &'a Plate<'a>, attachments: &'a Attachments, today: CalendarDate) -> Self {
        Self {
            plate,
            attachments,
            today,
        }
    }
}

/// One quill, ready to compile documents of it.
///
/// `&mut` is for what makes the next compile cheap, such as parsed fonts or a
/// previous raster. It never shows: the same input compiles to the same
/// [`Compiled`] whatever came before it, failures included.
///
/// A compile is synchronous and reads its input alone: it fetches nothing and
/// calls back to no host.
pub trait Compiler: Send + Sync + 'static {
    fn compile(&mut self, input: CompileInput<'_>) -> Result<Box<dyn Compiled>, RenderError>;

    /// The non-fatal diagnostics of reading the quill, which hold for every
    /// compile. The session lists them ahead of each compile's own, and on the
    /// error of a first compile, which leaves no session to serve them.
    fn warnings(&self) -> &[Diagnostic] {
        &[]
    }
}

/// One compile of one document, immutable: a later compile, or a failed one,
/// changes nothing it answers.
pub trait Compiled: Send + Sync + 'static {
    /// The document as `format`, one of [`Backend::supported_formats`]: the
    /// session has settled `opts.output_format`, its default and its refusal.
    /// Regions and [`warnings`](Self::warnings) are the session's to add; a
    /// backend returns the warnings of this export alone.
    fn render(
        &self,
        format: OutputFormat,
        opts: &RenderOptions,
    ) -> Result<RenderResult, RenderError>;

    /// The compile's non-fatal diagnostics.
    fn warnings(&self) -> &[Diagnostic] {
        &[]
    }

    /// The compile laid out as pages, or `None` for a backend whose output has
    /// none: a session over it counts no pages, paints nothing and places no
    /// fields.
    fn pages(&self) -> Option<&dyn Pages> {
        None
    }
}

/// A compile's pages: what a preview paints, and where its fields landed.
///
/// One coordinate space serves every member: PDF points, 1/72", from the page's
/// **bottom-left** corner. A backend drawing on a page whose own coordinates
/// start elsewhere (a PDF background with a `/CropBox` or a translated
/// `/MediaBox`) answers relative to that corner.
///
/// The members past [`rgba`](Self::rgba) place schema fields. Each defaults to
/// placing none, and one added later will too.
pub trait Pages {
    fn count(&self) -> usize;

    /// A fingerprint of `page`'s visible content: equal to the same page's in
    /// another compile of this [`Compiler`] when the two draw alike, and
    /// different when they do not. The session diffs it into
    /// [`ChangeSet::dirty_pages`](crate::session::ChangeSet::dirty_pages), so
    /// hashing what draws no ink repaints pages for nothing. `page` is below
    /// [`count`](Self::count).
    fn digest(&self, page: usize) -> u128;

    /// Page dimensions, `Some` for every `page` below [`count`](Self::count).
    fn size_pt(&self, page: usize) -> Option<(f32, f32)>;

    /// Render `page` to a non-premultiplied RGBA8 buffer at `scale`× the natural
    /// 72-ppi size, returning `(width_px, height_px, rgba)` (row-major, `w*h*4`
    /// bytes). `Some` for every `page` below [`count`](Self::count).
    ///
    /// A `Some` result is a **complete** raster: every piece of page content is
    /// already in the pixels, and [`regions`](Self::regions) is overlay, never a
    /// compositing input.
    ///
    /// A scale the page cannot be rasterized at is the `Err`: run it through
    /// [`check_raster`], which every raster path shares, and allocate the raster
    /// at [`raster_size`], the size that check counts.
    fn rgba(&self, page: usize, scale: f32) -> Result<Option<(u32, u32, Vec<u8>)>, RenderError>;

    /// Schema-field geometry: [`RenderedRegion`]s keyed on the quill schema
    /// address each field carries, computed with no rasterization and no byte
    /// artifact.
    ///
    /// Emit each piece of generated ink's **first placement** (one region per
    /// page it touches, a content field's per segment), each marker claim's
    /// extent, and one region per bound widget, so `field` is not unique in the
    /// result. Order deterministically: widget regions first, then the rest in
    /// (page, field, placement) order.
    fn regions(&self) -> Vec<RenderedRegion> {
        Vec::new()
    }

    /// The schema field whose content is under a point, or within `tol` points
    /// of one: the forward (click → field) direction of the region system.
    /// Unlike [`regions`](Self::regions), *every* placement should answer: one
    /// concrete point identifies one drawn item.
    ///
    /// `tol` is the slack a pointer misses the ink by, derived by the caller from
    /// the scale it drew the page at; the nearest placement within it answers, so
    /// zero is exact containment and widening never unseats a resolved answer.
    ///
    /// The default hit-tests [`regions`](Self::regions), which is complete only
    /// for a backend whose regions enumerate every placement. A backend that
    /// emits first-placement-only content must override this with a real
    /// document hit-test, or clicks on unenumerated placements dead-end.
    ///
    /// A tie goes to the last of [`regions`](Self::regions), the later-painted
    /// placement. That order lists widgets before content, so a backend placing
    /// both lanes overrides this to hand a widget the tie, as the Typst backend
    /// does.
    fn field_at(&self, page: usize, x: f32, y: f32, tol: f32) -> Option<String> {
        let regions = self.regions();
        crate::region::nearest_region(&regions, page, x, y, tol).map(|(_, r)| r.field.clone())
    }

    /// A point → **content position** in a content field: the fine-grained
    /// twin of [`field_at`](Self::field_at) (which answers with the field
    /// alone). Returns the field plus a scalar offset into its `Content`,
    /// cluster-exact and degrading to the containing segment's start on
    /// origin-less ink (see [`ContentHit`]). `None` past `tol` from all content
    /// ink, or on a scalar/widget (no content address).
    fn position_at(&self, _page: usize, _x: f32, _y: f32, _tol: f32) -> Option<ContentHit> {
        None
    }

    /// A content position → **caret rect** in a content field: the reverse of
    /// [`position_at`](Self::position_at). `pos` is a scalar offset into `field`'s
    /// `Content`; the returned [`RenderedRegion`] is the box of the glyph the
    /// caret sits at, page-indexed, with `span` collapsed to `[pos, pos]`.
    /// `None` when `field` places no tracked content or `pos` maps to no drawn
    /// glyph.
    fn locate(&self, _field: &str, _pos: usize) -> Option<RenderedRegion> {
        None
    }

    /// Every link the pages draw, in page order, each page's in paint order. A
    /// target the backend cannot place is left out.
    fn links(&self) -> Vec<PageLink> {
        Vec::new()
    }

    /// Every form widget, bound or not, `field` in plate space as
    /// [`regions`](Self::regions) keys it. The order is stable across compiles
    /// of one [`Compiler`] and is what [`fit`](Self::fit) indexes. A backend
    /// whose raster draws its widgets' values overrides this.
    fn widgets(&self) -> Vec<Widget> {
        Vec::new()
    }

    /// How widget `index` of [`widgets`](Self::widgets) would set `text`, by
    /// the layout that draws its appearance. `None` for an index out of range
    /// and for a widget that draws no text.
    fn fit(&self, _index: usize, _text: &str) -> Option<TextFit> {
        None
    }
}

/// One face a session sets text in, with what an editor needs to draw text
/// in it: its family, its variant, and the file holding it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFace {
    /// The typographic family, as the face spells it.
    pub family: String,
    /// The CSS weight, 100 to 900.
    pub weight: u16,
    /// `normal`, `italic` or `oblique`.
    pub style: &'static str,
    /// The face's index in `data`, a collection when it is past 0.
    pub index: u32,
    /// The font file.
    pub data: std::sync::Arc<[u8]>,
}

/// The refusal of a format outside a backend's
/// [`Backend::supported_formats`], under `backend::format_not_supported`.
/// `backend` names the backend in the message; `supported` becomes the hint.
pub(crate) fn unsupported_format(
    format: OutputFormat,
    backend: &str,
    supported: &[OutputFormat],
) -> RenderError {
    RenderError::coded_hint(
        "backend::format_not_supported",
        format!("{format} is not supported by the {backend} backend"),
        format!(
            "supported formats: {}",
            supported
                .iter()
                .map(OutputFormat::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )
}

/// The diagnostic code a backend's own declined construct rides.
pub const DECLINED_CONSTRUCT: &str = "backend::declined_construct";

/// The constructs the built-in backend `id` typesets nothing for: the one table
/// its [`Backend::declines`] and [`Quill::validate`] both read, so the two
/// cannot disagree. An id the table does not name declines nothing.
pub fn declines(id: &str) -> &'static [BlockConstruct] {
    match id {
        "typst" => &[],
        "acroform" => BlockConstruct::ALL,
        _ => &[],
    }
}

/// Why the built-in backend `id` cannot render `declared`: the one table its
/// [`Backend::refuses`] and the loading of a quill both read. An id the table
/// does not name refuses nothing here; its backend answers when a session
/// opens.
pub fn refuses(id: &str, declared: Declared<'_>) -> Option<Refusal> {
    match id {
        "typst" => typst_refuses(declared),
        "acroform" => acroform_refuses(declared),
        _ => None,
    }
}

fn typst_refuses(declared: Declared<'_>) -> Option<Refusal> {
    match declared {
        Declared::Title | Declared::Body | Declared::Bibliography | Declared::CardKinds => None,
        Declared::Field(field) => match &field.r#type {
            FieldType::Number
            | FieldType::Integer
            | FieldType::Boolean
            | FieldType::Array
            | FieldType::Object
            | FieldType::Date
            | FieldType::DateTime
            | FieldType::RichText { .. }
            | FieldType::Text { .. }
            | FieldType::Enum { .. }
            | FieldType::Matrix { .. }
            | FieldType::Image => None,
        },
    }
}

fn acroform_refuses(declared: Declared<'_>) -> Option<Refusal> {
    const TYPED: &str = "Declare it `text` (`shape: lines` for a box of several lines), `date`, \
                         or an array of one-line `text`.";
    const TYPST: &str = "Render the quill with the typst backend.";
    let (why, hint) = match declared {
        Declared::CardKinds => (
            "fills one fixed form from the document card's fields",
            "Declare the fields under `document`, one per box, or render the quill with the \
             typst backend.",
        ),
        Declared::Body => (
            "fills a fixed form, which has no box for prose",
            "Drop `body:`, or bind the prose to a `text` field with `shape: lines`.",
        ),
        Declared::Title => (
            "fills a fixed form from the document card's fields",
            "Declare the title as a one-line `text` field bound to a box. A `title:` of text is \
             read as the label.",
        ),
        Declared::Bibliography => (
            "fills a fixed form, which has no place for a list of works",
            TYPST,
        ),
        Declared::Field(field) => match &field.r#type {
            FieldType::RichText { .. } | FieldType::DateTime => (
                "fills a box with typed text, which holds no such value",
                TYPED,
            ),
            FieldType::Array => match field.items.as_deref().map(|items| &items.r#type) {
                Some(FieldType::Text { shape: Shape::Line } | FieldType::Object) => return None,
                Some(
                    FieldType::Text {
                        shape: Shape::Lines | Shape::Blocks,
                    }
                    | FieldType::RichText { .. }
                    | FieldType::Number
                    | FieldType::Integer
                    | FieldType::Boolean
                    | FieldType::Date
                    | FieldType::DateTime
                    | FieldType::Enum { .. }
                    | FieldType::Matrix { .. }
                    | FieldType::Image
                    | FieldType::Array,
                )
                | None => (
                    "fills a box with typed text, which holds no array whose items are not \
                     one-line `text`",
                    TYPED,
                ),
            },
            FieldType::Image => ("fills a fixed form and draws no pictures", TYPST),
            FieldType::Matrix { open: true, .. } => (
                "fills a fixed form and has no widget for an item `open: true` lets a document \
                 add",
                "Drop `open: true`, or render the quill with the typst backend.",
            ),
            FieldType::Matrix { open: false, .. }
            | FieldType::Text { .. }
            | FieldType::Number
            | FieldType::Integer
            | FieldType::Boolean
            | FieldType::Object
            | FieldType::Date
            | FieldType::Enum { .. } => return None,
        },
    };
    Some(Refusal { why, hint })
}

/// The keys the backend `id` reads from its own `Quill.yaml` section, the
/// top-level one named `id`. Loading refuses any other key there as
/// `quill::unknown_backend_key`, so a key becomes valid only once its backend
/// reads it.
///
/// `None` for an id the table does not name: no build of Quillmark renders
/// it, so its section loads unchecked and a render refuses the id itself as
/// `engine::backend_not_found`.
pub fn config_keys(id: &str) -> Option<&'static [&'static str]> {
    match id {
        "typst" => Some(&["plate_file"]),
        "acroform" => Some(&[]),
        _ => None,
    }
}

/// The hint naming what the backend `id` reads from its section, or `None`
/// for an id [`config_keys`] does not name.
fn config_keys_hint(id: &str) -> Option<String> {
    config_keys(id).map(|keys| match keys {
        [] => format!("The {id} backend reads no keys; delete the '{id}' section."),
        _ => format!("Valid keys under '{id}' are: {}.", keys.join(", ")),
    })
}

/// The load error for `key` in the backend `id`'s section, a key outside its
/// [`config_keys`].
pub(crate) fn unknown_config_key(id: &str, key: &str) -> crate::error::Diagnostic {
    let hint = match (id, key) {
        ("typst", "packages") => Some(
            "Quillmark never downloads a package: vendor each one under `packages/<dir>/` \
             with its `typst.toml`, and delete `typst.packages`."
                .to_string(),
        ),
        _ => config_keys_hint(id),
    };
    let diag = crate::error::Diagnostic::new(
        crate::error::Severity::Error,
        format!("Unknown key '{key}' in '{id}:' section"),
    )
    .with_code("quill::unknown_backend_key".to_string())
    .with_arg("backend", id.into())
    .with_arg("key", key.into());
    match hint {
        Some(hint) => diag.with_hint(hint),
        None => diag,
    }
}

/// The load error for a backend `id` section that is a scalar or a sequence.
pub(crate) fn invalid_config_section(id: &str) -> crate::error::Diagnostic {
    let diag = crate::error::Diagnostic::new(
        crate::error::Severity::Error,
        format!("'{id}' section must be an object (mapping of its keys)"),
    )
    .with_code("quill::invalid_backend_section".to_string());
    match config_keys_hint(id) {
        Some(hint) => diag.with_hint(hint),
        None => diag,
    }
}

/// The warning a backend owes a content field holding a construct it typesets
/// nothing for: `count` of `construct` in the field `path` anchors, from
/// `backend`. One diagnostic per (field, construct), so a producer that sees
/// every occurrence at once collapses them into `count`. Non-fatal: the content
/// stores and round-trips, and it is the page that will not carry it.
pub fn declined_construct(
    backend: &str,
    construct: crate::quill::BlockConstruct,
    count: usize,
    path: &crate::path::DocPath,
) -> crate::error::Diagnostic {
    crate::error::Diagnostic::new(
        crate::error::Severity::Warning,
        format!(
            "the {backend} backend does not typeset {}: {count} in this field \
             will not reach the page",
            plural(construct, count)
        ),
    )
    .with_code(DECLINED_CONSTRUCT.to_string())
    .with_path(path.to_string())
    .with_args(crate::error::diag_args! {
        "backend" => backend,
        "construct" => construct.as_str(),
        "count" => count,
    })
}

/// One [`declined_construct`] per content value of `plate` and construct of
/// `declined` it holds, in the order of [`Plate::contents`].
pub(crate) fn declined_constructs(
    backend: &str,
    declined: &[BlockConstruct],
    plate: &Plate<'_>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if declined.is_empty() {
        return diags;
    }
    for at in plate.contents() {
        let counts = BlockConstruct::tally(at.content);
        for &construct in declined {
            let count = counts[construct as usize];
            if count > 0 {
                diags.push(declined_construct(backend, construct, count, at.path));
            }
        }
    }
    diags
}

/// English enough for Quillmark's own sentence; a consumer wording this
/// itself reads `construct` and `count` off `args` instead.
fn plural(construct: BlockConstruct, count: usize) -> String {
    let (one, name) = match construct {
        BlockConstruct::Heading => ("a", "heading"),
        BlockConstruct::Rule => ("a", "horizontal rule"),
        BlockConstruct::Code => ("a", "code block"),
        BlockConstruct::List => ("a", "list"),
        BlockConstruct::Quote => ("a", "block quote"),
        BlockConstruct::Table => ("a", "table"),
        BlockConstruct::Image => ("an", "image"),
        BlockConstruct::Footnote => ("a", "footnote"),
        BlockConstruct::Math => ("an", "equation"),
        BlockConstruct::Figure => ("a", "figure"),
        BlockConstruct::Reference => ("a", "reference"),
    };
    if count == 1 {
        format!("{one} {name}")
    } else {
        format!("{name}s")
    }
}

/// The pixel ceiling on either side of one rasterized page, shared by every
/// raster path so a caller meets one number.
///
/// It is the floor across browser canvas limits (~32k a side on Chrome and
/// Firefox, 16k on Safari), and it bounds one page's RGBA buffer at 1 GiB: a quarter of wasm32's whole address
/// space, and far under the size at which the rasterizers' own dimension
/// arithmetic wraps.
pub const MAX_RASTER_SIDE: u32 = 16_384;

fn invalid_raster_scale(message: String, hint: impl Into<String>) -> RenderError {
    RenderError::coded_hint("backend::invalid_raster_scale", message, hint)
}

/// Device pixels per point for a raster render at `ppi`, under
/// `backend::invalid_raster_scale` unless `ppi` is finite and positive.
pub fn raster_scale(ppi: f32) -> Result<f32, RenderError> {
    if !ppi.is_finite() || ppi <= 0.0 {
        return Err(invalid_raster_scale(
            format!("ppi {ppi} is not a finite positive number"),
            "Pass a ppi above 0, or none at all for the default 144.",
        ));
    }
    Ok(ppi / 72.0)
}

/// The pixel size of a `width_pt` × `height_pt` page rasterized at `scale`
/// device pixels per point: each side rounded to the nearest pixel and at least
/// one, as `typst-render` sizes its pixmap. Every raster backend allocates this
/// size, so it is what [`check_raster`] counts.
pub fn raster_size(scale: f32, width_pt: f32, height_pt: f32) -> (u32, u32) {
    let px = |pt: f32| (scale * pt).round().max(1.0) as u32;
    (px(width_pt), px(height_pt))
}

/// The unit a raster density arrives in, which a refusal names.
#[derive(Clone, Copy)]
enum Density {
    Ppi,
    Scale,
}

/// The largest scale at which neither side of the page passes
/// [`MAX_RASTER_SIDE`], and no larger than an `f32` holds.
fn ceiling_scale(width_pt: f32, height_pt: f32) -> f64 {
    (f64::from(MAX_RASTER_SIDE) / f64::from(width_pt.max(height_pt))).min(f64::from(f32::MAX))
}

/// `limit` floored to three significant digits, or to an integer where that is
/// finer, so the number a hint names is one the check admits.
fn round_down(limit: f64) -> f64 {
    let unit = 10f64.powi((2.0 - limit.log10().floor()).clamp(0.0, 300.0) as i32);
    (limit * unit).floor() / unit
}

fn fitting(density: Density, width_pt: f32, height_pt: f32) -> f64 {
    let per_scale = match density {
        Density::Ppi => 72.0,
        Density::Scale => 1.0,
    };
    round_down(per_scale * ceiling_scale(width_pt, height_pt))
}

/// `value` is what the caller passed, in `density`'s unit; `scale` is the same
/// density in device pixels per point.
fn check_ceiling(
    density: Density,
    value: f32,
    scale: f32,
    width_pt: f32,
    height_pt: f32,
) -> Result<(), RenderError> {
    let (w, h) = raster_size(scale, width_pt, height_pt);
    if w.max(h) <= MAX_RASTER_SIDE {
        return Ok(());
    }
    let fit = fitting(density, width_pt, height_pt);
    let (at, hint) = match density {
        Density::Ppi => (
            format!("{value} ppi"),
            format!(
                "Pass a ppi of {fit} or less, or render PDF or SVG, which have no pixel ceiling."
            ),
        ),
        Density::Scale => (
            format!("canvas scale {value}"),
            format!("Lower the canvas scale to {fit} device pixels per point or less."),
        ),
    };
    Err(invalid_raster_scale(
        format!(
            "a {width_pt}x{height_pt} pt page at {at} is {w}x{h} px, past the {MAX_RASTER_SIDE} px ceiling on a side"
        ),
        hint,
    ))
}

/// The refusal every raster backend owes a page it cannot rasterize, checked
/// before the rasterizer allocates: under `backend::invalid_raster_scale` unless
/// `scale` (device pixels per point, a canvas scale) is finite and positive and
/// neither side of the `width_pt` × `height_pt` page passes
/// [`MAX_RASTER_SIDE`]. A refusal past the ceiling names the scale passed and
/// one that fits.
pub fn check_raster(scale: f32, width_pt: f32, height_pt: f32) -> Result<(), RenderError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(invalid_raster_scale(
            format!(
                "canvas scale {scale} is not a finite positive number of device pixels per point"
            ),
            "Pass a scale above 0.",
        ));
    }
    check_ceiling(Density::Scale, scale, scale, width_pt, height_pt)
}

/// [`check_raster`] for an export at `ppi`, which the refusal names with a ppi
/// that fits; a `ppi` that is not finite and positive is refused as
/// [`raster_scale`] refuses it.
pub fn check_raster_ppi(ppi: f32, width_pt: f32, height_pt: f32) -> Result<(), RenderError> {
    check_ceiling(Density::Ppi, ppi, raster_scale(ppi)?, width_pt, height_pt)
}

/// The `f32` scale a canvas paint rasterizes the `width_pt` × `height_pt` page
/// at, from the `f64` a JS number arrives as, checked before it narrows.
///
/// A scale past the ceiling is reduced to the largest at which neither side of
/// the page passes [`MAX_RASTER_SIDE`], since a preview drawn soft beats one
/// not drawn. One that is not finite and
/// positive, or is under `f32::MIN_POSITIVE`, where narrowing would change it
/// rather than round it, is refused under `backend::invalid_raster_scale`,
/// whose hint names a scale the page paints at.
pub fn canvas_scale(scale: f64, width_pt: f32, height_pt: f32) -> Result<f32, RenderError> {
    let ceiling = ceiling_scale(width_pt, height_pt);
    let refuse = |message: String, floor: &str| {
        invalid_raster_scale(
            message,
            format!(
                "Pass a scale {floor}; this page paints at up to {} device pixels per point.",
                round_down(ceiling)
            ),
        )
    };
    if !scale.is_finite() || scale <= 0.0 {
        return Err(refuse(
            format!(
                "canvas scale {scale} is not a finite positive number of device pixels per point"
            ),
            "above 0",
        ));
    }
    let least = f32::MIN_POSITIVE;
    if scale < f64::from(least) {
        return Err(refuse(
            format!("canvas scale {scale:e} is under {least:e}, the least a raster scale holds"),
            &format!("of at least {least:e}"),
        ));
    }
    Ok(scale.min(ceiling) as f32)
}

/// The pages a render covers: `pages` as given, or every page of `page_count`
/// when it is `None`. An index at or past `page_count` fails under
/// `backend::page_index_out_of_bounds`, naming every offending index.
///
/// The indices come back as given: order and repeats are the caller's.
pub fn selected_pages(
    pages: Option<&[usize]>,
    page_count: usize,
) -> Result<Vec<usize>, RenderError> {
    let Some(requested) = pages else {
        return Ok((0..page_count).collect());
    };

    let out_of_bounds: Vec<usize> = requested
        .iter()
        .copied()
        .filter(|&i| i >= page_count)
        .collect();
    if !out_of_bounds.is_empty() {
        return Err(RenderError::coded_hint(
            "backend::page_index_out_of_bounds",
            format!(
                "Page index out of bounds (page_count={page_count}); offending indices: {out_of_bounds:?}"
            ),
            "Read the session's page count before requesting pages.",
        ));
    }

    Ok(requested.to_vec())
}

/// The refusal a backend owes a `pages` selection on a format it emits whole,
/// under `backend::page_selection_not_supported`. `format` names it in the
/// message.
pub fn page_selection_not_supported(format: OutputFormat) -> RenderError {
    RenderError::coded_hint(
        "backend::page_selection_not_supported",
        format!(
            "{} output does not support page selection",
            format.as_str().to_uppercase()
        ),
        "Drop the page selection to render the whole document, or ask for a per-page format.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// US Letter, the shape every raster check below is measured against.
    const LETTER_PT: (f32, f32) = (612.0, 792.0);

    fn code(err: RenderError) -> String {
        err.diagnostics()[0]
            .code
            .clone()
            .expect("a refusal carries its code")
    }

    #[test]
    fn raster_scale_refuses_a_ppi_that_is_not_finite_and_positive() {
        for ppi in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 0.0, -144.0] {
            let err = raster_scale(ppi)
                .err()
                .unwrap_or_else(|| panic!("{ppi} is not a usable ppi"));
            assert_eq!(code(err), "backend::invalid_raster_scale");
        }
        assert_eq!(raster_scale(144.0).expect("144 ppi is usable"), 2.0);
    }

    #[test]
    fn check_raster_refuses_a_page_past_the_side_ceiling() {
        let (w, h) = LETTER_PT;
        let ceiling = MAX_RASTER_SIDE as f32 / h;
        assert!(check_raster(ceiling, w, h).is_ok());
        assert_eq!(
            code(check_raster(ceiling * 1.01, w, h).expect_err("past the ceiling scale")),
            "backend::invalid_raster_scale"
        );
        assert_eq!(
            code(check_raster(f32::INFINITY, w, h).expect_err("an infinite scale")),
            "backend::invalid_raster_scale"
        );
    }

    /// The numbers a refusal's hint names, read off its words.
    fn hinted(err: &RenderError) -> Vec<f64> {
        err.diagnostics()[0]
            .hint
            .as_deref()
            .expect("a raster refusal carries a hint")
            .split_whitespace()
            .filter_map(|word| word.trim_end_matches(['.', ',', ';']).parse().ok())
            .collect()
    }

    #[test]
    fn a_canvas_scale_is_reduced_past_the_ceiling_and_refused_where_an_f32_cannot_hold_it() {
        let (w, h) = LETTER_PT;
        assert_eq!(canvas_scale(2.0, w, h).expect("2x is in range"), 2.0);
        for scale in [1e39, f64::MAX] {
            let fitted =
                canvas_scale(scale, w, h).expect("a finite scale past the ceiling is reduced");
            check_raster(fitted, w, h).expect("to one the check admits");
            assert_eq!(raster_size(fitted, w, h).1, MAX_RASTER_SIDE);
        }
        let least = f64::from(f32::MIN_POSITIVE);
        assert_eq!(
            canvas_scale(least, w, h).expect("the least f32 scale"),
            f32::MIN_POSITIVE
        );
        for scale in [f64::NAN, f64::INFINITY, 0.0, -1.0, least / 2.0, 1e-46] {
            let err = canvas_scale(scale, w, h)
                .err()
                .unwrap_or_else(|| panic!("{scale:e} is not a scale an f32 holds"));
            assert!(
                hinted(&err).contains(&20.6),
                "the hint names the fitting scale"
            );
            assert_eq!(code(err), "backend::invalid_raster_scale");
        }
    }

    #[test]
    fn a_page_past_the_document_is_refused() {
        let err = selected_pages(Some(&[0, 3]), 3).unwrap_err();
        assert_eq!(
            err.diagnostics()[0].code.as_deref(),
            Some("backend::page_index_out_of_bounds")
        );
    }
}
