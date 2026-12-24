use crate::attachment::Attachments;
use crate::backend::{Backend, CompileInput, Compiled, Compiler, Pages, unsupported_format};
use crate::link::PageLink;
use crate::quill::{BlockConstruct, CalendarDate, Quill, QuillConfig};
use crate::widget::{TextFit, Widget};
use crate::{
    document::Document,
    error::{Diagnostic, RenderError, RenderResult},
    region::{ContentHit, FieldCoverage, RenderedRegion},
    types::{Artifact, OutputFormat, RenderOptions, is_artifact_path},
};
use quillmark_content::units::{self, Units};
use std::sync::OnceLock;

/// What a committed [`LiveSession::update`] changed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChangeSet {
    /// Page count after the edit.
    pub page_count: usize,
    /// Pages whose rendered content differs from the previous compile,
    /// including pages the edit added. Pages the edit removed are implied by
    /// `page_count`. A preview repaints `dirty ∩ visible` and nothing else.
    pub dirty_pages: Vec<usize>,
}

impl ChangeSet {
    pub fn new(page_count: usize, dirty_pages: Vec<usize>) -> Self {
        Self {
            page_count,
            dirty_pages,
        }
    }
}

/// Opaque, backend-backed live render session: a persistent compiler that
/// serves reads (`render`, `paint` seams, `regions`) from its current compile
/// and takes edits via [`update`](LiveSession::update). Reads between edits see
/// a stable document (`update` is transactional, swapping the compile only on
/// success) so immutability is an invariant between commits, not a type.
///
/// Geometry reads (`regions`, `position_at`, `locate`) resolve against the
/// current compile. Anchoring a caret or selection across edits is the editor's
/// job (its own transaction mapping): the session holds no change log and maps
/// no positions forward; a consumer re-reads geometry after each committed
/// [`update`](Self::update).
pub struct LiveSession {
    /// The backend's id, which a refused format names.
    backend: String,
    /// The backend's formats and [`Backend::declines`], as it answered at open.
    formats: Vec<OutputFormat>,
    declines: Vec<BlockConstruct>,
    compiler: Box<dyn Compiler>,
    /// The compile every read serves, swapped whole and only for one that
    /// succeeded.
    live: Box<dyn Compiled>,
    /// `live`'s [`Pages::digest`]s, which the next compile's are diffed against.
    digests: Vec<u128>,
    /// Held as the config rather than the whole [`Quill`](crate::quill::Quill)
    /// because the compile is a pure config read; the font and package bytes
    /// stay with the backend that needed them.
    config: QuillConfig,
    /// The render date the session was opened with, which every
    /// [`update`](Self::update) compiles against.
    today: CalendarDate,
    /// The current compile's geometry, asked of the backend at most once per
    /// compile: invariant between commits, so [`serve`](Self::serve) clears it.
    regions: OnceLock<Vec<RenderedRegion>>,
    /// The backend's warnings for the quill, then for the current compile, then
    /// the session's own
    /// `backend::declined_construct` ones.
    warnings: Vec<Diagnostic>,
    /// The plate JSON the current compile's data was typed from, for [`coverage`](Self::coverage).
    data: serde_json::Value,
    /// The attachments the current compile read, which
    /// [`attach`](Self::attach) edits.
    attachments: Attachments,
}

impl LiveSession {
    /// Compile `doc`, a document of `source`, with `backend` and serve it.
    /// `attachments` holds the bytes its image references name.
    ///
    /// Born bound: a session cannot exist without the schema it renders, so
    /// every [`update`](Self::update) compiles its document's plate by
    /// `source`'s config. A quill declaring a field `backend`
    /// [refuses](Backend::refuses) opens none, under `quill::field_unsupported`.
    pub fn open(
        backend: &dyn Backend,
        source: &Quill,
        doc: &Document,
        today: CalendarDate,
        attachments: Attachments,
    ) -> Result<Self, RenderError> {
        let json_data = source.compile_checked(doc, today)?;
        Self::open_data(backend, source, &json_data, today, attachments)
    }

