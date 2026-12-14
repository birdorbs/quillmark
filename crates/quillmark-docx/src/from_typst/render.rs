//! A page drawn as PNG or SVG, as the reader's pictures and
//! `quillmark-typst`'s raster and vector outputs both draw it.

use std::collections::HashMap;

use typst::layout::{Frame, FrameItem};
use typst::model::Destination;
use typst::utils::Scalar;
use typst::visualize::Paint;
use typst_layout::Page;
use typst_render::RenderOptions;
use typst_svg::SvgOptions;

/// typst-render's options at `pixel_per_pt`.
pub fn options(pixel_per_pt: f32) -> RenderOptions {
    RenderOptions {
        pixel_per_pt: Scalar::new(pixel_per_pt as f64),
        ..Default::default()
    }
}

/// `page` as a PNG at `pixel_per_pt`, compressed at `compression`.
pub fn png(
    page: &Page,
    pixel_per_pt: f32,
    compression: png::Compression,
) -> Result<Vec<u8>, png::EncodingError> {
    let (width, height, rgba) = rgba(page, pixel_per_pt);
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
pub fn rgba(page: &Page, pixel_per_pt: f32) -> (u32, u32, Vec<u8>) {
    let mut pixmap = typst_render::render(page, &options(pixel_per_pt));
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

/// `page` as SVG, its text drawn as glyph outlines.
pub fn svg(page: &Page) -> String {
    escape_link_hrefs(typst_svg::svg(page, &SvgOptions::default()), page)
}

/// typst-svg writes a link URL into `href` and `xlink:href` with only `"`
/// escaped, so a URL holding `&` or `<` leaves the SVG ill-formed XML. Each
/// URL on the page is known, so an attribute value matching one's written form
/// is rewritten in full.
pub fn escape_link_hrefs(svg: String, page: &Page) -> String {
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
