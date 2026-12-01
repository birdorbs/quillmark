//! The quill around a Typst project: [`adopt`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use quillmark_core::error::{Diagnostic, RenderError, Severity};
use quillmark_core::quill::CalendarDate;
use typst::diag::{FileResult, PackageError, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem};
use typst::syntax::package::PackageSpec;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::FontInfo;
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::{FontPath, FontStore};
use typst_kit::packages::FsPackages;
use typst_layout::PagedDocument;

use crate::helper::{HELPER_NAME, HELPER_NAMESPACE};

/// Where [`adopt`] looks for what the project reaches outside its root.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct AdoptSources {
    /// Package directories in Typst's `{namespace}/{name}/{version}` layout,
    /// searched before Typst's data directory and package cache.
    pub package_paths: Vec<PathBuf>,
    /// Whether Typst's data directory and package cache are searched.
    pub system_packages: bool,
    /// Font directories, searched recursively, before the system's fonts.
    pub font_paths: Vec<PathBuf>,
    /// Whether the machine's installed fonts are loaded.
    pub system_fonts: bool,
}

impl AdoptSources {
    /// What `typst compile` reads by default, but for downloads: Typst's data
    /// directory and package cache, and the installed fonts.
    pub fn system() -> Self {
        Self {
            package_paths: Vec::new(),
            system_packages: true,
            font_paths: Vec::new(),
            system_fonts: true,
        }
    }
}

/// The files [`adopt`] adds to a project's root.
#[non_exhaustive]
pub struct Adoption {
    /// Paths from the project root, every component a plain name.
    pub files: Vec<(PathBuf, Vec<u8>)>,
    /// Each vendored package's spec, as `@namespace/name:version`.
    pub packages: Vec<String>,
    /// Each copied face that came from the machine's installed fonts, by family,
    /// beside the file it was read from: its licence is the adopter's to check.
    pub system_fonts: Vec<(String, PathBuf)>,
    /// The pages the project compiled to here: a render of the quill laying it
    /// out on a different count has drifted from `typst compile`.
    pub pages: usize,
}

/// Where a face the compile used was loaded from.
enum FaceOrigin {
    /// A file under `--font-path` or among the installed fonts.
    File { path: PathBuf, system: bool },
    /// One of Typst's embedded faces.
    Embedded,
}

struct Loader {
    project: FsRoot,
    packages: Vec<FsPackages>,
}

impl Loader {
    fn package_root(&self, spec: &PackageSpec) -> Result<FsRoot, PackageError> {
        self.packages
            .iter()
            .find_map(|packages| packages.obtain(spec))
            .ok_or_else(|| PackageError::NotFound(spec.clone()))
    }
}

impl FileLoader for Loader {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        match id.root() {
            VirtualRoot::Project => self.project.load(id.vpath()),
            VirtualRoot::Package(spec) => self.package_root(spec)?.load(id.vpath()),
        }
    }
}

struct AdoptWorld {
    library: LazyHash<Library>,
    fonts: FontStore,
    origins: Vec<FaceOrigin>,
    files: FileStore<Loader>,
    main: FileId,
    today: CalendarDate,
}

impl World for AdoptWorld {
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

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        let today = self.today;
        Datetime::from_ymd(today.year(), today.month(), today.day())
    }
}

