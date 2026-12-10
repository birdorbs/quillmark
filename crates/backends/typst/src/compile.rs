//! Compiles a plate plus injected JSON data into a Typst paged document, then
//! renders selected pages to output bytes (PDF, SVG, PNG, or DOCX).

use std::collections::HashMap;

use typst::diag::Warned;
use typst::layout::{Frame, FrameItem};
use typst::model::Destination;
use typst::model::Document as _;
use typst::utils::Scalar;
use typst::visualize::Paint;
use typst_layout::{Page, PagedDocument};
use typst_pdf::{PdfOptions, PdfStandard, PdfStandards};
use typst_render::RenderOptions;
use typst_svg::SvgOptions;

use crate::error_mapping::map_typst_errors;
use crate::world::QuillWorld;
use quillmark_core::{
    backend::{check_raster_ppi, page_selection_not_supported, selected_pages},
    error::{Diagnostic, RenderError, RenderResult, Severity},
    types::{Artifact, OutputFormat},
};
use quillmark_pdf::{FieldSpec, StampOptions, stamp};

pub(crate) fn render_options(pixel_per_pt: f32) -> RenderOptions {
    RenderOptions {
        pixel_per_pt: Scalar::new(pixel_per_pt as f64),
        ..Default::default()
    }
}

/// `page` as a PNG at `pixel_per_pt`, compressed at `compression`.
pub(crate) fn render_png(
    page: &Page,
    pixel_per_pt: f32,
    compression: png::Compression,
) -> Result<Vec<u8>, png::EncodingError> {
    let (width, height, rgba) = render_rgba(page, pixel_per_pt);
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(compression);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    writer.finish()?;
    Ok(out)
}

/// Rasterizes `page` to non-premultiplied RGBA, row-major. Only pixels that
/// are neither opaque nor clear are demultiplied, with tiny-skia's own
/// rounding.
pub(crate) fn render_rgba(page: &Page, pixel_per_pt: f32) -> (u32, u32, Vec<u8>) {
    let mut pixmap = typst_render::render(page, &render_options(pixel_per_pt));
    for i in 0..pixmap.pixels().len() {
        let px = pixmap.pixels()[i];
        if !px.is_opaque() && px.alpha() != 0 {
            let c = px.demultiply();
            pixmap.data_mut()[i * 4..i * 4 + 4].copy_from_slice(&[
                c.red(),
                c.green(),
                c.blue(),
                c.alpha(),
            ]);
        }
    }
    (pixmap.width(), pixmap.height(), pixmap.take())
}

/// `comemo`'s cache is process-global and unbounded without eviction; 10 matches
/// typst-cli's watch-loop policy. The age clock is process-global too, so
/// interleaved sessions evict each other's entries early — lost reuse, never a
/// wrong render.
const COMEMO_EVICT_MAX_AGE: usize = 10;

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

/// `page` as SVG, its text drawn as glyph outlines.
pub(crate) fn render_svg(page: &Page) -> String {
    escape_link_hrefs(typst_svg::svg(page, &SvgOptions::default()), page)
}

/// typst-svg writes a link URL into `href` and `xlink:href` with only `"`
/// escaped, so a URL holding `&` or `<` leaves the SVG ill-formed XML. Each
/// URL on the page is known, so an attribute value matching one's written form
/// is rewritten in full.
fn escape_link_hrefs(svg: String, page: &Page) -> String {
    let mut urls = Vec::new();
    collect_urls(&page.frame, &mut urls);
    if let Some(fill) = page.fill_or_white() {
        collect_paint_urls(&fill, &mut urls);
    }
    let fixes: HashMap<String, String> = urls
        .into_iter()
        .filter(|url| url.contains(['&', '<']))
        .map(|url| {
            let written = url.replace('"', "&quot;");
            let escaped = url
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('"', "&quot;");
            (written, escaped)
        })
        .collect();
    if fixes.is_empty() {
        return svg;
    }
    const OPEN: &str = "href=\"";
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg.as_str();
    while let Some(at) = rest.find(OPEN) {
        let value_start = at + OPEN.len();
        let Some(len) = rest[value_start..].find('"') else {
            break;
        };
        let value = &rest[value_start..value_start + len];
        out.push_str(&rest[..value_start]);
        out.push_str(fixes.get(value).map_or(value, String::as_str));
        rest = &rest[value_start + len..];
    }
    out.push_str(rest);
    out
}