    /// [`open`](Self::open) with the schema layer cut away, as
    /// [`update_data`](Self::update_data) is: a test seam.
    #[doc(hidden)]
    pub fn open_data(
        backend: &dyn Backend,
        source: &Quill,
        json_data: &serde_json::Value,
        today: CalendarDate,
        attachments: Attachments,
    ) -> Result<Self, RenderError> {
        let config = source.config();
        let refused = crate::backend::refused_fields(
            backend.id(),
            std::iter::once(&config.main)
                .chain(&config.card_kinds)
                .map(|card| (card.name.as_str(), card)),
            &|field| backend.refuses(field),
        );
        if !refused.is_empty() {
            return Err(RenderError::new(refused));
        }
        let data = config.plate_data_from_json(json_data)?;
        let mut compiler = backend.compiler(source)?;
        let live = compiler
            .compile(CompileInput::new(&data, &attachments, today))
            .map_err(|e| {
                let mut diags = e.into_diagnostics();
                diags.extend_from_slice(compiler.warnings());
                RenderError::new(diags)
            })?;
        let declines = backend.declines().to_vec();
        let declined = data.declined(&config.backend, &declines);
        let mut session = Self {
            backend: backend.id().to_string(),
            formats: backend.supported_formats().to_vec(),
            declines,
            compiler,
            digests: Vec::new(),
            live,
            config: config.clone(),
            today,
            regions: OnceLock::new(),
            warnings: Vec::new(),
            data: serde_json::Value::Null,
            attachments,
        };
        session.read_live(json_data, declined);
        Ok(session)
    }

    /// Compile `json_data` over `attachments` and serve it from here on,
    /// reporting the pages it changed. On `Err` the session is as it was.
    fn recompile(
        &mut self,
        json_data: &serde_json::Value,
        attachments: Attachments,
    ) -> Result<ChangeSet, RenderError> {
        let data = self.config.plate_data_from_json(json_data)?;
        self.live = self
            .compiler
            .compile(CompileInput::new(&data, &attachments, self.today))?;
        self.attachments = attachments;
        let declined = data.declined(&self.config.backend, &self.declines);
        let before = std::mem::take(&mut self.digests);
        self.read_live(json_data, declined);
        let dirty = (0..self.digests.len())
            .filter(|&page| before.get(page) != Some(&self.digests[page]))
            .collect();
        Ok(ChangeSet::new(self.digests.len(), dirty))
    }

    /// Derive what the session keeps of the live compile, that of `json_data`,
    /// `declined` being the constructs in it the backend typesets nothing for.
    fn read_live(&mut self, json_data: &serde_json::Value, declined: Vec<Diagnostic>) {
        self.digests = self
            .live
            .pages()
            .map(|pages| (0..pages.count()).map(|page| pages.digest(page)).collect())
            .unwrap_or_default();
        self.regions.take();
        self.warnings = [self.compiler.warnings(), self.live.warnings()].concat();
        self.warnings.extend(declined);
        self.data = json_data.clone();
    }

    fn pages(&self) -> Option<&dyn Pages> {
        self.live.pages()
    }

    /// The current compile's page count, 0 for a backend whose output has no
    /// pages.
    pub fn page_count(&self) -> usize {
        self.digests.len()
    }

    /// Page dimensions in points, or `None` if `page` is out of range; see
    /// [`Pages`] for the coordinate space it measures in.
    pub fn page_size_pt(&self, page: usize) -> Option<(f32, f32)> {
        self.pages()?.size_pt(page)
    }

    /// Rasterize `page` to non-premultiplied RGBA8 at `scale`× 72 ppi, or
    /// `Ok(None)` if `page` is out of range. See [`Pages::rgba`]
    /// for the raster's contract.
    ///
    /// `scale` is device pixels per point, and must be finite, positive, and
    /// small enough to keep both sides of the page within
    /// [`MAX_RASTER_SIDE`](crate::backend::MAX_RASTER_SIDE); anything else is a
    /// `backend::invalid_raster_scale` refusal.
    pub fn render_rgba(
        &self,
        page: usize,
        scale: f32,
    ) -> Result<Option<(u32, u32, Vec<u8>)>, RenderError> {
        self.pages()
            .map_or(Ok(None), |pages| pages.rgba(page, scale))
    }

    /// Schema-field geometry for the compiled session: each piece of generated
    /// ink's **first placement** (one [`RenderedRegion`] per page it touches),
    /// each marker claim, and one region per `field:`-bound widget. Computed
    /// without rendering bytes; empty for backends that place no schema fields.
    ///
    /// `field` is not unique in the result, so group by it. Later placements of
    /// one content value are **not** enumerated; for point-driven lookup over
    /// any placement use [`field_at`](Self::field_at).
    ///
    /// Reflects the current compile; re-read after each committed
    /// [`update`](Self::update).
    pub fn regions(&self) -> Vec<RenderedRegion> {
        self.cached_regions().to_vec()
    }