/// The quill around the Typst project at `root` whose main file is `main`, a
/// path from `root`: a `Quill.yaml` naming `main` as the plate, each package
/// the compile reaches vendored under `packages/`, and each face it sets text
/// in that the project does not hold copied under `fonts/`.
///
/// The project compiles once here, reading what a render never does: the
/// packages and fonts `sources` names and Typst's embedded faces. It fetches
/// nothing. `datetime.today()` reads `today`, as in a render.
///
/// Fails with `typst::adopt_compile` and the compile's errors when the
/// project does not compile, naming a package found in no source, and with
/// `typst::adopt_helper` when it imports the helper package a render
/// generates.
pub fn adopt(
    root: &Path,
    main: &Path,
    name: &str,
    sources: &AdoptSources,
    today: CalendarDate,
) -> Result<Adoption, RenderError> {
    let main_vpath =
        VirtualPath::new(main.to_string_lossy().replace('\\', "/").as_str()).map_err(|e| {
            RenderError::coded(
                "typst::adopt_compile",
                format!("'{}' is not a path Typst reads: {e}", main.display()),
            )
        })?;
    let mut world = adopt_world(root, main_vpath, sources, today);
    let typst::diag::Warned { output, .. } = typst::compile::<PagedDocument>(&world);
    let document = output.map_err(|errors| compile_failure(&errors[..], &world))?;

    let (loader, accessed) = world.files.dependencies();
    let mut package_roots: BTreeMap<String, (PackageSpec, FsRoot)> = BTreeMap::new();
    for id in accessed {
        if let VirtualRoot::Package(spec) = id.root()
            && let Ok(root) = loader.package_root(spec)
        {
            package_roots.insert(spec.to_string(), (spec.clone(), root));
        }
    }

    let mut files = Vec::new();
    files.push((
        PathBuf::from("Quill.yaml"),
        quill_yaml(name, main).into_bytes(),
    ));

    let mut packages = Vec::new();
    for (shown, (spec, package_root)) in &package_roots {
        if spec.namespace == HELPER_NAMESPACE && spec.name == HELPER_NAME {
            return Err(RenderError::coded(
                "typst::adopt_helper",
                format!(
                    "the project imports {shown}, which a render generates from a document's \
                     data: it is a workspace export, whose quill already exists; copy an edited \
                     plate back into that quill instead"
                ),
            ));
        }
        let target = PathBuf::from(crate::workspace::PACKAGES_DIR)
            .join(format!("{}-{}", spec.name, spec.version));
        for (path, contents) in read_dir_files(package_root.path())? {
            let contents = if path == Path::new("typst.toml") {
                with_namespace(&String::from_utf8_lossy(&contents), &spec.namespace).into_bytes()
            } else {
                contents
            };
            files.push((target.join(path), contents));
        }
        packages.push(shown.clone());
    }

    let root_canonical = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut used = BTreeSet::new();
    for page in document.pages() {
        used_faces(&page.frame, &world, &mut used);
    }
    let mut system_fonts = Vec::new();
    let mut written: BTreeSet<PathBuf> = BTreeSet::new();
    let mut copied_files: BTreeSet<PathBuf> = BTreeSet::new();
    for index in used {
        let Some(font) = world.fonts.font(index) else {
            continue;
        };
        let (bytes, file_name) = match &world.origins[index] {
            FaceOrigin::File { path, system } => {
                let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
                if canonical.starts_with(&root_canonical) || !copied_files.insert(canonical) {
                    continue;
                }
                if *system {
                    system_fonts.push((font.info().family.clone(), path.clone()));
                }
                let bytes = std::fs::read(path).map_err(|e| {
                    RenderError::coded(
                        "typst::adopt_io",
                        format!("Failed to read font '{}': {e}", path.display()),
                    )
                })?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "font.ttf".to_string());
                (bytes, name)
            }
            FaceOrigin::Embedded => (font.data().to_vec(), embedded_file_name(&font)),
        };
        let mut path = PathBuf::from(crate::workspace::FONTS_DIR).join(&file_name);
        let mut n = 1;
        while written.contains(&path) || root.join(&path).exists() {
            n += 1;
            path = PathBuf::from(crate::workspace::FONTS_DIR).join(format!("{n}-{file_name}"));
        }
        written.insert(path.clone());
        files.push((path, bytes));
    }

    Ok(Adoption {
        files,
        packages,
        system_fonts,
        pages: document.pages().len(),
    })
}