/// A tiling's frame renders into the SVG too, so its links count.
fn collect_urls(frame: &Frame, urls: &mut Vec<String>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => collect_urls(&group.frame, urls),
            FrameItem::Link(Destination::Url(url), _) => urls.push(url.as_str().to_string()),
            FrameItem::Shape(shape, _) => {
                let paints = shape
                    .fill
                    .iter()
                    .chain(shape.stroke.iter().map(|s| &s.paint));
                paints.for_each(|paint| collect_paint_urls(paint, urls));
            }
            FrameItem::Text(text) => {
                collect_paint_urls(&text.fill, urls);
                text.stroke
                    .iter()
                    .for_each(|s| collect_paint_urls(&s.paint, urls));
            }
            _ => {}
        }
    }
}

fn collect_paint_urls(paint: &Paint, urls: &mut Vec<String>) {
    if let Paint::Tiling(tiling) = paint {
        collect_urls(tiling.frame(), urls);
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

/// PDF/UA-1 where the document conforms, else a plain tagged PDF with each
/// reason it does not as a `typst::pdf_ua` warning. Typst checks conformance
/// at export, so a document that conforms costs one export and one that does
/// not costs two.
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
    let warnings = map_typst_errors(&refused, world)
        .into_iter()
        .map(|mut diag| {
            let reason = diag
                .message
                .strip_prefix("PDF/UA-1 error: ")
                .unwrap_or(&diag.message);
            diag.message = format!("not PDF/UA-1: {reason}");
            diag.severity = Severity::Warning;
            diag.code = Some(CODE_NOT_UA.to_string());
            diag
        })
        .collect();
    Ok((pdf, warnings))
}

/// `field_specs` are stamped as AcroForm widgets by the PDF path only, and
/// reported as left out by the DOCX path; the title is written by the PDF and
/// DOCX paths.
pub(crate) fn render_document_pages(
    document: &PagedDocument,
    opts: &quillmark_core::types::RenderOptions,
    field_specs: &[FieldSpec],
    fallback_title: &str,
    world: &QuillWorld,
) -> Result<RenderResult, RenderError> {
    let pages = opts.pages.as_deref();
    let format = opts.output_format.unwrap_or(OutputFormat::Pdf);
    let ppi = opts.ppi_or_default();
    let title = opts.title.as_deref();
    if matches!(format, OutputFormat::Pdf | OutputFormat::Docx) && pages.is_some() {
        return Err(page_selection_not_supported(format));
    }

    let selected_indices = selected_pages(pages, document.pages().len())?;

    match format {
        OutputFormat::Svg => {
            let artifacts = selected_indices
                .into_iter()
                .map(|idx| {
                    let page = &document.pages()[idx];
                    let svg = typst_svg::svg(page, &SvgOptions::default());
                    Artifact::new(escape_link_hrefs(svg, page).into_bytes(), OutputFormat::Svg)
                })
                .collect();
            Ok(RenderResult::new(artifacts, OutputFormat::Svg))
        }
        OutputFormat::Png => {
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
                artifacts.push(Artifact::new(png_data, OutputFormat::Png));
            }
            Ok(RenderResult::new(artifacts, OutputFormat::Png))
        }
        OutputFormat::Docx => {
            let title = titled(document, title, fallback_title)
                .info()
                .title
                .as_ref()
                .map(|t| t.to_string());
            let (bytes, warnings) = crate::docx::export(document, world, title, field_specs);
            let mut result = RenderResult::new(
                vec![Artifact::new(bytes, OutputFormat::Docx)],
                OutputFormat::Docx,
            );
            result.warnings = warnings;
            Ok(result)
        }
        OutputFormat::Pdf => {
            let document = &titled(document, title, fallback_title);
            let (pdf, warnings) = export_pdf(document, world, !field_specs.is_empty())?;
            let stamped = stamp(pdf, field_specs, &StampOptions::default())?;
            let mut result = RenderResult::new(
                vec![Artifact::new(stamped.pdf, OutputFormat::Pdf)],
                OutputFormat::Pdf,
            );
            result.warnings = warnings;
            result.warnings.extend(stamped.warnings);
            Ok(result)
        }
    }
}

#[cfg(test)]
mod tests {
    use typst::foundations::{Content, Smart};
    use typst::layout::{Abs, Frame, FrameItem, Point, Sides, Size};
    use typst::syntax::Span;
    use typst::visualize::{Color, Geometry};

    use super::*;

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
        let theirs = typst_render::render(&page, &render_options(3.0))
            .encode_png()
            .expect("tiny-skia's PNG");
        for level in [png::Compression::Fast, png::Compression::Balanced] {
            let ours = render_png(&page, 3.0, level).expect("a PNG");
            assert_eq!(pixels(&ours), pixels(&theirs));
        }
    }
}
