//! Compiles a plate plus injected JSON data into a Typst paged document, then
//! renders selected pages to output bytes (PDF, SVG, PNG, or DOCX).

use typst::diag::Warned;
use typst::model::Document as _;
use typst_layout::PagedDocument;
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards};
use typst_svg::SvgOptions;

use crate::error_mapping::map_typst_errors;
use crate::world::QuillWorld;
use quillmark_core::{
    backend::{check_raster_ppi, page_selection_not_supported, selected_pages},
    error::{Diagnostic, RenderError, RenderResult, Severity},
    types::{Artifact, OutputFormat},
};
pub(crate) use quillmark_docx::from_typst::render::{
    escape_link_hrefs, png as render_png, rgba as render_rgba,
};
use quillmark_pdf::{FieldSpec, StampOptions, stamp};

/// `comemo`'s cache is process-global and unbounded without eviction; 10 matches
/// typst-cli's watch-loop policy. The age clock is process-global too, so
/// interleaved sessions evict each other's entries early — lost reuse, never a
/// wrong render.
pub(crate) const COMEMO_EVICT_MAX_AGE: usize = 10;

/// On failure the warnings of the failed compile are dropped along with it.
pub(crate) fn compile_document(
    world: &QuillWorld,
) -> Result<(PagedDocument, Vec<Diagnostic>), RenderError> {
    let Warned { output, warnings } = typst::compile::<PagedDocument>(world);
    typst::comemo::evict(COMEMO_EVICT_MAX_AGE);

    match output {
        Ok(doc) => Ok((doc, map_typst_errors(&warnings, world))),
        Err(errors) => Err(RenderError::new(map_typst_errors(&errors, world))),
    }
}

/// `document` with its title resolved: `title`, else the plate's own, else
/// `fallback`, each trimmed and a blank one counting as absent. A plate's
/// `set document(title: none)` reads as no title, so the fallback fills it.
fn titled(document: &PagedDocument, title: Option<&str>, fallback: &str) -> PagedDocument {
    let mut document = document.clone();
    let info = document.info_mut();
    let present = |t: &str| Some(t.trim()).filter(|t| !t.is_empty()).map(Into::into);
    info.title = title
        .and_then(present)
        .or_else(|| info.title.as_deref().and_then(present))
        .or_else(|| present(fallback));
    document
}

pub(crate) const CODE_NOT_UA: &str = "typst::pdf_ua";

/// PDF/UA-1 where the document conforms, else a plain tagged PDF and one
/// `typst::pdf_ua` warning naming every reason it does not ([`not_ua`]).
/// Typst checks conformance at export, so a document that conforms costs one
/// export and one that does not costs two.
///
/// A document with form fields exports plain and silently: a stamped widget
/// carries no accessible name and its appearance fonts are not embedded, so
/// the stamped file would claim a conformance it breaks, for a reason no
/// author can act on.
fn export_pdf(
    document: &PagedDocument,
    world: &QuillWorld,
    has_fields: bool,
) -> Result<(Vec<u8>, Vec<Diagnostic>), RenderError> {
    let plain = || {
        typst_pdf::pdf(document, &PdfOptions::default()).map_err(|e| {
            RenderError::coded(
                "typst::pdf_generation",
                format!("PDF generation failed: {e:?}"),
            )
        })
    };
    if has_fields {
        return Ok((plain()?, Vec::new()));
    }
    let ua = PdfOptions {
        standards: PdfStandards::new(&[PdfStandard::Ua_1])
            .expect("PDF/UA-1 alone is a valid standards list"),
        ..PdfOptions::default()
    };
    let refused = match typst_pdf::pdf(document, &ua) {
        Ok(pdf) => return Ok((pdf, Vec::new())),
        Err(refused) => refused,
    };
    let pdf = plain()?;
    let warning = not_ua(map_typst_errors(&refused, world));
    Ok((pdf, warning.into_iter().collect()))
}