    /// See [`Pages::links`].
    pub fn links(&self) -> Vec<PageLink> {
        self.pages().map(Pages::links).unwrap_or_default()
    }

    /// See [`Pages::widgets`].
    pub fn widgets(&self) -> Vec<Widget> {
        self.pages().map(Pages::widgets).unwrap_or_default()
    }

    /// See [`Pages::fit`].
    pub fn fit(&self, index: usize, text: &str) -> Option<TextFit> {
        self.pages()?.fit(index, text)
    }

    fn cached_regions(&self) -> &[RenderedRegion] {
        self.regions
            .get_or_init(|| self.pages().map(Pages::regions).unwrap_or_default())
    }

    /// The whole-field highlight boxes for `field`: one union rect per page,
    /// over the field's `span`-bearing content segments. Content only: a scalar's
    /// ink, a claim or a bound widget yields nothing here, its box being a
    /// single [`regions`](Self::regions) rect.
    pub fn field_boxes(&self, field: &str) -> Vec<RenderedRegion> {
        crate::region::field_boxes(self.cached_regions(), field)
    }

    /// Each address the current compile fills that a reader could want to
    /// click, and the region address that reaches it, `None` where no click
    /// does: [`crate::region::coverage`] over [`regions`](Self::regions).
    pub fn coverage(&self) -> Vec<FieldCoverage> {
        crate::region::coverage(&self.config, &self.data, self.cached_regions())
    }

    /// The schema field whose content is under a point on `page`, or within
    /// `tol` of one. `x`/`y`/`tol` are PDF points with a **bottom-left**
    /// origin, as [`RenderedRegion::rect`]. Every placement answers, not just
    /// the first surfaced by [`regions`](Self::regions). `None` past `tol` from
    /// any field's ink, out of range, or for backends that place no schema
    /// fields. `tol` reads as on [`Pages::field_at`].
    pub fn field_at(&self, page: usize, x: f32, y: f32, tol: f32) -> Option<String> {
        self.pages()?.field_at(page, x, y, tol)
    }

    /// A point → **content position**: the field *and* a scalar offset into its
    /// `Content`. The offset is cluster-exact and degrades to the containing
    /// segment's start on origin-less ink. `tol` reads as on
    /// [`field_at`](Self::field_at). `None` past `tol` from all content ink, on
    /// a scalar/widget, or for backends with no content map.
    ///
    /// Resolves against the current compile; the editor anchors the caret it
    /// places across later edits itself.
    pub fn position_at(&self, page: usize, x: f32, y: f32, tol: f32) -> Option<ContentHit> {
        self.pages()?.position_at(page, x, y, tol)
    }

    /// A content position → **caret rect**, the reverse of
    /// [`position_at`](Self::position_at): given a field and a scalar offset into
    /// its `Content`, return the box (page-indexed) to draw a caret at. `None`
    /// when the field places no tracked content or the offset maps to no drawn
    /// glyph. Resolves against the current compile.
    pub fn locate(&self, field: &str, pos: usize) -> Option<RenderedRegion> {
        self.pages()?.locate(field, pos)
    }

    /// [`regions`](Self::regions) with each `span` in `u`, counted into the
    /// text of the content value the current compile read at its field.
    pub fn regions_in(&self, u: impl Units) -> Vec<RenderedRegion> {
        self.spans_in(self.regions(), u)
    }

    /// [`field_boxes`](Self::field_boxes) with each `span` in `u`.
    pub fn field_boxes_in(&self, field: &str, u: impl Units) -> Vec<RenderedRegion> {
        self.spans_in(self.field_boxes(field), u)
    }

    /// [`position_at`](Self::position_at) with `pos` in `u`.
    pub fn position_at_in(
        &self,
        page: usize,
        x: f32,
        y: f32,
        tol: f32,
        u: impl Units,
    ) -> Option<ContentHit> {
        let mut hit = self.position_at(page, x, y, tol)?;
        if let Some(text) = self.content_text(&hit.field) {
            hit.pos = units::from_scalars(u, text, hit.pos);
        }
        Some(hit)
    }

