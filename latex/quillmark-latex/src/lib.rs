//! A Quillmark backend that typesets a LaTeX plate.
//!
//! A `latex` quill's `latex.plate_file` names a LaTeX document that loads the
//! `quillmark` package, which the backend writes beside it. That package holds
//! the document's data and the commands that print it: `\qm{title}`,
//! `\qmifblank`, `\qmifeq`, `\qmdate`, `\qmeach` and `\qmeachcard`, each
//! described in `quillmark.sty`.
//!
//! The backend holds no TeX engine. [`LatexBackend::new`] takes one, a
//! [`TexEngine`], and the backend reads the PDF it writes for the page raster.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::font::FontQuery;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::Pixmap;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{RenderCache, RenderSettings, render};
use quillmark_core::attachment::ImageFormat;
use quillmark_core::backend::{
    Backend, CompileInput, Compiled, Compiler, Pages, check_raster, check_raster_ppi,
    page_selection_not_supported, raster_scale, raster_size, selected_pages,
};
use quillmark_core::error::{Diagnostic, RenderError, RenderResult, Severity};
use quillmark_core::quill::{BlockConstruct, CalendarDate, FileTreeNode, Quill, QuillConfig};
use quillmark_core::region::{RenderedRegion, plate_addr_to_doc_path};
use quillmark_core::types::{Artifact, OutputFormat, RenderOptions};

mod data;
mod emit;
mod engine;
mod escape;
mod log;
mod math;
mod place;

pub use engine::{MAIN, TexEngine, TexFailure, TexJob, TexOutput};

const FORMATS: &[OutputFormat] = &[OutputFormat::PDF, OutputFormat::PNG];
const PACKAGE: &str = "quillmark.sty";
const DATA: &str = "quillmark-data.tex";

/// The backend a quill names with `backend: latex`.
#[derive(Debug)]
pub struct LatexBackend {
    engine: Arc<dyn TexEngine>,
}

impl LatexBackend {
    pub fn new(engine: impl TexEngine + 'static) -> Self {
        Self {
            engine: Arc::new(engine),
        }
    }
}

impl Backend for LatexBackend {
    fn id(&self) -> &str {
        "latex"
    }

    fn supported_formats(&self) -> &[OutputFormat] {
        FORMATS
    }

    fn declines(&self) -> &[BlockConstruct] {
        &[]
    }

    fn compiler(&self, source: &Quill) -> Result<Box<dyn Compiler>, RenderError> {
        let config = source.config();
        if let Some(key) = config.backend_config.keys().find(|k| *k != "plate_file") {
            return Err(RenderError::coded_hint(
                "latex::unknown_key",
                format!("Unknown key '{key}' in 'latex:' section"),
                "Valid keys under 'latex' are: plate_file.",
            ));
        }
        let missing = |message: String| {
            RenderError::coded_hint(
                "latex::missing_plate",
                message,
                "Name the quill's LaTeX file as `plate_file` under `latex:`.",
            )
        };
        let plate_file = config
            .backend_config
            .get("plate_file")
            .and_then(|v| v.as_str())
            .ok_or_else(|| missing("latex quill names no plate".to_string()))?;
        let plate = source
            .files()
            .get_file(plate_file)
            .ok_or_else(|| missing(format!("'{plate_file}' is not in the quill")))?;
        let mut files = std::collections::BTreeMap::new();
        collect(source.files(), "", &mut files);
        for own in ["Quill.yaml", plate_file] {
            files.remove(own);
        }
        files.insert(MAIN.to_string(), plate.to_vec());
        files.insert(
            PACKAGE.to_string(),
            include_bytes!("quillmark.sty").to_vec(),
        );
        Ok(Box::new(LatexCompiler {
            engine: self.engine.clone(),
            config: config.clone(),
            plate_file: plate_file.to_string(),
            files,
            last: None,
        }))
    }
}

fn collect(node: &FileTreeNode, at: &str, files: &mut std::collections::BTreeMap<String, Vec<u8>>) {
    match node {
        FileTreeNode::File { contents } => {
            files.insert(at.to_string(), contents.clone());
        }
        FileTreeNode::Directory { files: entries } => {
            for (name, node) in entries {
                let at = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}/{name}")
                };
                collect(node, &at, files);
            }
        }
    }
}

