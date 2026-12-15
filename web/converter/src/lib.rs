//! The Typst to Word converter quillmark.dev/typst-to-word/ runs in the browser:
//! [`quillmark_docx::from_typst::export`] over a project the page holds in
//! memory.
//!
//! The browser fetches what the compiler cannot: a `@preview` package a
//! conversion names comes back in [`Conversion::missing`], and the page hands
//! its archive to [`Converter::add_package`] before converting again.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::sync::Mutex;

use quillmark_docx::Options;
use quillmark_docx::from_typst::{HINTS_TYP, export};
use serde::Serialize;
use typst::diag::{FileError, FileResult, PackageError, Severity, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::package::PackageSpec;
use typst::syntax::{DiagSpanKind, FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
fn start() {
    console_error_panic_hook::set_once();
}

/// The fonts and packages that outlive one conversion.
#[wasm_bindgen]
pub struct Converter {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    packages: HashMap<PackageSpec, HashMap<String, Bytes>>,
}

impl Default for Converter {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Converter {
    /// A converter holding the fonts Typst embeds.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Converter {
        let fonts: Vec<Font> = typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect();
        Converter {
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            packages: HashMap::new(),
        }
    }

    /// Adds each face of a font file, ahead of the embedded fonts of the same
    /// family; answers how many faces it held.
    #[wasm_bindgen(js_name = addFont)]
    pub fn add_font(&mut self, data: Vec<u8>) -> usize {
        let added: Vec<Font> = Font::iter(Bytes::new(data)).collect();
        let count = added.len();
        let mut fonts = added;
        fonts.append(&mut self.fonts);
        self.book = LazyHash::new(FontBook::from_fonts(&fonts));
        self.fonts = fonts;
        count
    }

    /// Adds a package from its `.tar.gz`, as Typst Universe serves it, under
    /// its spec, as `@preview/name:1.0.0`.
    #[wasm_bindgen(js_name = addPackage)]
    pub fn add_package(&mut self, spec: &str, archive: &[u8]) -> Result<(), JsError> {
        let spec: PackageSpec = spec.parse().map_err(|e| JsError::new(&format!("{e}")))?;
        let mut files = HashMap::new();
        let gz = flate2::read::GzDecoder::new(archive);
        let mut tar = tar::Archive::new(gz);
        for entry in tar.entries()? {
            let mut entry = entry?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let path = entry
                .path()?
                .to_string_lossy()
                .trim_start_matches("./")
                .to_owned();
            let mut data = Vec::new();
            entry.read_to_end(&mut data)?;
            files.insert(path, Bytes::new(data));
        }
        self.packages.insert(spec, files);
        Ok(())
    }

    /// Converts the project's `main` file. `files` maps each path from the
    /// project root to its bytes.
    pub fn convert(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Map<string, Uint8Array>")] files: js_sys::Map,
        main: &str,
        title: Option<String>,
    ) -> Result<JsValue, JsError> {
        let mut project = HashMap::new();
        for entry in files.entries() {
            let pair: js_sys::Array = entry
                .map_err(|_| JsError::new("files is not a Map"))?
                .into();
            let path = pair
                .get(0)
                .as_string()
                .ok_or_else(|| JsError::new("a path is not a string"))?;
            let bytes = js_sys::Uint8Array::new(&pair.get(1)).to_vec();
            project.insert(path.trim_start_matches('/').to_owned(), Bytes::new(bytes));
        }
        let main = main.trim_start_matches('/');
        let vpath = VirtualPath::new(main).map_err(|e| JsError::new(&format!("{main}: {e:?}")))?;
        let hints = match main.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/hints.typ"),
            None => "hints.typ".to_owned(),
        };
        let world = Project {
            converter: self,
            main: FileId::new(RootedPath::new(VirtualRoot::Project, vpath)),
            files: project,
            hints,
            sources: Mutex::new(HashMap::new()),
            missing: Mutex::new(BTreeSet::new()),
        };
        let conversion = world.convert(title);
        Ok(serde_wasm_bindgen::to_value(&conversion)?)
    }
}

/// What one conversion answers.
#[derive(Serialize)]
pub struct Conversion {
    /// The Word file, when the document compiled.
    #[serde(with = "serde_bytes")]
    pub docx: Option<Vec<u8>>,
    /// The `@preview` packages the document names and the converter lacks.
    pub missing: Vec<String>,
    /// Typst's errors and warnings.
    pub diagnostics: Vec<Diagnostic>,
    /// What the Word file carries less of than the document.
    pub notices: Vec<Notice>,
}

#[derive(Serialize)]
pub struct Diagnostic {
    pub error: bool,
    pub message: String,
    pub hints: Vec<String>,
    /// The file the diagnostic points into, with its 1-based line and column.
    pub file: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

#[derive(Serialize)]
pub struct Notice {
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
    pub count: usize,
    pub pages: Vec<u32>,
}

struct Project<'a> {
    converter: &'a Converter,
    main: FileId,
    files: HashMap<String, Bytes>,
    hints: String,
    sources: Mutex<HashMap<FileId, Source>>,
    missing: Mutex<BTreeSet<String>>,
}

impl Project<'_> {
    fn convert(&self, title: Option<String>) -> Conversion {
        let compiled = typst::compile::<typst_layout::PagedDocument>(self);
        let missing: Vec<String> = self.missing.lock().unwrap().iter().cloned().collect();
        let mut diagnostics: Vec<Diagnostic> = compiled
            .warnings
            .iter()
            .map(|d| self.diagnostic(d))
            .collect();
        let (docx, notices) = match compiled.output {
            Ok(document) => {
                let mut options = Options::default();
                options.title = title;
                let exported = export(&document, self, &options);
                let notices = exported
                    .notices
                    .into_iter()
                    .map(|n| Notice {
                        code: n.code,
                        message: n.message,
                        hint: n.hint,
                        count: n.count,
                        pages: n.pages,
                    })
                    .collect();
                (Some(exported.docx), notices)
            }
            Err(errors) => {
                diagnostics.extend(errors.iter().map(|d| self.diagnostic(d)));
                (None, Vec::new())
            }
        };
        Conversion {
            docx,
            missing,
            diagnostics,
            notices,
        }
    }

    fn diagnostic(&self, d: &SourceDiagnostic) -> Diagnostic {
        let (mut file, mut line, mut column) = (None, None, None);
        let id = match d.span.get() {
            DiagSpanKind::Number { id, .. } | DiagSpanKind::Range { id, .. } => Some(id),
            DiagSpanKind::Detached => None,
        };
        if let Some(id) = id {
            file = Some(self.name(id));
            if let (Some(range), Ok(source)) = (self.range(d.span), self.source(id))
                && let Some((l, c)) = source.lines().byte_to_line_column(range.start)
            {
                line = Some(l + 1);
                column = Some(c + 1);
            }
        }
        Diagnostic {
            error: d.severity == Severity::Error,
            message: d.message.to_string(),
            hints: d.hints.iter().map(|h| h.v.to_string()).collect(),
            file,
            line,
            column,
        }
    }

    fn name(&self, id: FileId) -> String {
        let path = id.vpath().get_without_slash();
        match id.root() {
            VirtualRoot::Project => path.to_owned(),
            VirtualRoot::Package(spec) => format!("{spec}/{path}"),
        }
    }
}