    /// [`locate`](Self::locate) with `pos` in `u`: `None` also where `pos`
    /// falls inside a character or past the field's text.
    pub fn locate_in(&self, field: &str, pos: usize, u: impl Units) -> Option<RenderedRegion> {
        let at = units::to_scalars(u, self.content_text(field)?, pos)?;
        let mut region = self.locate(field, at)?;
        region.span = region.span.map(|_| [pos, pos]);
        Some(region)
    }

    /// [`render`](Self::render) with each region's `span` in `u`.
    pub fn render_in(
        &self,
        opts: &RenderOptions,
        u: impl Units,
    ) -> Result<RenderResult, RenderError> {
        let mut result = self.render(opts)?;
        result.regions = self.spans_in(std::mem::take(&mut result.regions), u);
        Ok(result)
    }

    fn spans_in(&self, mut regions: Vec<RenderedRegion>, u: impl Units) -> Vec<RenderedRegion> {
        for region in &mut regions {
            if let (Some(span), Some(text)) =
                (region.span.as_mut(), self.content_text(&region.field))
            {
                *span = span.map(|n| units::from_scalars(u, text, n));
            }
        }
        regions
    }

    /// The text of the content value the current compile read at `field`, a
    /// plate-space address: what a `span` and a content position count into.
    fn content_text(&self, field: &str) -> Option<&str> {
        let (mut value, tail) = match field.strip_prefix("$cards.") {
            Some(rest) => {
                let mut it = rest.splitn(3, '.');
                let (kind, ord) = (it.next()?, it.next()?.parse::<usize>().ok()?);
                let card = self
                    .data
                    .get("$cards")?
                    .as_array()?
                    .iter()
                    .filter(|c| c.get("$kind").and_then(|k| k.as_str()) == Some(kind))
                    .nth(ord)?;
                (card, it.next()?)
            }
            None => (&self.data, field),
        };
        for piece in tail.split('.') {
            value = match value {
                serde_json::Value::Array(items) => items.get(piece.parse::<usize>().ok()?)?,
                serde_json::Value::Object(map) => map.get(piece)?,
                _ => return None,
            };
        }
        value.get("text")?.as_str()
    }

    /// Non-fatal diagnostics of the session's **current compile**, refreshed by
    /// each committed [`update`](Self::update); a failed update keeps the
    /// last-good compile *and* its warnings. Also appended to
    /// [`RenderResult::warnings`], for consumers that never call `render`.
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// The formats [`render`](Self::render) answers with, the default first.
    pub fn supported_formats(&self) -> &[OutputFormat] {
        &self.formats
    }

    /// The current compile as `opts.output_format`, or as the backend's first
    /// format where that is unset. One the backend does not render to is refused
    /// under `backend::format_not_supported`.
    ///
    /// A backend whose files break the promises of [`Artifact::path`] is refused
    /// under `backend::invalid_artifact_path`, so a host can write each file at
    /// its path.
    pub fn render(&self, opts: &RenderOptions) -> Result<RenderResult, RenderError> {
        let format = match opts.output_format {
            Some(asked) => self
                .formats
                .iter()
                .find(|format| format.as_str() == asked.as_str())
                .ok_or_else(|| unsupported_format(asked, &self.backend, &self.formats))?,
            None => self.formats.first().ok_or_else(|| {
                RenderError::coded(
                    "backend::format_not_supported",
                    format!("the {} backend renders to no format", self.backend),
                )
            })?,
        };
        let mut result = self.live.render(*format, opts)?;
        check_paths(&self.backend, &result.artifacts)?;
        result.warnings.extend(self.warnings.iter().cloned());
        if opts.regions {
            result.regions = self.regions();
        }
        Ok(result)
    }

    /// Recompile the session against new document data. Transactional: on
    /// `Err` the previous compile stays live, so every read keeps serving the
    /// last-good document and its [`warnings`](Self::warnings).
    ///
    /// `doc` is checked against the session's quill and compiled through the
    /// same pipeline as the first compile, so an edit cannot reach the backend
    /// under a schema the session was not opened against.
    pub fn update(&mut self, doc: &Document) -> Result<ChangeSet, RenderError> {
        let json_data = self.config.compile_checked(doc, self.today)?;
        self.update_data(&json_data)
    }