fn adopt_world(
    root: &Path,
    main: VirtualPath,
    sources: &AdoptSources,
    today: CalendarDate,
) -> AdoptWorld {
    let mut packages: Vec<FsPackages> = sources.package_paths.iter().map(FsPackages::new).collect();
    if sources.system_packages {
        packages.extend(typst_package_dirs().into_iter().map(FsPackages::new));
    }

    let mut fonts = FontStore::new();
    let mut origins = Vec::new();
    for dir in &sources.font_paths {
        for (path, info) in scan(|db| db.load_fonts_dir(dir)) {
            origins.push(FaceOrigin::File {
                path: path.path.clone(),
                system: false,
            });
            fonts.push((path, info));
        }
    }
    // An embedded face wins a family the installed fonts also hold, so adopt
    // copies no installed font it can do without.
    for (font, info) in typst_kit::fonts::embedded() {
        origins.push(FaceOrigin::Embedded);
        fonts.push((font, info));
    }
    if sources.system_fonts {
        for (path, info) in scan(fontdb::Database::load_system_fonts) {
            origins.push(FaceOrigin::File {
                path: path.path.clone(),
                system: true,
            });
            fonts.push((path, info));
        }
    }

    AdoptWorld {
        library: LazyHash::new(Library::default()),
        fonts,
        origins,
        files: FileStore::new(Loader {
            project: FsRoot::new(root.to_path_buf()),
            packages,
        }),
        main: FileId::new(RootedPath::new(VirtualRoot::Project, main)),
        today,
    }
}

/// Each face `load` puts in a font database, by file.
fn scan(load: impl FnOnce(&mut fontdb::Database)) -> Vec<(FontPath, FontInfo)> {
    let mut db = fontdb::Database::new();
    load(&mut db);
    db.faces()
        .filter_map(|face| {
            let path = match &face.source {
                fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => path,
                fontdb::Source::Binary(_) => return None,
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

/// Typst's package data directory and package cache, where `typst` reads and
/// stores packages on this platform.
fn typst_package_dirs() -> Vec<PathBuf> {
    let env = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let home = env("HOME");
    let (data, cache) = if cfg!(target_os = "windows") {
        (env("APPDATA"), env("LOCALAPPDATA"))
    } else if cfg!(target_os = "macos") {
        let lib = home.map(|h| h.join("Library"));
        (
            lib.as_ref().map(|l| l.join("Application Support")),
            lib.map(|l| l.join("Caches")),
        )
    } else {
        (
            env("XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local/share"))),
            env("XDG_CACHE_HOME").or_else(|| home.map(|h| h.join(".cache"))),
        )
    };
    [data, cache]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("typst").join("packages"))
        .collect()
}

fn compile_failure(errors: &[SourceDiagnostic], world: &AdoptWorld) -> RenderError {
    RenderError::new(
        errors
            .iter()
            .map(|error| {
                let at = error.span.id().map(|id| {
                    let file = match id.root() {
                        VirtualRoot::Project => id.vpath().get_without_slash().to_string(),
                        VirtualRoot::Package(spec) => {
                            format!("{spec}/{}", id.vpath().get_without_slash())
                        }
                    };
                    let line = world
                        .source(id)
                        .ok()
                        .zip(typst::WorldExt::range(world, error.span))
                        .map(|(source, range)| {
                            let before = source.text().get(..range.start).unwrap_or_default();
                            format!(":{}", before.matches('\n').count() + 1)
                        })
                        .unwrap_or_default();
                    format!("{file}{line}: ")
                });
                let mut diagnostic = Diagnostic::new(
                    Severity::Error,
                    format!("{}{}", at.unwrap_or_default(), error.message),
                )
                .with_code("typst::adopt_compile".to_string());
                if error.message.contains("package") && error.message.contains("not found") {
                    diagnostic = diagnostic.with_hint(
                        "Adopt reads packages from Typst's cache and never downloads one: run \
                         `typst compile` on the project once, then adopt it again."
                            .to_string(),
                    );
                } else if let Some(hint) = error.hints.first() {
                    diagnostic = diagnostic.with_hint(hint.v.to_string());
                }
                diagnostic
            })
            .collect(),
    )
}

/// The index of each face a glyph on the page was set in.
fn used_faces(frame: &Frame, world: &AdoptWorld, used: &mut BTreeSet<usize>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Group(group) => used_faces(&group.frame, world, used),
            FrameItem::Text(text) => {
                let font = text.font.font();
                let book = world.fonts.book();
                if let Some(index) = (0..)
                    .map_while(|i| book.info(i).map(|info| (i, info)))
                    .filter(|(_, info)| *info == font.info())
                    .map(|(i, _)| i)
                    .find(|&i| world.fonts.font(i).is_some_and(|f| f == *font))
                {
                    used.insert(index);
                }
            }
            _ => {}
        }
    }
}