impl World for Project<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.converter.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.converter.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if let Some(source) = self.sources.lock().unwrap().get(&id) {
            return Ok(source.clone());
        }
        let bytes = self.file(id)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| FileError::InvalidUtf8)?;
        let source = Source::new(id, text.trim_start_matches('\u{feff}').to_owned());
        self.sources.lock().unwrap().insert(id, source.clone());
        Ok(source)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        let path = id.vpath().get_without_slash();
        match id.root() {
            VirtualRoot::Project => match self.files.get(path) {
                Some(bytes) => Ok(bytes.clone()),
                None if path == self.hints => Ok(Bytes::from_string(HINTS_TYP)),
                None => Err(FileError::NotFound(path.into())),
            },
            VirtualRoot::Package(spec) => {
                let Some(package) = self.converter.packages.get(spec) else {
                    if spec.namespace == "preview" {
                        self.missing.lock().unwrap().insert(spec.to_string());
                    }
                    return Err(FileError::Package(PackageError::NotFound(spec.clone())));
                };
                package
                    .get(path)
                    .cloned()
                    .ok_or_else(|| FileError::NotFound(path.into()))
            }
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.converter.fonts.get(index).cloned()
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let now = js_sys::Date::new_0();
        let (year, month, day) = match offset {
            None => (now.get_full_year(), now.get_month(), now.get_date()),
            Some(offset) => {
                let ms = now.get_time() + offset.seconds() * 1000.0;
                let shifted = js_sys::Date::new(&JsValue::from_f64(ms));
                (
                    shifted.get_utc_full_year(),
                    shifted.get_utc_month(),
                    shifted.get_utc_date(),
                )
            }
        };
        Datetime::from_ymd(year as i32, month as u8 + 1, day as u8)
    }
}
