//! `qmdocx`: a Typst file as a Word file, through
//! [`quillmark_docx::from_typst::export`].

use std::any::Any;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};

use clap::Parser;
use quillmark_docx::Options;
use quillmark_docx::from_typst::{HINTS_TYP, export};
use typst::diag::{FileError, FileResult, PackageError, PackageResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Dict, Duration, IntoValue};
use typst::syntax::package::PackageSpec;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::datetime::Time;
use typst_kit::diagnostics::termcolor::{ColorChoice, StandardStream};
use typst_kit::diagnostics::{DiagnosticFormat, DiagnosticWorld, emit};
use typst_kit::downloader::Downloader;
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::{FontPath, FontStore};
use typst_kit::packages::{FsPackages, UniversePackages};

/// Writes a Typst file as a .docx that Word edits as its own.
///
/// Notices name what the Word file carries less of than the document. A
/// `@preview` package the package directories lack is downloaded, as `typst
/// compile` does, and `#import "hints.typ"` beside the main file finds the
/// export's hints unless the project holds a file of that name there.
#[derive(Debug, Parser)]
#[command(name = "qmdocx", version, about)]
struct Args {
    /// The Typst file to convert; its extension is `.typ`, and `-` reads it
    /// from stdin
    input: PathBuf,

    /// The .docx to write, `-` for stdout (default: INPUT with a .docx
    /// extension; required when INPUT is `-`)
    output: Option<PathBuf>,

    /// The project root, above which no file is read (default: INPUT's
    /// directory, or the current directory when INPUT is `-`)
    #[arg(long, env = "TYPST_ROOT", value_name = "DIR")]
    root: Option<PathBuf>,

    /// A `sys.inputs` entry; repeat for more
    #[arg(long = "input", value_name = "KEY=VALUE", value_parser = key_value)]
    inputs: Vec<(String, String)>,

    /// A directory searched for fonts, at any depth, whose faces come before
    /// the system's; repeat for more
    #[arg(long = "font-path", env = "TYPST_FONT_PATHS", value_name = "DIR", value_delimiter = ENV_PATH_SEP)]
    font_paths: Vec<PathBuf>,

    /// Use no font installed on the system
    #[arg(long, env = "TYPST_IGNORE_SYSTEM_FONTS")]
    ignore_system_fonts: bool,

    /// Use none of the fonts Typst embeds
    #[arg(long, env = "TYPST_IGNORE_EMBEDDED_FONTS")]
    ignore_embedded_fonts: bool,

    /// The directory local packages are read from (default: Typst's data
    /// directory)
    #[arg(long, env = "TYPST_PACKAGE_PATH", value_name = "DIR")]
    package_path: Option<PathBuf>,

    /// The directory downloaded packages are kept in (default: Typst's cache
    /// directory)
    #[arg(long, env = "TYPST_PACKAGE_CACHE_PATH", value_name = "DIR")]
    package_cache_path: Option<PathBuf>,

    /// The UNIX timestamp `datetime.today()` reads (default: now)
    #[arg(long, env = "SOURCE_DATE_EPOCH", value_name = "SECONDS")]
    creation_timestamp: Option<i64>,

    /// The Word file's title, in place of the one the document sets
    #[arg(long)]
    title: Option<String>,
}

const ENV_PATH_SEP: char = if cfg!(windows) { ';' } else { ':' };

fn key_value(raw: &str) -> Result<(String, String), String> {
    let (key, value) = raw
        .split_once('=')
        .ok_or("expected KEY=VALUE, with an `=`")?;
    if key.trim().is_empty() {
        return Err("the key is empty".into());
    }
    Ok((key.trim().to_owned(), value.to_owned()))
}

/// Package downloads, announced on stderr. The system's certificates are
/// read at the first download, so a run that downloads nothing reads none.
#[derive(Default)]
struct Https(OnceLock<ureq::Agent>);

impl Https {
    fn agent(&self) -> &ureq::Agent {
        self.0.get_or_init(|| {
            // ring over aws-lc-rs: it builds with the C compiler alone on
            // every release target, the static musl ones included. rustls
            // deprecates ring's provider for lacking post-quantum key
            // exchange, which a package download does not need.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
            let native = rustls_native_certs::load_native_certs();
            if native.certs.is_empty() {
                for error in &native.errors {
                    eprintln!("warning: reading the system's certificates: {error}");
                }
            }
            let roots = native
                .certs
                .iter()
                .map(|der| ureq::tls::Certificate::from_der(der).to_owned())
                .collect();
            let tls = ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::Specific(Arc::new(roots)))
                .build();
            ureq::Agent::config_builder()
                .user_agent(concat!("qmdocx/", env!("CARGO_PKG_VERSION")))
                .tls_config(tls)
                .build()
                .into()
        })
    }
}