    /// [`update`](Self::update) with the schema layer cut away: plate data
    /// straight to the backend, no `$quill` check and no compile.
    ///
    /// A test seam: the one lever that makes a backend's compile fail on
    /// demand, with data the schema would refuse.
    #[doc(hidden)]
    pub fn update_data(&mut self, json_data: &serde_json::Value) -> Result<ChangeSet, RenderError> {
        self.recompile(json_data, self.attachments.clone())
    }

    /// Supply `bytes` under `key` and recompile, so every reference to `key`
    /// draws them. A string that is no key is refused with
    /// `image::invalid_key`. Transactional as [`update`](Self::update): on `Err` the
    /// session keeps its last good compile and its attachments.
    pub fn attach(
        &mut self,
        key: impl Into<String>,
        bytes: impl Into<std::sync::Arc<[u8]>>,
    ) -> Result<ChangeSet, RenderError> {
        let mut next = self.attachments.clone();
        next.insert(key, bytes)
            .map_err(|e| RenderError::from_diag(e.to_diagnostic()))?;
        let data = self.data.clone();
        self.recompile(&data, next)
    }

    /// The keys the session holds bytes under.
    pub fn attachment_keys(&self) -> impl Iterator<Item = &str> {
        self.attachments.keys()
    }
}

/// Refuse `artifacts` that break what [`Artifact::path`] promises a host.
fn check_paths(backend: &str, artifacts: &[Artifact]) -> Result<(), RenderError> {
    let refuse = |why: String| {
        Err(RenderError::coded_hint(
            "backend::invalid_artifact_path",
            format!("the {backend} backend rendered {why}"),
            "This is a defect of the backend, not of the document.",
        ))
    };
    if artifacts.iter().all(|a| a.path.is_none()) {
        return Ok(());
    }
    let mut seen = std::collections::HashSet::new();
    for artifact in artifacts {
        let Some(path) = &artifact.path else {
            return refuse("a file with no path beside files with one".to_string());
        };
        if !is_artifact_path(path) {
            return refuse(format!("a file at '{path}', which is no artifact path"));
        }
        if !seen.insert(path.to_ascii_lowercase()) {
            return refuse(format!("two files at '{path}'"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Severity;
    use crate::quill::{FieldSchema, blank_doc as doc, test_date};
    use std::sync::Mutex;

    const QUILL_YAML: &str = "\
quill:
  name: memo
  backend: scripted
  version: 1.0.0
  description: Session test quill
schema:
  main:
    fields:
      subject:
        type: text
        shape: lines
";

    /// A compile whose pages are its `digests`, blank letter paper.
    #[derive(Default)]
    struct Page {
        digests: Vec<u128>,
        regions: Vec<RenderedRegion>,
        warnings: Vec<Diagnostic>,
    }

    impl Page {
        fn warning(message: &str, digests: impl Into<Vec<u128>>) -> Self {
            Self {
                digests: digests.into(),
                warnings: vec![Diagnostic::new(Severity::Warning, message.to_string())],
                ..Self::default()
            }
        }

        fn with_regions(regions: impl Into<Vec<RenderedRegion>>) -> Self {
            Self {
                digests: vec![0],
                regions: regions.into(),
                ..Self::default()
            }
        }
    }

    impl Compiled for Page {
        fn render(
            &self,
            format: OutputFormat,
            _: &RenderOptions,
        ) -> Result<RenderResult, RenderError> {
            Ok(RenderResult::new(Vec::new(), format))
        }
        fn warnings(&self) -> &[Diagnostic] {
            &self.warnings
        }
        fn pages(&self) -> Option<&dyn Pages> {
            Some(self)
        }
    }

    impl Pages for Page {
        fn count(&self) -> usize {
            self.digests.len()
        }
        fn digest(&self, page: usize) -> u128 {
            self.digests[page]
        }
        fn size_pt(&self, page: usize) -> Option<(f32, f32)> {
            (page < self.count()).then_some((612.0, 792.0))
        }
        fn rgba(
            &self,
            page: usize,
            scale: f32,
        ) -> Result<Option<(u32, u32, Vec<u8>)>, RenderError> {
            let Some((w, h)) = self.size_pt(page) else {
                return Ok(None);
            };
            crate::backend::check_raster(scale, w, h)?;
            let (pw, ph) = crate::backend::raster_size(scale, w, h);
            Ok(Some((pw, ph, vec![255; (pw as usize) * (ph as usize) * 4])))
        }
        fn regions(&self) -> Vec<RenderedRegion> {
            self.regions.clone()
        }
    }

    /// Output with no pages.
    struct Pageless;
    impl Compiled for Pageless {
        fn render(&self, _: OutputFormat, _: &RenderOptions) -> Result<RenderResult, RenderError> {
            unimplemented!("render is not exercised by the pageless test")
        }
    }

    /// Answers each compile with the next of a list.
    struct Script<C>(std::vec::IntoIter<Result<C, RenderError>>);
    impl<C: Compiled> Compiler for Script<C> {
        fn compile(&mut self, _: CompileInput<'_>) -> Result<Box<dyn Compiled>, RenderError> {
            let next = self.0.next().expect("a compile the test scripted");
            next.map(|compiled| Box::new(compiled) as Box<dyn Compiled>)
        }
    }

    fn open<C: Compiled>(
        compiles: Vec<Result<C, RenderError>>,
        data: &serde_json::Value,
    ) -> LiveSession {
        LiveSession::open_data(
            &Scripted(Mutex::new(Some(Box::new(Script(compiles.into_iter()))))),
            &crate::quill::quill_from_yaml(QUILL_YAML),
            data,
            test_date(),
            Attachments::new(),
        )
        .expect("the first compile succeeds")
    }

    /// Hands out one compiler, once.
    struct Scripted(Mutex<Option<Box<dyn Compiler>>>);
    impl std::fmt::Debug for Scripted {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Scripted")
        }
    }
    impl Backend for Scripted {
        fn id(&self) -> &str {
            "scripted"
        }
        fn supported_formats(&self) -> &[OutputFormat] {
            &[WEB, OutputFormat::PDF]
        }
        fn declines(&self) -> &[BlockConstruct] {
            &[]
        }
        fn refuses(&self, _: &FieldSchema) -> Option<&'static str> {
            None
        }
        fn compiler(&self, _: &Quill) -> Result<Box<dyn Compiler>, RenderError> {
            Ok(self.0.lock().unwrap().take().expect("one session"))
        }
    }

    /// A format no built-in backend has.
    const WEB: OutputFormat = OutputFormat::new("web", "text/html");

    fn refused() -> RenderError {
        RenderError::from_diag(Diagnostic::new(Severity::Error, "refused".to_string()))
    }

    #[test]
    fn an_update_serves_the_next_compile_and_reports_the_pages_that_differ() {
        let mut session = open(
            vec![
                Ok(Page::warning("first", [1, 2, 3])),
                Ok(Page::warning("second", [1, 9])),
                Ok(Page::warning("third", [1, 9, 4])),
            ],
            &serde_json::Value::Null,
        );
        assert_eq!(session.warnings()[0].message, "first");

        assert_eq!(session.update(&doc()).unwrap(), ChangeSet::new(2, vec![1]));
        assert_eq!(session.page_count(), 2);
        let result = session.render(&RenderOptions::default()).unwrap();
        assert_eq!(result.warnings[0].message, "second");

        assert_eq!(session.update(&doc()).unwrap(), ChangeSet::new(3, vec![2]));
    }

    #[test]
    fn a_render_defaults_to_the_backends_first_format_and_refuses_one_it_lacks() {
        let session = open(vec![Ok(Page::default())], &serde_json::Value::Null);
        let render = |opts: RenderOptions| session.render(&opts).map(|r| r.output_format);

        assert_eq!(render(RenderOptions::default()).unwrap(), WEB);
        let asked = RenderOptions::default().with_output_format(OutputFormat::PDF);
        assert_eq!(render(asked).unwrap(), OutputFormat::PDF);

        let other = RenderOptions::default().with_output_format(OutputFormat::PNG);
        let err = render(other).unwrap_err();
        assert_eq!(
            err.diagnostics()[0].code.as_deref(),
            Some("backend::format_not_supported")
        );
    }

    #[test]
    fn files_that_name_each_other_carry_paths_a_host_can_write() {
        let check = |paths: &[Option<&str>]| {
            let files: Vec<_> = paths
                .iter()
                .map(|path| {
                    let file = Artifact::new(Vec::new(), WEB);
                    match path {
                        Some(path) => file.at(*path, "text/css"),
                        None => file,
                    }
                })
                .collect();
            check_paths("scripted", &files).map_err(|e| e.diagnostics()[0].code.clone().unwrap())
        };
        assert_eq!(check(&[None, None]), Ok(()));
        assert_eq!(check(&[Some("index.html"), Some("css/a-b_1.css")]), Ok(()));

        let long = "a".repeat(crate::types::ARTIFACT_PATH_MAX_LEN + 1);
        for paths in [
            &[Some("index.html"), None][..],
            &[Some("a.css"), Some("A.css")],
            &[Some("")],
            &[Some("/etc/passwd")],
            &[Some("../up")],
            &[Some("a/./b")],
            &[Some("a//b")],
            &[Some("a.css.")],
            &[Some("c:\\up")],
            &[Some(&long)],
        ] {
            assert_eq!(
                check(paths),
                Err("backend::invalid_artifact_path".to_string()),
                "{paths:?}"
            );
        }
    }

    #[test]
    fn a_failed_compile_leaves_the_session_as_it_was() {
        let mut session = open(
            vec![
                Ok(Page::warning("good", [1])),
                Err(refused()),
                Err(refused()),
                Ok(Page::warning("next", [1])),
            ],
            &serde_json::json!({ "subject": "kept" }),
        );
        session
            .update_data(&serde_json::json!({ "subject": "dropped" }))
            .unwrap_err();
        session.attach("seal", [0u8; 4]).unwrap_err();

        assert_eq!(session.warnings()[0].message, "good");
        assert_eq!(session.data["subject"], "kept");
        assert_eq!(session.attachment_keys().count(), 0);
        assert_eq!(session.update(&doc()).unwrap(), ChangeSet::new(1, vec![]));
    }

    #[test]
    fn a_compile_with_no_pages_paints_nothing_and_places_nothing() {
        let session = open(vec![Ok(Pageless)], &serde_json::Value::Null);
        assert_eq!(session.page_count(), 0);
        assert_eq!(session.page_size_pt(0), None);
        assert!(session.render_rgba(0, 1.0).unwrap().is_none());
        assert!(session.regions().is_empty());
        assert!(session.widgets().is_empty());
        assert_eq!(session.field_at(0, 1.0, 1.0, 1.0), None);
    }

    #[test]
    fn a_span_counts_in_the_hosts_units_into_its_fields_text() {
        let text = |t: &str| serde_json::json!({ "text": t, "lines": [] });
        let data = serde_json::json!({
            "refs": [text("ab"), text("😀b")],
            "$body": text("é😀"),
            "subject": "😀😀",
            "$cards": [
                { "$kind": "note", "$body": text("ab") },
                { "$kind": "other", "$body": text("ab") },
                { "$kind": "note", "$body": text("😀😀") },
            ],
        });
        let session = open(
            vec![Ok(Page::with_regions(
                ["refs.1", "$cards.note.1.$body", "$body", "subject"].map(|field| {
                    RenderedRegion::new(field.to_string(), 0, [0.0; 4]).with_span([0, 2])
                }),
            ))],
            &data,
        );
        let spans: Vec<_> = session
            .regions_in(quillmark_content::units::Utf16)
            .into_iter()
            .map(|r| (r.field, r.span))
            .collect();
        let want = [
            ("refs.1", [0, 3]),
            ("$cards.note.1.$body", [0, 4]),
            ("$body", [0, 3]),
            ("subject", [0, 2]),
        ];
        assert_eq!(spans, want.map(|(f, s)| (f.to_string(), Some(s))));
    }

    #[test]
    fn field_at_tie_takes_the_later_region() {
        let session = open(
            vec![Ok(Page::with_regions(["under", "over"].map(|field| {
                RenderedRegion::new(field.to_string(), 0, [0.0, 0.0, 10.0, 10.0])
            })))],
            &serde_json::Value::Null,
        );
        assert_eq!(session.field_at(0, 5.0, 5.0, 0.0).as_deref(), Some("over"));
        // Outside both rects by the same gap: the tolerant path ties too.
        assert_eq!(session.field_at(0, 14.0, 5.0, 8.0).as_deref(), Some("over"));
    }

    #[test]
    fn field_boxes_derives_off_regions() {
        let region = RenderedRegion::new("subject".to_string(), 0, [1.0, 2.0, 3.0, 4.0]);
        let session = open(
            vec![Ok(Page::with_regions([region.with_span([0, 3])]))],
            &serde_json::Value::Null,
        );
        let boxes = session.field_boxes("subject");
        assert_eq!(boxes.len(), 1, "one span-bearing region → one box");
        assert_eq!(boxes[0].field, "subject");
        assert!(session.field_boxes("nope").is_empty());
    }
}
