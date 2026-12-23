use std::borrow::Cow;

/// A format a backend renders to: the id a host asks for it by, and its MIME
/// type. The constants are the built-in backends' formats; another backend
/// declares its own with [`new`](Self::new).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutputFormat {
    id: &'static str,
    mime_type: &'static str,
}

impl OutputFormat {
    pub const PDF: Self = Self::new("pdf", "application/pdf");
    pub const SVG: Self = Self::new("svg", "image/svg+xml");
    pub const PNG: Self = Self::new("png", "image/png");
    /// A Word document.
    pub const DOCX: Self = Self::new(
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    );

    /// The built-in backends' formats, in a stable order: what a string parses
    /// to. A format of another backend is found by its id in
    /// [`Backend::supported_formats`](crate::backend::Backend::supported_formats).
    ///
    /// A slice, not an array: an array's length is part of its type, so one more
    /// format would break every caller that names this type.
    pub const BUILT_IN: &'static [Self] = &[Self::PDF, Self::SVG, Self::PNG, Self::DOCX];

    /// `id` is lowercase, and for a format of one file is its extension.
    pub const fn new(id: &'static str, mime_type: &'static str) -> Self {
        Self { id, mime_type }
    }

    /// The id: the format ↔ string mapping every binding and the CLI share.
    pub const fn as_str(&self) -> &'static str {
        self.id
    }

    /// The IANA MIME type.
    pub const fn mime_type(&self) -> &'static str {
        self.mime_type
    }
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when a string names none of [`OutputFormat::BUILT_IN`]. The
/// field is the input as parsed, lowercased.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOutputFormatError(pub String);

impl ParseOutputFormatError {
    pub fn new(input: impl Into<String>) -> Self {
        Self(input.into())
    }
}

impl std::fmt::Display for ParseOutputFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let choices: Vec<&str> = OutputFormat::BUILT_IN
            .iter()
            .map(|fmt| fmt.as_str())
            .collect();
        write!(
            f,
            "Invalid output format: {}. Must be one of: {}",
            self.0,
            choices.join(", ")
        )
    }
}

impl std::error::Error for ParseOutputFormatError {}

