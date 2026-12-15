//! The Typst to Word converter quillmark.dev/typst-to-word/ runs in the browser:
//! [`quillmark_docx::from_typst::export`] over a project the page holds in
//! memory.
//!
//! The browser fetches what the compiler cannot: a `@preview` package a
//! conversion names comes back in [`Conversion::missing`], and the page hands
//! its archive to [`Converter::add_package`] before converting again. The
//! converter holds no font bytes of its own: its book lists every face of the
//! site's font library from a catalog, and a face's file is loaded the first
//! time the compiler asks for that face.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::sync::Mutex;

use quillmark_docx::Options;
use quillmark_docx::from_typst::{HINTS_TYP, export};
use serde::{Deserialize, Serialize};
use typst::diag::{FileError, FileResult, PackageError, Severity, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::package::PackageSpec;
use typst::syntax::{DiagSpanKind, FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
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
    /// The faces the page hands over whole, which the book lists first.
    added: Vec<Font>,
    /// The library's faces, which the book lists after `added`.
    catalog: Catalog,
    /// The library face the book lists at each place past `added`.
    slots: Vec<usize>,
    load: Loader,
    /// Each library file's bytes, once loaded.
    files: Mutex<HashMap<usize, Bytes>>,
    /// Each library face, once parsed, by its place in `catalog.faces`.
    fonts: Mutex<HashMap<usize, Font>>,
    packages: HashMap<PackageSpec, HashMap<String, Bytes>>,
}

/// The site's font library as the converter's book reads it: each file's
/// name, each face of those files with what Typst reads of it, and the other
/// family names a face also answers to.
#[derive(Deserialize)]
pub struct Catalog {
    files: Vec<String>,
    faces: Vec<CatalogFace>,
    /// A face of family `.1` is listed again under family `.0`, after every
    /// face under its own name.
    aliases: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct CatalogFace {
    file: usize,
    index: u32,
    info: FontInfo,
}

/// The page's function from a library file's name to its bytes, or
/// `undefined` when the file cannot be had.
struct Loader(js_sys::Function);

// SAFETY: the converter's WASM runs on one thread, so the function never
// leaves it.
unsafe impl Send for Loader {}
unsafe impl Sync for Loader {}

/// What Typst reads of each face of a font file, as a catalog lists it.
#[wasm_bindgen(js_name = fontInfos)]
pub fn font_infos(data: &[u8]) -> Result<JsValue, JsError> {
    let infos: Vec<FontInfo> = FontInfo::iter(data).collect();
    Ok(serde_wasm_bindgen::to_value(&infos)?)
}

#[wasm_bindgen]
impl Converter {
    /// A converter over the font library `catalog` describes, holding none of
    /// its bytes: `load` answers a library file's bytes, synchronously, the
    /// first time a conversion asks for a face of it.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "unknown")] catalog: JsValue,
        #[wasm_bindgen(unchecked_param_type = "(file: string) => Uint8Array | undefined")]
        load: js_sys::Function,
    ) -> Result<Converter, JsError> {
        let catalog: Catalog = serde_wasm_bindgen::from_value(catalog)?;
        let mut converter = Converter {
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::new()),
            added: Vec::new(),
            catalog,
            slots: Vec::new(),
            load: Loader(load),
            files: Mutex::new(HashMap::new()),
            fonts: Mutex::new(HashMap::new()),
            packages: HashMap::new(),
        };
        converter.index();
        Ok(converter)
    }

    /// Adds each face of a font file, ahead of every library face of the
    /// same family; answers how many faces it held.
    #[wasm_bindgen(js_name = addFont)]
    pub fn add_font(&mut self, data: Vec<u8>) -> usize {
        let mut added: Vec<Font> = Font::iter(Bytes::new(data)).collect();
        let count = added.len();
        added.append(&mut self.added);
        self.added = added;
        self.index();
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
            unloaded: Mutex::new(BTreeSet::new()),
        };
        let conversion = world.convert(title);
        Ok(serde_wasm_bindgen::to_value(&conversion)?)
    }
}

impl Converter {
    /// Lists the added faces, then the library's, then the library's again
    /// under each alias: a face the book lists first wins a tie in Typst's
    /// fallback, so a document naming no font of the library still falls
    /// back to Typst's own default first.
    fn index(&mut self) {
        let faces = &self.catalog.faces;
        let mut infos: Vec<FontInfo> = self.added.iter().map(|f| f.info().clone()).collect();
        infos.extend(faces.iter().map(|f| f.info.clone()));
        self.slots = (0..faces.len()).collect();
        for (alias, family) in &self.catalog.aliases {
            for (i, face) in faces.iter().enumerate() {
                if face.info.family.eq_ignore_ascii_case(family) {
                    infos.push(FontInfo {
                        family: alias.clone(),
                        ..face.info.clone()
                    });
                    self.slots.push(i);
                }
            }
        }
        self.book = LazyHash::new(FontBook::from_infos(infos));
    }

    /// The library face the book lists at `slot` past the added faces, its
    /// file loaded if it is not yet: `Err` names the family of a face whose
    /// file could not be had.
    fn library_font(&self, slot: usize) -> Result<Option<Font>, String> {
        let Some(&face) = self.slots.get(slot) else {
            return Ok(None);
        };
        if let Some(font) = self.fonts.lock().unwrap().get(&face) {
            return Ok(Some(font.clone()));
        }
        let entry = &self.catalog.faces[face];
        let bytes = self
            .file(entry.file)
            .ok_or_else(|| entry.info.family.clone())?;
        let font = Font::new(bytes, entry.index);
        if let Some(font) = &font {
            self.fonts.lock().unwrap().insert(face, font.clone());
        }
        Ok(font)
    }

    /// A library file's bytes, loaded through the page on first use; a file
    /// that cannot be had is asked for again by the next conversion.
    fn file(&self, file: usize) -> Option<Bytes> {
        if let Some(bytes) = self.files.lock().unwrap().get(&file) {
            return Some(bytes.clone());
        }
        let name = JsValue::from_str(self.catalog.files.get(file)?);
        let answer = self.load.0.call1(&JsValue::NULL, &name).ok()?;
        if !answer.is_instance_of::<js_sys::Uint8Array>() {
            return None;
        }
        let bytes = Bytes::new(js_sys::Uint8Array::from(answer).to_vec());
        self.files.lock().unwrap().insert(file, bytes.clone());
        Some(bytes)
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
    /// The families a face of which the converter could not load.
    unloaded: Mutex<BTreeSet<String>>,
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
        diagnostics.extend(self.unloaded.lock().unwrap().iter().map(|family| Diagnostic {
            error: false,
            message: format!("The font {family} could not be downloaded, so a fallback font set its text."),
            hints: vec!["Check the connection and convert again.".to_owned()],
            file: None,
            line: None,
            column: None,
        }));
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
        let added = &self.converter.added;
        if let Some(font) = added.get(index) {
            return Some(font.clone());
        }
        self.converter
            .library_font(index - added.len())
            .unwrap_or_else(|family| {
                self.unloaded.lock().unwrap().insert(family);
                None
            })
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