impl Downloader for Https {
    fn stream(&self, key: &dyn Any, url: &str) -> io::Result<(Option<usize>, Box<dyn Read>)> {
        if let Some(spec) = key.downcast_ref::<PackageSpec>() {
            eprintln!("downloading {spec}");
        }
        let response = self.agent().get(url).call().map_err(|err| match err {
            ureq::Error::StatusCode(404) => io::Error::new(io::ErrorKind::NotFound, err),
            err => io::Error::other(err),
        })?;
        let len = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok());
        Ok((len, Box::new(response.into_body().into_reader())))
    }
}

/// Typst's data and cache directories for packages, as `typst compile`
/// finds them.
fn package_dirs() -> (Option<PathBuf>, Option<PathBuf>) {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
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
    let packages = |dir: PathBuf| dir.join("typst").join("packages");
    (data.map(packages), cache.map(packages))
}

/// The fonts installed on the system, or under `dir` when one is given.
fn scanned(dir: Option<&Path>) -> Vec<(FontPath, FontInfo)> {
    let mut db = fontdb::Database::new();
    match dir {
        Some(dir) => db.load_fonts_dir(dir),
        None => db.load_system_fonts(),
    }
    db.faces()
        .filter_map(|face| {
            let (fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _)) = &face.source
            else {
                return None;
            };
            let info = db.with_face_data(face.id, FontInfo::new)??;
            Some((
                FontPath {
                    path: path.clone(),
                    index: face.index,
                },
                info,
            ))
        })
        .collect()
}

/// The project's files, and each package's from the data directory, the
/// cache, or Typst Universe into the cache.
struct Files {
    project: FsRoot,
    hints: String,
    /// The main file's source when it is read from stdin, at [`STDIN`].
    stdin: Option<Bytes>,
    data: Option<FsPackages>,
    cache: Option<FsPackages>,
    universe: UniversePackages,
}

impl Files {
    fn package(&self, spec: &PackageSpec) -> PackageResult<FsRoot> {
        if let Some(root) = self.data.as_ref().and_then(|data| data.obtain(spec)) {
            return Ok(root);
        }
        let Some(cache) = &self.cache else {
            return Err(PackageError::NotFound(spec.clone()));
        };
        if let Some(root) = cache.obtain(spec) {
            return Ok(root);
        }
        if spec.namespace == UniversePackages::NAMESPACE {
            let mut archive = self.universe.package(spec)?;
            cache.store(spec, |dir| {
                archive
                    .unpack(dir)
                    .map_err(|e| PackageError::MalformedArchive(Some(e.to_string().into())))
            })?;
        }
        cache
            .obtain(spec)
            .ok_or_else(|| PackageError::NotFound(spec.clone()))
    }
}

/// `HINTS_TYP` is `hints.typ` beside the main file when the project holds
/// none there.
impl FileLoader for Files {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        let vpath = id.vpath();
        match id.root() {
            VirtualRoot::Package(spec) => self.package(spec)?.load(vpath),
            VirtualRoot::Project if vpath.get_without_slash() == STDIN => match &self.stdin {
                Some(source) => Ok(source.clone()),
                None => self.project.load(vpath),
            },
            VirtualRoot::Project => match self.project.load(vpath) {
                Err(FileError::NotFound(_)) if vpath.get_without_slash() == self.hints => {
                    Ok(Bytes::from_string(HINTS_TYP))
                }
                loaded => loaded,
            },
        }
    }
}

/// The path in the project the main file read from stdin sits at, which no
/// file on disk backs.
const STDIN: &str = "stdin.typ";

struct Project {
    root: PathBuf,
    stdin: bool,
    main: FileId,
    library: LazyHash<Library>,
    fonts: FontStore,
    files: FileStore<Files>,
    time: Time,
}

impl Project {
    fn new(args: &Args) -> Result<Self, String> {
        let shown = |path: &Path, e: io::Error| format!("{}: {e}", path.display());
        let stdin = if is_stdin(&args.input) {
            let mut source = Vec::new();
            io::stdin()
                .read_to_end(&mut source)
                .map_err(|e| format!("stdin: {e}"))?;
            Some(Bytes::new(source))
        } else {
            None
        };
        let (root, main) = match &stdin {
            Some(_) => {
                let root = match &args.root {
                    Some(root) => root,
                    None => Path::new("."),
                };
                let root = root.canonicalize().map_err(|e| shown(root, e))?;
                (root, VirtualPath::new(STDIN).map_err(|e| e.to_string())?)
            }
            None => {
                let input = args
                    .input
                    .canonicalize()
                    .map_err(|e| shown(&args.input, e))?;
                let root = match &args.root {
                    Some(root) => root.canonicalize().map_err(|e| shown(root, e))?,
                    None => input
                        .parent()
                        .ok_or("the input has no directory")?
                        .to_path_buf(),
                };
                let main = VirtualPath::virtualize(&root, &input).map_err(|_| {
                    format!(
                        "{} is outside the root {}, or its path is not UTF-8",
                        args.input.display(),
                        root.display()
                    )
                })?;
                (root, main)
            }
        };
        let hints = match main.get_without_slash().rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/hints.typ"),
            None => "hints.typ".to_owned(),
        };

