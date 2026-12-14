//! A Typst file as a Word file.
//!
//! ```text
//! cargo run --example typst2docx -- paper.typ [-o paper.docx] [--font-path DIR]...
//! ```
//!
//! The directory of the `.typ` file is the project root. Fonts are the ones
//! Typst embeds and those under each `--font-path`. A `@namespace/name:version`
//! import is read from Typst's package directories, where `typst compile`
//! leaves a package it has downloaded; nothing is fetched. `hints.typ` at the
//! root is `HINTS_TYP` unless the project holds a file of that name.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use quillmark_docx::from_typst::{HINTS_TYP, Options, export};
use typst::diag::{FileError, FileResult, PackageError, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

const USAGE: &str = "usage: typst2docx INPUT.typ [-o OUTPUT.docx] [--font-path DIR]...";

struct Args {
    input: PathBuf,
    output: PathBuf,
    font_paths: Vec<PathBuf>,
}

fn args() -> Option<Args> {
    let mut input = None;
    let mut output = None;
    let mut font_paths = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-o" | "--output") => output = Some(PathBuf::from(args.next()?)),
            Some("--font-path") => font_paths.push(PathBuf::from(args.next()?)),
            Some(flag) if flag.starts_with('-') => return None,
            _ if input.is_none() => input = Some(PathBuf::from(arg)),
            _ => return None,
        }
    }
    let input = input?;
    let output = output.unwrap_or_else(|| input.with_extension("docx"));
    Some(Args {
        input,
        output,
        font_paths,
    })
}

/// The font files under `dir`, at any depth.
fn font_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            font_files(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["ttf", "otf", "ttc", "otc"].contains(&e.to_lowercase().as_str()))
        {
            out.push(path);
        }
    }
}

/// The directories Typst keeps packages in: its data directory, then its
/// cache.
fn package_dirs() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let home = var("HOME");
    let under_home = |rest: &str| home.as_ref().map(|h| h.join(rest));
    let (data, cache) = if cfg!(target_os = "macos") {
        (
            under_home("Library/Application Support"),
            under_home("Library/Caches"),
        )
    } else if cfg!(windows) {
        (var("APPDATA"), var("LOCALAPPDATA"))
    } else {
        (
            var("XDG_DATA_HOME").or_else(|| under_home(".local/share")),
            var("XDG_CACHE_HOME").or_else(|| under_home(".cache")),
        )
    };
    [data, cache]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("typst").join("packages"))
        .collect()
}

/// A project directory as a `World`.
struct Project {
    root: PathBuf,
    main: FileId,
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    packages: Vec<PathBuf>,
    files: Mutex<HashMap<FileId, FileResult<Bytes>>>,
}

impl Project {
    fn new(input: &Path, font_paths: &[PathBuf]) -> Result<Self, String> {
        let input = input
            .canonicalize()
            .map_err(|e| format!("{}: {e}", input.display()))?;
        let root = input.parent().ok_or("the input has no directory")?;
        let name = input
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("the input's name is not UTF-8")?;
        let main = VirtualPath::new(name).map_err(|e| format!("{name}: {e}"))?;

        let mut fonts: Vec<Font> = typst_assets::fonts()
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect();
        let mut files = Vec::new();
        for dir in font_paths {
            font_files(dir, &mut files);
        }
        files.sort();
        for file in files {
            if let Ok(data) = std::fs::read(&file) {
                fonts.extend(Font::iter(Bytes::new(data)));
            }
        }

        Ok(Project {
            root: root.to_path_buf(),
            main: FileId::new(RootedPath::new(VirtualRoot::Project, main)),
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            packages: package_dirs(),
            files: Mutex::new(HashMap::new()),
        })
    }

    fn read(&self, id: FileId) -> FileResult<Bytes> {
        let path = id.get();
        let vpath = path.vpath();
        let shown = || PathBuf::from(vpath.get_without_slash());
        let realize = |root: &Path| vpath.realize(root).map_err(|_| FileError::AccessDenied);
        let on_disk = match path.root() {
            VirtualRoot::Project => realize(&self.root)?,
            VirtualRoot::Package(spec) => {
                let dir = Path::new(spec.namespace.as_str())
                    .join(spec.name.as_str())
                    .join(spec.version.to_string());
                self.packages
                    .iter()
                    .map(|packages| packages.join(&dir))
                    .find(|dir| dir.is_dir())
                    .map(|dir| realize(&dir))
                    .ok_or_else(|| PackageError::NotFound(spec.clone()))??
            }
        };
        match std::fs::read(&on_disk) {
            Ok(data) => Ok(Bytes::new(data)),
            Err(_)
                if matches!(path.root(), VirtualRoot::Project)
                    && vpath.get_without_slash() == "hints.typ" =>
            {
                Ok(Bytes::from_string(HINTS_TYP))
            }
            Err(e) => Err(FileError::from_io(e, &shown())),
        }
    }
}

impl World for Project {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        let bytes = self.file(id)?;
        let text = bytes.as_str().map_err(|_| FileError::InvalidUtf8)?;
        Ok(Source::new(id, text.into()))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files
            .lock()
            .unwrap()
            .entry(id)
            .or_insert_with(|| self.read(id))
            .clone()
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }
    /// The date in UTC, moved by `offset`.
    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
        let days = (now + offset.map_or(0.0, |o| o.seconds()) as i64).div_euclid(86_400);
        // Days since 1970-01-01 as a civil date, after Howard Hinnant's
        // `civil_from_days`.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Datetime::from_ymd(year as i32, month as u8, day as u8)
    }
}

fn print(kind: &str, diagnostics: &[SourceDiagnostic]) {
    for diagnostic in diagnostics {
        eprintln!("{kind}: {}", diagnostic.message);
        for hint in &diagnostic.hints {
            eprintln!("  hint: {}", hint.v);
        }
    }
}

fn main() -> ExitCode {
    let Some(args) = args() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let world = match Project::new(&args.input, &args.font_paths) {
        Ok(world) => world,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };

    let compiled = typst::compile::<PagedDocument>(&world);
    print("warning", &compiled.warnings);
    let live = match compiled.output {
        Ok(live) => live,
        Err(errors) => {
            print("error", &errors);
            return ExitCode::FAILURE;
        }
    };

    let exported = export(&live, &world, &Options::default());
    for notice in &exported.notices {
        eprintln!("notice: {} ({})", notice.message, notice.code);
        if let Some(hint) = &notice.hint {
            eprintln!("  hint: {hint}");
        }
    }
    if let Err(e) = std::fs::write(&args.output, &exported.docx) {
        eprintln!("error: {}: {e}", args.output.display());
        return ExitCode::FAILURE;
    }
    eprintln!("wrote {}", args.output.display());
    ExitCode::SUCCESS
}