/// An embedded face's file name, from its PostScript name.
fn embedded_file_name(font: &Font) -> String {
    let data = font.data();
    let ext = if data.starts_with(b"OTTO") {
        "otf"
    } else {
        "ttf"
    };
    let name = ttf_parser::Face::parse(data, font.index())
        .ok()
        .and_then(|face| {
            face.names()
                .into_iter()
                .find(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME && n.is_unicode())
                .and_then(|n| n.to_string())
        })
        .unwrap_or_else(|| font.info().family.replace(' ', ""));
    format!("{name}.{ext}")
}

/// Each file under `dir`, by its path from `dir`.
fn read_dir_files(dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, RenderError> {
    let io = |e: std::io::Error| {
        RenderError::coded(
            "typst::adopt_io",
            format!("Failed to read package '{}': {e}", dir.display()),
        )
    };
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for entry in std::fs::read_dir(dir.join(&rel)).map_err(io)? {
            let entry = entry.map_err(io)?;
            let path = rel.join(entry.file_name());
            let kind = entry.file_type().map_err(io)?;
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                out.push((path.clone(), std::fs::read(dir.join(&path)).map_err(io)?));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// `manifest` with `namespace` under `[package]`, the one key a vendored
/// manifest needs to resolve under the namespace its importers name.
fn with_namespace(manifest: &str, namespace: &str) -> String {
    let mut out = String::with_capacity(manifest.len() + 32);
    let mut in_package = false;
    let mut placed = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
        } else if in_package && trimmed.starts_with("namespace") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if trimmed == "[package]" && !placed {
            out.push_str(&format!("namespace = \"{namespace}\"\n"));
            placed = true;
        }
    }
    out
}

/// A JSON string is a YAML double-quoted scalar, so no name or path can
/// close or retype the value it is written into.
fn quill_yaml(name: &str, main: &Path) -> String {
    let quoted = |s: &str| serde_json::Value::from(s).to_string();
    let plate = main.to_string_lossy().replace('\\', "/");
    let description = quoted(&format!("Adopted from the Typst project {plate}."));
    let (name, plate) = (quoted(name), quoted(&plate));
    format!(
        "quill:\n  name: {name}\n  version: 0.1.0\n  backend: typst\n  \
         description: {description}\n\n\
         typst:\n  plate_file: {plate}\n\n\
         schema:\n  main:\n    description: The plate renders the project as it is; no field \
         fills it yet.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_gains_the_namespace_its_importers_name() {
        let manifest = "[package]\nname = \"p\"\nnamespace = \"local\"\nversion = \"0.1.0\"\n\
                        entrypoint = \"lib.typ\"\n\n[tool.x]\nnamespace = \"kept\"\n";
        let info = crate::world::parse_package_toml(&with_namespace(manifest, "preview"))
            .expect("manifest parses");
        assert_eq!(info.namespace, "preview");
        assert!(with_namespace(manifest, "preview").contains("namespace = \"kept\""));
    }
}