impl std::str::FromStr for OutputFormat {
    type Err = ParseOutputFormatError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let id = s.to_lowercase();
        OutputFormat::BUILT_IN
            .iter()
            .copied()
            .find(|format| format.id == id)
            .ok_or(ParseOutputFormatError(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn output_format_str_round_trips() {
        for &fmt in OutputFormat::BUILT_IN {
            assert_eq!(OutputFormat::from_str(fmt.as_str()), Ok(fmt));
            assert_eq!(fmt.to_string(), fmt.as_str());
            assert_eq!(
                OutputFormat::from_str(&fmt.as_str().to_uppercase()),
                Ok(fmt)
            );
        }
    }

    #[test]
    fn unknown_output_format_names_the_input_lowercased() {
        assert_eq!(
            OutputFormat::from_str("Odt"),
            Err(ParseOutputFormatError::new("odt"))
        );
    }
}

/// One file a render produced.
#[derive(Debug)]
#[non_exhaustive]
pub struct Artifact {
    pub bytes: Vec<u8>,
    /// The format the render was asked for, the same on each of its files.
    pub output_format: OutputFormat,
    /// What `bytes` are: the format's own MIME type, or a file's of a set.
    pub mime_type: Cow<'static, str>,
    /// Where the file goes among the render's, for a format whose files name
    /// each other, such as a web page and its stylesheet. `None` for a file
    /// that stands alone, a whole document or one page of it, which the host
    /// names.
    ///
    /// Either every file of a render has a path or none does, each path
    /// satisfies [`is_artifact_path`], no two differ by case alone, and the
    /// first file is the one to open. The session refuses a render that breaks
    /// this.
    pub path: Option<String>,
}

impl Artifact {
    /// A file that stands alone.
    pub fn new(bytes: Vec<u8>, output_format: OutputFormat) -> Self {
        Self {
            bytes,
            output_format,
            mime_type: Cow::Borrowed(output_format.mime_type()),
            path: None,
        }
    }

    /// The file as one of a set, at `path` and of `mime_type`.
    pub fn at(mut self, path: impl Into<String>, mime_type: impl Into<Cow<'static, str>>) -> Self {
        self.path = Some(path.into());
        self.mime_type = mime_type.into();
        self
    }
}

/// The longest artifact path, in bytes.
pub const ARTIFACT_PATH_MAX_LEN: usize = 1024;

/// Whether `s` can be an [`Artifact::path`]: segments of ASCII letters, digits,
/// `.`, `-` and `_`, joined by `/`, none empty or ending in `.`, at most
/// [`ARTIFACT_PATH_MAX_LEN`] bytes. Every other string is reserved, so the
/// grammar can loosen and never tighten.
///
/// An attachment key can break this, by ending a segment in `.`, and two keys can
/// differ by case alone, so a backend naming files after keys maps them.
///
/// A host writing files joins a path under a directory of its own. Some
/// systems refuse a name this admits, as Windows does `aux.tex`.
pub fn is_artifact_path(s: &str) -> bool {
    s.len() <= ARTIFACT_PATH_MAX_LEN
        && s.split('/').all(|seg| {
            !seg.is_empty()
                && !seg.ends_with('.')
                && seg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        })
}

/// Options for one render.
///
/// Built from [`Default`] and narrowed by the `with_*` setters:
///
/// ```
/// use quillmark_core::types::{OutputFormat, RenderOptions};
///
/// let opts = RenderOptions::default()
///     .with_output_format(OutputFormat::PNG)
///     .with_ppi(300.0);
/// ```
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct RenderOptions {
    /// `None` is the backend's first format. Backends' formats are told apart
    /// by id.
    pub output_format: Option<OutputFormat>,
    /// Pixels per inch for raster output formats (e.g., PNG).
    /// Ignored for vector/document formats (PDF, SVG, DOCX).
    /// `None` resolves to [`RenderOptions::DEFAULT_PPI`] through
    /// [`ppi_or_default`](RenderOptions::ppi_or_default).
    ///
    /// Must be finite and positive, and small enough to keep both sides of every
    /// rendered page within [`MAX_RASTER_SIDE`](crate::backend::MAX_RASTER_SIDE); a
    /// raster backend refuses anything else with a
    /// `backend::invalid_raster_scale`
    /// [`RenderError`](crate::error::RenderError).
    pub ppi: Option<f32>,
    /// Optional 0-based page indices to render (e.g., `vec![0, 2]` for
    /// the first and third pages). `None` renders all pages. Any index
    /// `>= page_count` fails with a `RenderError` carrying the
    /// `backend::page_index_out_of_bounds` code: call
    /// `LiveSession::page_count()` first if validation is needed. A format the
    /// backend emits whole — PDF on both built-in backends — fails with
    /// `backend::page_selection_not_supported` when this is `Some`, and so does
    /// DOCX, which Word paginates itself.
    pub pages: Option<Vec<usize>>,
    /// Populate [`RenderResult::regions`](crate::error::RenderResult) with the
    /// schema-field geometry sidecar, for consumers without a live session.
    /// Default `false`, so exports pay no introspection cost.
    ///
    /// The sidecar always describes the **whole document**: page indices are
    /// document-space and unaffected by a `pages` subset selection.
    pub regions: bool,
    /// The document title: what a viewer shows in its title bar and a screen
    /// reader announces on open. Overrides the plate's own
    /// `set document(title: ..)`, which overrides the quill's `description`.
    /// Each is trimmed, and a blank one counts as absent. Read by PDF and DOCX,
    /// ignored by SVG and PNG, and by the acroform backend, whose base PDF
    /// carries its own metadata.
    pub title: Option<String>,
}

impl RenderOptions {
    /// The pixels per inch every raster backend uses when [`ppi`](Self::ppi) is
    /// `None`: 2x at 72 pt/inch.
    pub const DEFAULT_PPI: f32 = 144.0;

    /// [`ppi`](Self::ppi), or [`DEFAULT_PPI`](Self::DEFAULT_PPI).
    pub fn ppi_or_default(&self) -> f32 {
        self.ppi.unwrap_or(Self::DEFAULT_PPI)
    }

    pub fn with_output_format(mut self, output_format: OutputFormat) -> Self {
        self.output_format = Some(output_format);
        self
    }

    pub fn with_ppi(mut self, ppi: f32) -> Self {
        self.ppi = Some(ppi);
        self
    }

    pub fn with_pages(mut self, pages: Vec<usize>) -> Self {
        self.pages = Some(pages);
        self
    }

    pub fn with_regions(mut self, regions: bool) -> Self {
        self.regions = regions;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}