struct LatexCompiler {
    engine: Arc<dyn TexEngine>,
    config: QuillConfig,
    plate_file: String,
    /// The job's files that no document changes.
    files: std::collections::BTreeMap<String, Vec<u8>>,
    /// The last job and its document: an edit that leaves the job alone, as
    /// one to a field the plate never prints may not, runs no TeX.
    last: Option<(TexJob, Arc<Typeset>)>,
}

impl Compiler for LatexCompiler {
    fn compile(&mut self, input: CompileInput<'_>) -> Result<Box<dyn Compiled>, RenderError> {
        let mut files = self.files.clone();
        let mut draw = emit::Draw::default();
        let mut warnings = Vec::new();

        for (_, content) in data::contents(&self.config, input.data) {
            draw.index(&content);
        }
        let cards = input.data.get("$cards").and_then(|c| c.as_array());
        let kinds: Vec<Option<&str>> = cards
            .into_iter()
            .flatten()
            .map(|c| c.get("$kind").and_then(|k| k.as_str()))
            .collect();
        let named = data::images(&self.config, input.data);
        let named = named
            .iter()
            .filter_map(|(at, key)| Some((plate_addr_to_doc_path(at, &kinds)?, key.as_str())));
        let drawable = input.attachments.resolve(named, |_, bytes, format| {
            image::load_from_memory_with_format(bytes, decoder(format)).is_ok()
        });
        for key in drawable.keys() {
            if let (Some((slot, format)), Some(bytes)) =
                (drawable.drawable(key), input.attachments.get(key))
            {
                let file = format!("qm-image-{slot}.{}", format.as_str());
                files.insert(file.clone(), bytes.to_vec());
                draw.images.insert(key.to_string(), file);
            }
        }
        warnings.extend(drawable.warnings.iter().cloned());

        let (definitions, placed) = data::definitions(&self.config, input.data, &draw);
        files.insert(DATA.to_string(), definitions.into_bytes());
        warnings.extend(refusals(&draw.refused.take()));

        let job = TexJob {
            files,
            epoch: midnight(input.today),
        };
        let typeset = match &self.last {
            Some((last, typeset)) if *last == job => typeset.clone(),
            _ => {
                let output = self
                    .engine
                    .typeset(&job)
                    .map_err(|f| log::failure(f, &self.plate_file))?;
                let typeset = Arc::new(Typeset::read(output, &placed)?);
                self.last = Some((job, typeset.clone()));
                typeset
            }
        };
        warnings.extend(typeset.missing.clone());
        Ok(Box::new(Document { typeset, warnings }))
    }
}

/// The Unix time `date` starts at, UTC, by the civil-calendar count of days
/// from a March-based year. TeX dates nothing before 1970.
fn midnight(date: CalendarDate) -> i64 {
    let (month, day) = (i64::from(date.month()), i64::from(date.day()));
    let year = i64::from(date.year()) - i64::from(month <= 2);
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    (days * 86_400).max(0)
}

fn decoder(format: ImageFormat) -> image::ImageFormat {
    match format {
        ImageFormat::Png => image::ImageFormat::Png,
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
    }
}

fn refusals(refused: &emit::Refused) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut warn = |code: &str, message: String| {
        diags.push(Diagnostic::new(Severity::Warning, message).with_code(code.to_string()));
    };
    if !refused.equations.is_empty() {
        warn(
            "latex::unsupported_tex",
            format!(
                "an equation holding what this backend does not pass to TeX prints as its source: {}",
                refused.equations.join(", ")
            ),
        );
    }
    if !refused.fonts.is_empty() {
        let fonts: Vec<&str> = refused.fonts.iter().map(String::as_str).collect();
        warn(
            "latex::font_family",
            format!(
                "text prints in the plate's font, not in {}",
                fonts.join(", ")
            ),
        );
    }
    diags
}

/// A typeset PDF, parsed for its pages.
struct Typeset {
    bytes: Vec<u8>,
    pdf: Pdf,
    missing: Option<Diagnostic>,
    regions: Vec<RenderedRegion>,
}