/// Places [`not_ua`] names in its hint before counting the rest.
const NOT_UA_PLACES_NAMED: usize = 5;

/// Typst's PDF/UA-1 refusals as one warning: a document never written for
/// PDF/UA, such as an adopted Typst project, refuses once per equation and
/// image, and a warning apiece buries the render's other warnings. The first
/// refusal anchors it; the hint names the other places.
fn not_ua(refusals: Vec<Diagnostic>) -> Option<Diagnostic> {
    let first = refusals.first()?;
    let reason_of = |d: &Diagnostic| {
        d.message
            .strip_prefix("PDF/UA-1 error: ")
            .unwrap_or(&d.message)
            .to_string()
    };
    let mut reasons: Vec<(String, usize)> = Vec::new();
    let mut hints: Vec<String> = Vec::new();
    for refusal in &refusals {
        let reason = reason_of(refusal);
        match reasons.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, n)) => *n += 1,
            None => reasons.push((reason, 1)),
        }
        if let Some(hint) = &refusal.hint
            && !hints.contains(hint)
        {
            hints.push(hint.clone());
        }
    }
    let message = match reasons.as_slice() {
        [(reason, 1)] => format!("not PDF/UA-1: {reason}"),
        [(reason, _)] => format!("not PDF/UA-1 in {} places: {reason}", refusals.len()),
        _ => format!(
            "not PDF/UA-1 in {} places: {}",
            refusals.len(),
            reasons
                .iter()
                .map(|(reason, n)| format!("{reason} ({n})"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let anchor = first.location.as_ref();
    let mut others: Vec<String> = refusals[1..]
        .iter()
        .filter_map(|d| match (&d.location, anchor) {
            (Some(loc), Some(a)) if a.file == loc.file => {
                Some(format!("{}:{}", loc.line, loc.column))
            }
            (Some(loc), _) => Some(format!("{}:{}:{}", loc.file, loc.line, loc.column)),
            (None, _) => d.path.clone().filter(|_| d.path != first.path),
        })
        .collect();
    others.dedup();
    if !others.is_empty() {
        let mut also = format!(
            "also at {}",
            others[..others.len().min(NOT_UA_PLACES_NAMED)].join(", ")
        );
        if others.len() > NOT_UA_PLACES_NAMED {
            also.push_str(&format!(" and {} more", others.len() - NOT_UA_PLACES_NAMED));
        }
        hints.push(also);
    }

    let mut warning = Diagnostic::new(Severity::Warning, message);
    warning.code = Some(CODE_NOT_UA.to_string());
    warning.location = first.location.clone();
    warning.path = first.path.clone();
    warning.hint = Some(hints.join("; ")).filter(|h| !h.is_empty());
    Some(warning)
}

/// `field_specs` are stamped as AcroForm widgets by the PDF path only, and
/// reported as left out by the DOCX path; the title is written by the PDF and
/// DOCX paths.
pub(crate) fn render_document_pages(
    document: &PagedDocument,
    format: OutputFormat,
    opts: &quillmark_core::types::RenderOptions,
    field_specs: &[FieldSpec],
    fallback_title: &str,
    world: &QuillWorld,
) -> Result<RenderResult, RenderError> {
    let pages = opts.pages.as_deref();
    let ppi = opts.ppi_or_default();
    let title = opts.title.as_deref();
    if matches!(format, OutputFormat::PDF | OutputFormat::DOCX) && pages.is_some() {
        return Err(page_selection_not_supported(format));
    }

    let selected_indices = selected_pages(pages, document.pages().len())?;

    match format {
        OutputFormat::SVG => {
            let artifacts = selected_indices
                .into_iter()
                .map(|idx| {
                    let page = &document.pages()[idx];
                    let svg = typst_svg::svg(page, &SvgOptions::default());
                    Artifact::new(escape_link_hrefs(svg, page).into_bytes(), OutputFormat::SVG)
                })
                .collect();
            Ok(RenderResult::new(artifacts, OutputFormat::SVG))
        }
        OutputFormat::PNG => {
            let scale = quillmark_core::backend::raster_scale(ppi)?;
            // The longest page passing clears every page, and the ppi its
            // refusal names fits them all.
            if let Some(longest) = selected_indices
                .iter()
                .map(|&idx| document.pages()[idx].frame.size())
                .max_by_key(|size| size.max_by_side())
            {
                check_raster_ppi(ppi, longest.x.to_pt() as f32, longest.y.to_pt() as f32)?;
            }
            let mut artifacts = Vec::with_capacity(selected_indices.len());
            for idx in selected_indices {
                let page = &document.pages()[idx];
                let png_data =
                    render_png(page, scale, png::Compression::Balanced).map_err(|e| {
                        RenderError::coded(
                            "typst::png_encoding",
                            format!("PNG encoding failed: {e}"),
                        )
                    })?;
                artifacts.push(Artifact::new(png_data, OutputFormat::PNG));
            }
            Ok(RenderResult::new(artifacts, OutputFormat::PNG))
        }
        OutputFormat::DOCX => {
            let title = titled(document, title, fallback_title)
                .info()
                .title
                .as_ref()
                .map(|t| t.to_string());
            let (bytes, warnings) = crate::docx::export(document, world, title, field_specs);
            let mut result = RenderResult::new(
                vec![Artifact::new(bytes, OutputFormat::DOCX)],
                OutputFormat::DOCX,
            );
            result.warnings = warnings;
            Ok(result)
        }
        OutputFormat::PDF => {
            let document = &titled(document, title, fallback_title);
            let (pdf, warnings) = export_pdf(document, world, !field_specs.is_empty())?;
            let opts = StampOptions {
                actual_size: true,
                ..StampOptions::default()
            };
            let stamped = stamp(pdf, field_specs, &opts)?;
            let mut result = RenderResult::new(
                vec![Artifact::new(stamped.pdf, OutputFormat::PDF)],
                OutputFormat::PDF,
            );
            result.warnings = warnings;
            result.warnings.extend(stamped.warnings);
            Ok(result)
        }
        other => unreachable!("a session refuses {other}, which the backend does not declare"),
    }
}

#[cfg(test)]
mod tests {
    use typst::foundations::{Content, Smart};
    use typst::layout::{Abs, Frame, FrameItem, Point, Sides, Size};
    use typst::syntax::Span;
    use typst::visualize::{Color, Geometry};

    use super::*;
    use typst_layout::Page;

    fn pixels(png: &[u8]) -> Vec<u8> {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png))
            .read_info()
            .expect("a PNG");
        let mut out = vec![0; reader.output_buffer_size().expect("a size")];
        reader.next_frame(&mut out).expect("a frame");
        out
    }

    #[test]
    fn a_page_encodes_to_the_pixels_the_renderer_draws() {
        let side = Abs::pt(24.0);
        let mut frame = Frame::hard(Size::new(side, side));
        for (at, alpha) in [(2.0, 255), (8.0, 128), (14.0, 3)] {
            let fill = Color::from_u8(200, 40, 90, alpha);
            let square = Geometry::Rect(Size::new(Abs::pt(7.5), Abs::pt(7.5))).filled(fill);
            frame.push(
                Point::new(Abs::pt(at), Abs::pt(at)),
                FrameItem::Shape(square, Span::detached()),
            );
        }
        let page = Page {
            frame,
            bleed: Sides::default(),
            fill: Smart::Custom(None),
            numbering: None,
            supplement: Content::empty(),
            number: 1,
        };
        let theirs = typst_render::render(&page, &quillmark_docx::from_typst::render::options(3.0))
            .encode_png()
            .expect("tiny-skia's PNG");
        for level in [png::Compression::Fast, png::Compression::Balanced] {
            let ours = render_png(&page, 3.0, level).expect("a PNG");
            assert_eq!(pixels(&ours), pixels(&theirs));
        }
    }
}