        let inputs: Dict = args
            .inputs
            .iter()
            .map(|(k, v)| (k.as_str().into(), v.as_str().into_value()))
            .collect();
        let library = Library::builder().with_inputs(inputs).build();

        // A family's first face wins, so the user's fonts come before the
        // system's, and both before the ones Typst embeds.
        let mut fonts = FontStore::new();
        for dir in &args.font_paths {
            fonts.extend(scanned(Some(dir)));
        }
        if !args.ignore_system_fonts {
            fonts.extend(scanned(None));
        }
        if !args.ignore_embedded_fonts {
            fonts.extend(typst_kit::fonts::embedded());
        }

        let (data, cache) = package_dirs();
        let files = Files {
            project: FsRoot::new(root.clone()),
            hints,
            stdin: stdin.clone(),
            data: args.package_path.clone().or(data).map(FsPackages::new),
            cache: args
                .package_cache_path
                .clone()
                .or(cache)
                .map(FsPackages::new),
            universe: UniversePackages::new(Https::default()),
        };

        let time = match args.creation_timestamp {
            Some(seconds) => Time::fixed_timestamp(seconds).map_err(|e| e.to_string())?,
            None => Time::system(),
        };

        Ok(Project {
            main: FileId::new(RootedPath::new(VirtualRoot::Project, main)),
            library: LazyHash::new(library),
            files: FileStore::new(files),
            root,
            stdin: stdin.is_some(),
            fonts,
            time,
        })
    }
}

impl World for Project {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.source(id)
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.file(id)
    }
    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }
    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}

impl DiagnosticWorld for Project {
    fn name(&self, id: FileId) -> String {
        let vpath = id.vpath().get_without_slash();
        match id.root() {
            VirtualRoot::Project if self.stdin && id == self.main => "<stdin>".to_owned(),
            VirtualRoot::Project => {
                let path = self.root.join(vpath);
                let cwd = std::env::current_dir()
                    .and_then(|cwd| cwd.canonicalize())
                    .unwrap_or_default();
                path.strip_prefix(&cwd)
                    .unwrap_or(&path)
                    .display()
                    .to_string()
            }
            VirtualRoot::Package(spec) => format!("{spec}/{vpath}"),
        }
    }
}

fn report(world: &Project, diagnostics: &[SourceDiagnostic]) {
    let color = if io::stderr().is_terminal() {
        ColorChoice::Auto
    } else {
        ColorChoice::Never
    };
    let mut stderr = StandardStream::stderr(color);
    if emit(&mut stderr, world, diagnostics, DiagnosticFormat::Human).is_err() {
        for diagnostic in diagnostics {
            eprintln!("{:?}: {}", diagnostic.severity, diagnostic.message);
        }
    }
}

fn is_stdin(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn main() -> ExitCode {
    let args = Args::parse();
    if is_stdin(&args.input) && args.output.is_none() {
        eprintln!("error: reading from stdin, qmdocx needs an OUTPUT, a path or `-` for stdout");
        return ExitCode::from(2);
    }
    let typst = is_stdin(&args.input)
        || args
            .input
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("typ"));
    if !typst {
        eprintln!(
            "error: {} is not a .typ file; qmdocx reads Typst",
            args.input.display()
        );
        return ExitCode::from(2);
    }
    let output = args
        .output
        .clone()
        .unwrap_or_else(|| args.input.with_extension("docx"));
    // Two sources from a shell's `*.typ`.
    if output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("typ"))
    {
        eprintln!(
            "error: OUTPUT {} is a .typ file; qmdocx converts one INPUT at a time",
            output.display()
        );
        return ExitCode::from(2);
    }
    let world = match Project::new(&args) {
        Ok(world) => world,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };

    let compiled = typst::compile::<typst_layout::PagedDocument>(&world);
    report(&world, &compiled.warnings);
    let live = match compiled.output {
        Ok(live) => live,
        Err(errors) => {
            report(&world, &errors);
            return ExitCode::FAILURE;
        }
    };

    let mut options = Options::default();
    options.title = args.title.clone();
    let exported = export(&live, &world, &options);
    for notice in &exported.notices {
        eprintln!("notice: {} ({})", notice.message, notice.code);
        if let Some(hint) = &notice.hint {
            eprintln!("  = hint: {hint}");
        }
    }

    let written = if output.as_os_str() == "-" {
        io::stdout().lock().write_all(&exported.docx)
    } else {
        std::fs::write(&output, &exported.docx)
    };
    if let Err(e) = written {
        eprintln!("error: {}: {e}", output.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