impl Typeset {
    fn read(output: TexOutput, placed: &[data::Placed]) -> Result<Self, RenderError> {
        let pdf = Pdf::new(output.pdf.clone()).map_err(|_| {
            RenderError::coded("latex::engine", "the TeX engine wrote no readable PDF")
        })?;
        let heights: Vec<f32> = pdf
            .pages()
            .iter()
            .map(|p| p.render_dimensions().1)
            .collect();
        Ok(Self {
            bytes: output.pdf,
            regions: place::regions(&output.log, placed, &heights),
            pdf,
            missing: log::missing_glyphs(&output.log),
        })
    }

    fn size(&self, page: usize) -> Option<(f32, f32)> {
        Some(self.pdf.pages().get(page)?.render_dimensions())
    }

    fn raster(&self, page: usize, scale: f32) -> Option<Pixmap> {
        let p = self.pdf.pages().get(page)?;
        let (width, height) = raster_size(scale, self.size(page)?.0, self.size(page)?.1);
        let settings = InterpreterSettings {
            font_resolver: Arc::new(|query| match query {
                FontQuery::Standard(s) => Some(s.get_font_data()),
                FontQuery::Fallback(f) => Some(f.pick_standard_font().get_font_data()),
            }),
            ..Default::default()
        };
        Some(render(
            p,
            &RenderCache::new(),
            &settings,
            &RenderSettings {
                x_scale: scale,
                y_scale: scale,
                width: Some(width as u16),
                height: Some(height as u16),
                bg_color: WHITE,
            },
        ))
    }
}

struct Document {
    typeset: Arc<Typeset>,
    warnings: Vec<Diagnostic>,
}

impl Compiled for Document {
    fn render(
        &self,
        format: OutputFormat,
        opts: &RenderOptions,
    ) -> Result<RenderResult, RenderError> {
        if format == OutputFormat::PDF {
            if opts.pages.is_some() {
                return Err(page_selection_not_supported(format));
            }
            let artifact = Artifact::new(self.typeset.bytes.clone(), format);
            return Ok(RenderResult::new(vec![artifact], format));
        }
        let ppi = opts.ppi_or_default();
        let scale = raster_scale(ppi)?;
        let pages = selected_pages(opts.pages.as_deref(), self.count())?;
        let mut artifacts = Vec::with_capacity(pages.len());
        for page in pages {
            let (width, height) = self.typeset.size(page).unwrap_or_default();
            check_raster_ppi(ppi, width, height)?;
            let png = self
                .typeset
                .raster(page, scale)
                .and_then(|p| p.into_png().ok())
                .ok_or_else(|| RenderError::coded("latex::png", "a page did not encode as PNG"))?;
            artifacts.push(Artifact::new(png, format));
        }
        Ok(RenderResult::new(artifacts, format))
    }

    fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    fn pages(&self) -> Option<&dyn Pages> {
        Some(self)
    }
}

impl Pages for Document {
    fn count(&self) -> usize {
        self.typeset.pdf.pages().len()
    }

    /// Of the page's pixels, since a page's stream names its fonts and images
    /// without holding them.
    fn digest(&self, page: usize) -> u128 {
        let mut hasher = DefaultHasher::new();
        if let Some(raster) = self.typeset.raster(page, 1.0) {
            raster.data_as_u8_slice().hash(&mut hasher);
        }
        hasher.finish().into()
    }

    fn size_pt(&self, page: usize) -> Option<(f32, f32)> {
        self.typeset.size(page)
    }

    fn regions(&self) -> Vec<RenderedRegion> {
        self.typeset.regions.clone()
    }

    fn rgba(&self, page: usize, scale: f32) -> Result<Option<(u32, u32, Vec<u8>)>, RenderError> {
        let Some((width, height)) = self.typeset.size(page) else {
            return Ok(None);
        };
        check_raster(scale, width, height)?;
        // The page is painted over white, so every pixel is opaque and
        // premultiplied is not.
        Ok(self.typeset.raster(page, scale).map(|p| {
            let (w, h) = (u32::from(p.width()), u32::from(p.height()));
            (w, h, p.data_as_u8_slice().to_vec())
        }))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_render_date_is_its_midnight() {
        for (date, epoch) in [
            ("1970-01-01", 0),
            ("2024-02-29", 1_709_164_800),
            ("2026-12-23", 1_797_984_000),
        ] {
            assert_eq!(super::midnight(date.parse().unwrap()), epoch, "{date}");
        }
    }
}
