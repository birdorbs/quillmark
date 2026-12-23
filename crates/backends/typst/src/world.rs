use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use typst::diag::{FileError, FileResult, PackageError};
use typst::foundations::{Bytes, Content, Datetime, Duration, StyleChain};
use typst::model::{ListElem, ListMarker};
use typst::syntax::{
    DiagSpan, FileId, RootedPath, Source, VirtualPath, VirtualRoot,
    package::{PackageSpec, PackageVersion},
};
use typst::text::{Coverage, Font, FontBook, FontFlags, FontInfo, FontVariant};
use typst::utils::LazyHash;
use typst::{Library, World, WorldExt};

use crate::families::Families;
use crate::images::Decoded;
use crate::index::DocIndex;
use crate::plate_warnings::card_kinds;
use crate::{FontLibrary, Plate, helper};
use quillmark_core::{
    attachment::{Attachments, Resolution},
    error::{Diagnostic, Severity},
    path::DocPath,
    quill::{CalendarDate, Quill, QuillExclude},
    region::plate_addr_to_doc_path,
};

/// One shape for assets and package files alike, so a consumer routing on the
/// code need not know which.
fn skipped_path(path: &Path, err: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        format!(
            "Skipping '{}': its path is not usable by Typst ({err})",
            path.display()
        ),
    )
    .with_code("typst::path_skipped".to_string())
    .with_hint("Rename it to a plain relative path.".to_string())
}

/// Typst 0.15 routes file ids through [`RootedPath`]: project-local files use
/// [`VirtualRoot::Project`], package files use [`VirtualRoot::Package`].
fn file_id(spec: Option<PackageSpec>, vpath: VirtualPath) -> FileId {
    let root = spec.map_or(VirtualRoot::Project, VirtualRoot::Package);
    FileId::new(RootedPath::new(root, vpath))
}

/// The faces a quill shipping no fonts renders in, by file name, as
/// `scripts/fallback-fonts.py` writes them.
pub(crate) static FALLBACK_FONTS: [(&str, &[u8]); 2] = [
    ("Roboto.ttf", include_bytes!("fonts/Roboto.ttf")),
    (
        "Roboto-Italic.ttf",
        include_bytes!("fonts/Roboto-Italic.ttf"),
    ),
];

/// The face an equation sets in when the quill ships none of
/// [`MATH_FAMILY`], as `scripts/fallback-fonts.py` writes it.
pub(crate) static MATH_FONT: (&str, &[u8]) = (
    "NotoSansMath-Regular.otf",
    include_bytes!("fonts/NotoSansMath-Regular.otf"),
);

/// The family Typst sets an equation in unless a plate's
/// `show math.equation: set text(font: ..)` names another. Typst lays an
/// equation out only in a face with a `MATH` table, which no text face has.
const MATH_FAMILY: &str = "New Computer Modern Math";

/// Every font file the quill ships, those outside `packages/` first:
/// `QuillWorld` gives them priority over package fonts of the same family, and
/// `Vec` order is that priority.
pub(crate) fn quill_fonts(source: &Quill) -> Vec<(std::path::PathBuf, &[u8])> {
    let mut fonts: Vec<_> = source
        .files()
        .files_under("")
        .into_iter()
        .filter(|path| {
            path.extension().is_some_and(|ext| {
                let ext = ext.to_string_lossy().to_lowercase();
                matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc")
            })
        })
        .filter_map(|path| {
            let contents = source.files().get_file(&path)?;
            Some((path, contents))
        })
        .collect();
    fonts.sort_by_key(|(path, _)| path.starts_with("packages"));
    fonts
}

/// Real collections hold dozens of faces, and every face parses at each
/// session open.
pub(crate) const MAX_COLLECTION_FACES: u32 = 256;

/// Every face in `data`, or the face count a collection declares past
/// [`MAX_COLLECTION_FACES`]. A collection whose header declares more offsets
/// than the file holds has none.
pub(crate) fn faces(data: Bytes) -> Result<impl Iterator<Item = Font>, u32> {
    let count = match data.first_chunk::<12>() {
        Some([b't', b't', b'c', b'f', _, _, _, _, n @ ..]) => match u32::from_be_bytes(*n) {
            n if n > MAX_COLLECTION_FACES => return Err(n),
            n if n as usize <= (data.len() - 12) / 4 => n,
            _ => 0,
        },
        _ => 1,
    };
    Ok((0..count).filter_map(move |index| Font::new(data.clone(), index)))
}

fn oversized_collection(path: &Path, declared: u32) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        format!(
            "Skipping '{}': the font collection declares {declared} faces, past the \
             {MAX_COLLECTION_FACES} one file may hold",
            path.display()
        ),
    )
    .with_code("typst::font_collection_skipped".to_string())
    .with_hint("Split the collection into files of fewer faces.".to_string())
}

/// The session's faces in book order, each beside the info the book files it
/// under: the quill's, then the host library's, then the embedded fallback,
/// Roboto standing in only for a quill shipping no fonts. A library face is
/// filed under its [`FontLibrary::alias`] with no coverage, so neither a plate nor
/// glyph fallback reaches it. The math face also answers to [`MATH_FAMILY`]
/// unless a face before it holds that family, and one running-text family to a
/// name of [`last_resorts`].
pub(crate) fn session_fonts(
    source: &Quill,
    library: &FontLibrary,
    warnings: &mut Vec<Diagnostic>,
) -> Vec<(FontInfo, Font)> {
    let mut out: Vec<(FontInfo, Font)> = Vec::new();
    for (path, font_data) in quill_fonts(source) {
        match faces(Bytes::new(font_data.to_vec())) {
            Ok(faces) => out.extend(faces.map(|font| (font.info().clone(), font))),
            Err(declared) => warnings.push(oversized_collection(&path, declared)),
        }
    }
    let quill_ships = !out.is_empty();
    out.extend(library.faces().iter().map(|font| {
        let mut info = font.info().clone();
        info.family = library.alias(&info.family);
        info.coverage = Coverage::from_vec(Vec::new());
        (info, font.clone())
    }));
    if !quill_ships {
        for (_, data) in FALLBACK_FONTS {
            out.extend(
                faces(Bytes::new(data))
                    .into_iter()
                    .flatten()
                    .map(|font| (font.info().clone(), font)),
            );
        }
    }
    let holds = |out: &[(FontInfo, Font)], family: &str| {
        out.iter()
            .any(|(info, _)| info.family.eq_ignore_ascii_case(family))
    };
    if !holds(&out, MATH_FAMILY) {
        for font in faces(Bytes::new(MATH_FONT.1)).into_iter().flatten() {
            let mut info = font.info().clone();
            if !holds(&out, &info.family) {
                out.push((info.clone(), font.clone()));
            }
            info.family = MATH_FAMILY.to_string();
            out.push((info, font));
        }
    }
    let names = last_resorts();
    if let Some(name) = names.last()
        && !names.iter().any(|name| holds(&out, name))
        && let Some(family) = unnamed_family(&out)
    {
        let faces: Vec<_> = out
            .iter()
            .filter(|(info, _)| info.family == family)
            .map(|(info, font)| {
                let mut info = info.clone();
                info.family = name.clone();
                (info, font.clone())
            })
            .collect();
        out.extend(faces);
    }
    out
}

/// The families Typst tries, in order, after those a text names. Text that
/// finds none of its families here either, and starts with a character no face
/// covers, lays out as nothing at all, not even an empty box.
fn last_resorts() -> Vec<String> {
    typst::text::families(StyleChain::default())
        .map(|family| family.as_str().to_string())
        .collect()
}

/// The family Typst's glyph fallback sets plain text in when it names none:
/// what [`last_resorts`]'s last name stands for, so text naming no family looks
/// the same with it. The last name, since a plate naming an earlier one that
/// the quill lacks is told so.
fn unnamed_family(faces: &[(FontInfo, Font)]) -> Option<String> {
    let text = || faces.iter().filter(|(info, font)| sets_text(info, font));
    let book = FontBook::from_infos(text().map(|(info, _)| info.clone()));
    let covering = book.select_fallback(None, FontVariant::default(), "A");
    let (info, _) = text().nth(covering.unwrap_or(0))?;
    Some(info.family.clone())
}

/// Typst's default bullets less those no face in `book` covers, the triangle
/// of a second level among them in many a text face: a nested list would mark
/// its items with empty boxes. `None` where Typst's own list serves.
fn list_markers(book: &FontBook) -> Option<ListMarker> {
    let ListMarker::Content(all) = StyleChain::default().get_cloned(ListElem::marker) else {
        return None;
    };
    let covered = |marker: &Content| {
        book.select_fallback(None, FontVariant::default(), &marker.plain_text())
            .is_some()
    };
    let drawn: Vec<Content> = all.iter().filter(|m| covered(m)).cloned().collect();
    (!drawn.is_empty() && drawn.len() < all.len()).then_some(ListMarker::Content(drawn))
}

/// Whether a session face sets running text: neither a math face nor a face's
/// second entry, under [`MATH_FAMILY`] or a name of [`last_resorts`]. Among
/// the library's faces these are the families a `font_family` mark resolves
/// against and the faces an editor is handed.
pub(crate) fn sets_text(info: &FontInfo, font: &Font) -> bool {
    !info.flags.contains(FontFlags::MATH) && info.family == font.info().family
}

/// Typst `World` implementation for quill-based compilation, rooted at the
/// quill: every file outside `packages/` loads at its quill path, and packages
/// from `{quill}/packages/`.
#[derive(Clone)]
pub(crate) struct QuillWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    /// The running-text families ([`sets_text`]) `book` holds, and those the
    /// library offers a `font_family` mark.
    families: Families,
    source: Source,
    plate_file: String,
    sources: HashMap<FileId, Source>,
    binaries: HashMap<FileId, Bytes>,
    /// Non-fatal defects from loading the quill's assets and packages. Without
    /// them a skipped package degrades the compile unattributably, surfacing as
    /// an unresolved `#import` naming the plate. Static for the session.
    load_warnings: Vec<Diagnostic>,
    today: Option<CalendarDate>,
    /// What the quill's directory held that is not the quill, so a path the
    /// plate finds missing for that reason says so.
    exclude: QuillExclude,
    /// The attachment keys the helper may draw, and the files serving them.
    images: Resolution,
    index: DocIndex,
    decoded: Decoded,
    /// The bytes of the helper's `lib.typ` each field's ink is generated in, in
    /// byte order, by the field's document path.
    field_ranges: Vec<(Range<usize>, String)>,
}

impl QuillWorld {
    pub(crate) fn new(
        source: &Quill,
        plate: &Plate,
        library: &FontLibrary,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut sources = HashMap::new();
        let mut binaries = HashMap::new();
        let mut load_warnings = Vec::new();

        let mut book = FontBook::new();
        let mut fonts = Vec::new();
        let mut families = Families::default();
        for (info, font) in session_fonts(source, library, &mut load_warnings) {
            if sets_text(&info, &font) {
                families.held.insert(info.family.to_lowercase());
            }
            book.push(info);
            fonts.push(font);
        }
        for font in library.faces() {
            if sets_text(font.info(), font) {
                let family = &font.info().family;
                families
                    .offered
                    .insert(family.to_lowercase(), library.alias(family));
            }
        }

        Self::load_project_files(source, &mut binaries, &mut load_warnings);

        // Quillmark never downloads packages: every package a quill imports is
        // vendored under `packages/` in the quill tree.
        Self::load_packages_from_quill(source, &mut sources, &mut binaries, &mut load_warnings)?;

        // Constant for the session: re-injecting `lib.typ` leaves it untouched.
        binaries.insert(
            Self::helper_fid("typst.toml"),
            Bytes::new(helper::generate_typst_toml().into_bytes()),
        );
        let hints = Self::helper_fid("hints.typ");
        sources.insert(hints, Source::new(hints, helper::HINTS_TYP.to_string()));

        let main_id = file_id(None, plate.path.clone());
        Self::load_project_sources(source, main_id, &mut sources, &mut load_warnings);
        let exclude = source.exclude().clone();
        let source = Source::new(main_id, plate.text.clone());

        let mut base = <Library as typst::LibraryExt>::default();
        if let Some(markers) = list_markers(&book) {
            base.styles.set(ListElem::marker, markers);
        }
        let mut world = Self {
            library: LazyHash::new(base),
            book: LazyHash::new(book),
            fonts,
            families,
            source,
            plate_file: plate.file.clone(),
            sources,
            binaries,
            load_warnings,
            today: None,
            exclude,
            images: Resolution::default(),
            index: DocIndex::default(),
            decoded: Decoded::default(),
            field_ranges: Vec::new(),
        };
        if let Some(library) =
            crate::families::with_run_rule(&world, &world.library, &world.families)
        {
            world.library = LazyHash::new(library);
        }
        if let Some(library) = crate::links::with_rule(&world, &world.library) {
            world.library = LazyHash::new(library);
        }
        Ok(world)
    }

    /// Serve each key `images` may draw from `attachments` inside the helper
    /// package, and nothing else: the files the next helper injection's
    /// `image` calls read.
    pub(crate) fn set_attachments(&mut self, attachments: &Attachments, images: Resolution) {
        for (slot, _) in self.images.keys().enumerate() {
            self.binaries
                .remove(&Self::helper_fid(&helper::attachment_file(slot)));
        }
        for key in images.keys() {
            if let (Some(file), Some((slot, format))) = (attachments.get(key), images.drawable(key))
            {
                let (bytes, _) = self.decoded.of(key, file, format);
                self.binaries.insert(
                    Self::helper_fid(&helper::attachment_file(slot)),
                    bytes.clone(),
                );
            }
        }
        self.images = images;
    }

    /// What the next helper injection resolves references against.
    pub(crate) fn set_index(&mut self, index: DocIndex) {
        self.index = index;
    }

    /// What this world may draw of `attachments` for `refs`, each an image's
    /// path and key in document order.
    pub(crate) fn resolve_attachments(
        &mut self,
        attachments: &Attachments,
        refs: &[(DocPath, String)],
    ) -> Resolution {
        self.decoded.retain(|key| attachments.get(key).is_some());
        attachments.resolve(
            refs.iter().map(|(at, key)| (at.clone(), key.as_str())),
            |key, file, format| self.decoded.of(key, file, format).1,
        )
    }

    pub(crate) fn set_today(&mut self, today: CalendarDate) {
        self.today = Some(today);
    }

    pub(crate) fn exclude(&self) -> &QuillExclude {
        &self.exclude
    }

    pub(crate) fn load_warnings(&self) -> &[Diagnostic] {
        &self.load_warnings
    }

    pub(crate) fn families(&self) -> &Families {
        &self.families
    }

    /// The file a diagnostic names for `id`: the plate by its `plate_file`, a
    /// package's file under its spec (`@local/p:0.1.0/lib.typ`), anything else
    /// by its virtual path.
    pub(crate) fn display_path(&self, id: FileId) -> String {
        let path = id.vpath().get_without_slash();
        if id == self.source.id() {
            return self.plate_file.clone();
        }
        match id.root() {
            VirtualRoot::Package(spec) => format!("{spec}/{path}"),
            _ => path.to_string(),
        }
    }

    /// Test-only: boxing collapses codegen's own error, so the backend runs
    /// [`new`](Self::new) and
    /// [`inject_helper_package`](Self::inject_helper_package) itself to keep a
    /// bad date's diagnostic code.
    #[cfg(test)]
    pub fn new_with_data(
        source: &Quill,
        plate: &Plate,
        data: &serde_json::Value,
        meta: &crate::SchemaMeta,
    ) -> Result<(Self, Vec<crate::overlay::FieldWindow>), Box<dyn std::error::Error + Send + Sync>>
    {
        let mut world = Self::new(source, plate, &FontLibrary::default())?;

        let windows = world.inject_helper_package(data, meta)?;

        Ok((world, windows))
    }

    /// A [`FileId`] for `rel` inside the virtual `@local/quillmark-helper`
    /// package (e.g. `lib.typ`).
    pub(crate) fn helper_fid(rel: &str) -> FileId {
        let spec = PackageSpec {
            namespace: helper::HELPER_NAMESPACE.into(),
            name: helper::HELPER_NAME.into(),
            version: helper::HELPER_VERSION
                .parse()
                .expect("Invalid helper version"),
        };
        file_id(
            Some(spec),
            VirtualPath::new(rel).expect("valid helper vpath"),
        )
    }

    /// Replace-or-insert a source. An existing source is edited via
    /// [`Source::replace`]: a prefix/suffix diff reparses only the changed
    /// span, preserving spans on the untouched regions so `comemo` constraints
    /// keep matching across an edit. A new source is inserted whole.
    pub(crate) fn set_source(&mut self, id: FileId, text: &str) {
        match self.sources.get_mut(&id) {
            Some(s) => {
                s.replace(text);
            }
            None => {
                self.sources.insert(id, Source::new(id, text.to_string()));
            }
        }
    }

    /// Inject the quillmark-helper package generated from the transformed
    /// document data plus the schema meta (see `helper::generate_lib_typ`).
    /// `set_source` on the helper `lib.typ` makes a repeat injection (a session
    /// edit) an incremental reparse rather than a fresh parse. The helper's
    /// `typst.toml` is constant and set once at construction. Returns each
    /// generated ink window: the span scan's classification table.
    pub(crate) fn inject_helper_package(
        &mut self,
        data: &serde_json::Value,
        meta: &crate::SchemaMeta,
    ) -> Result<Vec<crate::overlay::FieldWindow>, crate::emit::EmitError> {
        let (src, windows) =
            helper::generate_lib_typ(data, meta, &self.families, &self.images, &self.index)?;
        self.set_source(Self::helper_fid("lib.typ"), &src);
        let kinds = card_kinds(data);
        self.field_ranges = windows
            .iter()
            .filter_map(|w| {
                let path = plate_addr_to_doc_path(&w.path, &kinds)?;
                Some((w.block.clone(), path.to_string()))
            })
            .collect();
        Ok(windows
            .into_iter()
            .map(|w| crate::overlay::FieldWindow {
                path: w.path,
                range: w.block,
                segments: w.segments,
            })
            .collect())
    }

    /// The document path of the field whose ink `span` was generated for.
    pub(crate) fn field_at(&self, span: DiagSpan) -> Option<&str> {
        if span.id()? != Self::helper_fid("lib.typ") {
            return None;
        }
        let at = self.range(span)?;
        let after = self
            .field_ranges
            .partition_point(|(range, _)| range.start <= at.start);
        let (range, path) = self.field_ranges.get(after.checked_sub(1)?)?;
        (at.end <= range.end).then_some(path)
    }

    /// Every file outside `packages/` but the `.typ` sources, at its path from
    /// the quill root, for `image`, `read`, `bibliography` and the like: a plate
    /// reaches any file of its quill, as Typst reaches any file under `--root`.
    fn load_project_files(
        source: &Quill,
        binaries: &mut HashMap<FileId, Bytes>,
        warnings: &mut Vec<Diagnostic>,
    ) {
        for path in source.files().files_under("") {
            if path.starts_with("packages") || path.extension().is_some_and(|ext| ext == "typ") {
                continue;
            }
            let Some(contents) = source.files().get_file(&path) else {
                continue;
            };
            let virtual_path = match VirtualPath::new(path.to_string_lossy().as_ref()) {
                Ok(vpath) => vpath,
                Err(e) => {
                    warnings.push(skipped_path(&path, e));
                    continue;
                }
            };
            binaries.insert(file_id(None, virtual_path), Bytes::new(contents.to_vec()));
        }
    }

    /// Every `.typ` file outside `packages/` at its path from the quill root, so
    /// the plate and its modules import one another as Typst resolves paths:
    /// relative to the importing file, or to the quill root under a leading `/`.
    fn load_project_sources(
        source: &Quill,
        main: FileId,
        sources: &mut HashMap<FileId, Source>,
        warnings: &mut Vec<Diagnostic>,
    ) {
        for path in source.files().files_under("") {
            if path.starts_with("packages") || path.extension().is_none_or(|ext| ext != "typ") {
                continue;
            }
            let Some(contents) = source.files().get_file(&path) else {
                continue;
            };
            let id = match VirtualPath::new(path.to_string_lossy().as_ref()) {
                Ok(vpath) => file_id(None, vpath),
                Err(e) => {
                    warnings.push(skipped_path(&path, e));
                    continue;
                }
            };
            if id != main {
                sources.insert(id, Source::new(id, source_text(contents)));
            }
        }
    }

    /// The plate, then every other project source in path order: the files
    /// whose helper imports `open` checks.
    pub(crate) fn project_sources(&self) -> Vec<&Source> {
        let mut modules: Vec<&Source> = self
            .sources
            .values()
            .filter(|s| matches!(s.id().root(), VirtualRoot::Project))
            .collect();
        modules.sort_by_key(|s| s.id().vpath().get_without_slash().to_string());
        std::iter::once(&self.source).chain(modules).collect()
    }

    fn load_packages_from_quill(
        source: &Quill,
        sources: &mut HashMap<FileId, Source>,
        binaries: &mut HashMap<FileId, Bytes>,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let package_dirs = source.files().list_directories("packages");

        for package_dir in package_dirs {
            let package_name = package_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();

            let toml_path = package_dir.join("typst.toml");
            if let Some(toml_contents) = source.files().get_file(&toml_path) {
                let toml_content = source_text(toml_contents);
                match parse_package_toml(&toml_content) {
                    Ok(package_info) => {
                        let Ok(version) = package_info.version.parse::<PackageVersion>() else {
                            warnings.push(
                                Diagnostic::new(
                                    Severity::Warning,
                                    format!(
                                        "Skipping package '{package_name}': its typst.toml \
                                         declares version '{}', which is not `major.minor.patch`",
                                        package_info.version
                                    ),
                                )
                                .with_code("typst::package_manifest".to_string()),
                            );
                            continue;
                        };
                        let spec = PackageSpec {
                            namespace: package_info.namespace.clone().into(),
                            name: package_info.name.clone().into(),
                            version,
                        };

                        Self::load_package_files_from_quill(
                            source,
                            &package_dir,
                            sources,
                            binaries,
                            spec,
                            &package_info.entrypoint,
                            warnings,
                        )?;
                    }
                    Err(e) => {
                        // The package is skipped entirely, so the plate's
                        // `#import` for it fails later with an unresolved-file
                        // error naming the plate, not this manifest.
                        warnings.push(
                            Diagnostic::new(
                                Severity::Warning,
                                format!(
                                    "Skipping package '{package_name}': its typst.toml is invalid \
                                     ({e})"
                                ),
                            )
                            .with_code("typst::package_manifest".to_string()),
                        );
                    }
                }
            } else {
                warnings.push(
                    Diagnostic::new(
                        Severity::Warning,
                        format!(
                            "Skipping package '{package_name}': it has no typst.toml. Add one \
                             declaring `[package]` with a `name`, `version` and `entrypoint`; \
                             `namespace` defaults to `local`."
                        ),
                    )
                    .with_code("typst::package_manifest".to_string()),
                );
            }
        }

        Ok(())
    }

    fn load_package_files_from_quill(
        source: &Quill,
        package_dir: &Path,
        sources: &mut HashMap<FileId, Source>,
        binaries: &mut HashMap<FileId, Bytes>,
        package_spec: PackageSpec,
        entrypoint: &str,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        for file_path in source.files().files_under(package_dir) {
            if let Some(contents) = source.files().get_file(&file_path) {
                let relative_path = file_path.strip_prefix(package_dir).map_err(|_| {
                    format!("Failed to get relative path for {}", file_path.display())
                })?;

                let virtual_path = match VirtualPath::new(relative_path.to_string_lossy().as_ref())
                {
                    Ok(vpath) => vpath,
                    Err(e) => {
                        warnings.push(skipped_path(&file_path, e));
                        continue;
                    }
                };
                let id = file_id(Some(package_spec.clone()), virtual_path);

                if let Some(ext) = file_path.extension() {
                    if ext == "typ" {
                        let source = Source::new(id, source_text(contents));
                        sources.insert(id, source);
                    } else {
                        binaries.insert(id, Bytes::new(contents.to_vec()));
                    }
                } else {
                    binaries.insert(id, Bytes::new(contents.to_vec()));
                }
            }
        }

        let entrypoint_path = match VirtualPath::new(entrypoint) {
            Ok(vpath) => vpath,
            Err(e) => {
                warnings.push(skipped_path(Path::new(entrypoint), e));
                return Ok(());
            }
        };
        let entrypoint_file_id = file_id(Some(package_spec.clone()), entrypoint_path);

        if !sources.contains_key(&entrypoint_file_id) {
            warnings.push(
                Diagnostic::new(
                    Severity::Warning,
                    format!(
                        "Package '{}' declares entrypoint '{entrypoint}', which it does not ship",
                        package_spec.name
                    ),
                )
                .with_code("typst::package_entrypoint_missing".to_string()),
            );
        }

        Ok(())
    }
}

impl QuillWorld {
    /// A file of a package the quill vendors none of is the package missing,
    /// not the file: Typst reads the manifest first, and would name only
    /// `typst.toml`.
    fn not_found(&self, id: FileId) -> FileError {
        match id.root() {
            VirtualRoot::Package(spec)
                if !self
                    .sources
                    .keys()
                    .chain(self.binaries.keys())
                    .any(|held| held.root() == id.root()) =>
            {
                FileError::Package(PackageError::NotFound(spec.clone()))
            }
            _ => FileError::NotFound(id.vpath().get_without_slash().into()),
        }
    }
}

impl World for QuillWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else if let Some(source) = self.sources.get(&id) {
            Ok(source.clone())
        } else {
            Err(self.not_found(id))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(bytes) = self.binaries.get(&id) {
            Ok(bytes.clone())
        } else {
            Err(self.not_found(id))
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    /// The render date the session opened with, whatever the `offset`: a date
    /// carries no time of day to shift.
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        let date = self.today?;
        Datetime::from_ymd(date.year(), date.month(), date.day())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PackageInfo {
    pub(crate) namespace: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) entrypoint: String,
}

/// `bytes` without the byte-order mark a Windows editor may have written, which
/// Typst reads as text on the page.
pub(crate) fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

pub(crate) fn source_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(without_bom(bytes)).into_owned()
}

pub(crate) fn parse_package_toml(
    content: &str,
) -> Result<PackageInfo, Box<dyn std::error::Error + Send + Sync>> {
    let value: toml::Value = toml::from_str(content)?;

    let package_section = value
        .get("package")
        .ok_or("Missing [package] section in typst.toml")?;

    // Typst parses the manifest again on `#import` and refuses one missing any
    // of these, so a package loaded without them is unimportable.
    let required = |key: &str| {
        package_section
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| format!("`{key}` is required under [package]"))
    };

    Ok(PackageInfo {
        namespace: package_section
            .get("namespace")
            .and_then(|v| v.as_str())
            .unwrap_or("local")
            .to_string(),
        name: required("name")?,
        version: required("version")?,
        entrypoint: required("entrypoint")?,
    })
}

#[cfg(test)]
mod tests {
    mod properties;

    use super::*;

    /// Richtext passes `'` and `"` through to Typst's smart quotes, which draw
    /// these for Latin-script languages: primes after a digit (`3/8"`).
    #[test]
    fn every_fallback_face_draws_what_smart_quotes_produce() {
        for (name, data) in FALLBACK_FONTS {
            let font = Font::new(Bytes::new(data.to_vec()), 0).expect(name);
            let missing: String = "'\"‘’“”‚„‹›«»′″"
                .chars()
                .filter(|&c| !font.info().coverage.contains(c as u32))
                .collect();
            assert!(missing.is_empty(), "{name} has no glyph for {missing}");
        }
    }

    /// More keys than Typst has file ids for, one document each.
    #[test]
    fn a_process_serves_any_number_of_attachment_keys() {
        let quill = quill_with(&[]);
        let plate = crate::read_plate(&quill).expect("plate");
        let mut world =
            QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        let mut dot = Vec::new();
        png::Encoder::new(&mut dot, 1, 1)
            .write_header()
            .and_then(|mut w| w.write_image_data(&[0]))
            .expect("encode");
        for n in 0..=u16::MAX {
            let key = format!("{n}.png");
            let mut attachments = Attachments::new();
            attachments.insert(&key, dot.clone()).expect("insert");
            let images = world.resolve_attachments(&attachments, &[(DocPath::default(), key)]);
            world.set_attachments(&attachments, images);
        }
        assert_eq!(world.images.keys().count(), 1);
    }

    #[test]
    fn a_manifest_defaults_only_its_namespace() {
        let full = "[package]\nname = \"p\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n";
        assert_eq!(parse_package_toml(full).unwrap().namespace, "local");

        for missing in ["name", "version", "entrypoint"] {
            let partial: String = full
                .lines()
                .filter(|line| !line.starts_with(missing))
                .map(|line| format!("{line}\n"))
                .collect();
            assert!(
                parse_package_toml(&partial).is_err(),
                "a manifest without `{missing}` loads"
            );
        }
    }

    #[test]
    fn a_vendored_package_imports_its_dependency_under_the_declared_namespace() {
        let quill = quill_with(&[
            (
                "packages/outer/typst.toml",
                "[package]\nnamespace = \"preview\"\nname = \"outer\"\nversion = \"1.2.0\"\n\
                 entrypoint = \"lib.typ\"\n",
            ),
            (
                "packages/outer/lib.typ",
                "#import \"@preview/inner:0.1.0\": word\n#let greet = [hi #word]\n",
            ),
            (
                "packages/inner/typst.toml",
                "[package]\nnamespace = \"preview\"\nname = \"inner\"\nversion = \"0.1.0\"\n\
                 entrypoint = \"lib.typ\"\n",
            ),
            ("packages/inner/lib.typ", "#let word = \"there\"\n"),
        ]);
        let plate = crate::Plate {
            text: "#import \"@preview/outer:1.2.0\": greet\n#greet\n".to_string(),
            ..crate::read_plate(&quill).expect("plate")
        };
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        crate::compile::compile_document(&world).expect("the vendored chain resolves");
    }

    #[test]
    fn a_plate_reads_any_quill_file_but_a_package_file_by_path() {
        let quill = quill_with(&[
            ("refs.bib", "root"),
            ("data/rows.csv", "nested"),
            (
                "packages/p/typst.toml",
                "[package]\nname = \"p\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n",
            ),
            ("packages/p/lib.typ", "#let x = 1\n"),
        ]);
        let plate_reading = |text: &str| crate::Plate {
            text: text.to_string(),
            ..crate::read_plate(&quill).expect("plate")
        };
        let plate = plate_reading("#read(\"refs.bib\") #read(\"/data/rows.csv\")\n");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        crate::compile::compile_document(&world).expect("quill files resolve");

        let plate = plate_reading("#read(\"/packages/p/lib.typ\")\n");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        assert!(crate::compile::compile_document(&world).is_err());
    }

    /// The world's quill files, each as a diagnostic names it, the helper's
    /// files left out.
    fn loaded(world: &QuillWorld) -> Vec<String> {
        let mut paths: Vec<String> = world
            .sources
            .keys()
            .chain(world.binaries.keys())
            .filter(|id| !matches!(id.root(), VirtualRoot::Package(spec) if spec.name == helper::HELPER_NAME))
            .map(|&id| world.display_path(id))
            .collect();
        paths.sort();
        paths
    }

    #[test]
    fn a_world_loads_every_quill_file_and_each_package_below_its_directory() {
        let manifest = |name: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nentrypoint = \"src/lib.typ\"\n"
            )
        };
        let (p, q) = (manifest("p"), manifest("q"));
        let quill = quill_with(&[
            ("top.typ", ""),
            ("mod/deep/a.typ", ""),
            ("refs.bib", ""),
            ("data/.keep", ""),
            ("assets/fonts/C.ttf", ""),
            ("packages/p/typst.toml", &p),
            ("packages/p/src/lib.typ", ""),
            ("packages/p/img/logo.png", ""),
            ("packages/q[1]/typst.toml", &q),
            ("packages/q[1]/src/lib.typ", ""),
        ]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        assert_eq!(
            loaded(&world),
            [
                "@local/p:0.1.0/img/logo.png",
                "@local/p:0.1.0/src/lib.typ",
                "@local/p:0.1.0/typst.toml",
                "@local/q:0.1.0/src/lib.typ",
                "@local/q:0.1.0/typst.toml",
                "Quill.yaml",
                "assets/fonts/C.ttf",
                "data/.keep",
                "mod/deep/a.typ",
                "refs.bib",
                "top.typ",
            ]
        );
    }

    #[test]
    fn fonts_load_from_anywhere_in_the_quill_with_package_fonts_last() {
        let quill = quill_with(&[
            ("packages/p/A.ttf", ""),
            ("fonts/B.otf", ""),
            ("assets/fonts/C.ttf", ""),
            ("notes.txt", ""),
        ]);
        let order: Vec<_> = quill_fonts(&quill).into_iter().map(|(p, _)| p).collect();
        assert_eq!(
            order,
            ["assets/fonts/C.ttf", "fonts/B.otf", "packages/p/A.ttf"].map(std::path::PathBuf::from)
        );
    }

    /// `extra` files are inserted under their `/`-joined tree paths.
    fn quill_with(extra: &[(&str, &str)]) -> quillmark_core::quill::Quill {
        use quillmark_core::quill::{FileTreeNode, Quill};
        let mut root = FileTreeNode::Directory {
            files: HashMap::new(),
        };
        root.insert(
            "Quill.yaml",
            FileTreeNode::File {
                contents: b"quill:\n  name: warn\n  version: 0.1.0\n  backend: typst\n  \
                    description: load-warning probe\n\
                    schema:\n  main:\n    fields:\n      title:\n        type: text\n        \
                    description: title\n"
                    .to_vec(),
            },
        )
        .expect("insert Quill.yaml");
        root.insert(
            "plate.typ",
            FileTreeNode::File {
                contents: b"#set page(width: 100pt, height: 100pt)\n".to_vec(),
            },
        )
        .expect("insert plate");
        for (path, contents) in extra {
            root.insert(
                path,
                FileTreeNode::File {
                    contents: contents.as_bytes().to_vec(),
                },
            )
            .expect("insert extra file");
        }
        Quill::from_tree(root).expect("load quill")
    }

    #[test]
    fn unparseable_package_manifest_warns_instead_of_vanishing() {
        let quill = quill_with(&[
            ("packages/brokenpkg/typst.toml", "this is not [ valid toml"),
            ("packages/brokenpkg/lib.typ", "#let x = 1\n"),
        ]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default())
            .expect("world builds anyway");

        let codes: Vec<&str> = world
            .load_warnings()
            .iter()
            .filter_map(|d| d.code.as_deref())
            .collect();
        assert!(
            codes.contains(&"typst::package_manifest"),
            "expected a package-manifest warning, got {codes:?}"
        );
        let warning = &world.load_warnings()[0];
        assert_eq!(warning.severity, quillmark_core::error::Severity::Warning);
        assert!(
            warning.message.contains("brokenpkg"),
            "warning must name the package: {}",
            warning.message
        );
    }

    #[test]
    fn a_package_without_a_manifest_is_skipped_with_a_warning() {
        let quill = quill_with(&[("packages/bare/lib.typ", "#let x = 1\n")]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default())
            .expect("world builds anyway");

        let warning = world
            .load_warnings()
            .iter()
            .find(|d| d.code.as_deref() == Some("typst::package_manifest"))
            .expect("a manifest-less package warns");
        assert!(
            warning.message.contains("bare") && warning.message.contains("typst.toml"),
            "the warning names the package and the file it wants: {}",
            warning.message
        );
    }

    #[test]
    fn a_well_formed_quill_loads_without_warnings() {
        let quill = quill_with(&[
            (
                "packages/goodpkg/typst.toml",
                "[package]\nname = \"goodpkg\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n",
            ),
            ("packages/goodpkg/lib.typ", "#let x = 1\n"),
        ]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        assert!(
            world.load_warnings().is_empty(),
            "clean quill warned: {:?}",
            world.load_warnings()
        );
    }

    /// A manifest that parses but declares a non-semver version, and one whose
    /// entrypoint is not a usable Typst path: both degrade like every other
    /// unusable quill file rather than failing the session.
    #[test]
    fn unusable_package_version_or_entrypoint_warns_instead_of_failing_the_world() {
        let quill = quill_with(&[
            (
                "packages/oldver/typst.toml",
                "[package]\nname = \"oldver\"\nversion = \"1.0\"\nentrypoint = \"lib.typ\"\n",
            ),
            ("packages/oldver/lib.typ", "#let x = 1\n"),
        ]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default())
            .expect("world builds anyway");
        let codes: Vec<&str> = world
            .load_warnings()
            .iter()
            .filter_map(|d| d.code.as_deref())
            .collect();
        assert!(
            codes.contains(&"typst::package_manifest"),
            "expected a package-manifest warning, got {codes:?}"
        );

        let quill = quill_with(&[
            (
                "packages/escapee/typst.toml",
                "[package]\nname = \"escapee\"\nversion = \"0.1.0\"\nentrypoint = \"../lib.typ\"\n",
            ),
            ("packages/escapee/lib.typ", "#let x = 1\n"),
        ]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default())
            .expect("world builds anyway");
        let codes: Vec<&str> = world
            .load_warnings()
            .iter()
            .filter_map(|d| d.code.as_deref())
            .collect();
        assert!(
            codes.contains(&"typst::path_skipped"),
            "expected a skipped-path warning, got {codes:?}"
        );
    }

    #[test]
    fn missing_package_entrypoint_warns() {
        let quill = quill_with(&[(
            "packages/hollow/typst.toml",
            "[package]\nname = \"hollow\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n",
        )]);
        let plate = crate::read_plate(&quill).expect("plate");
        let world = QuillWorld::new(&quill, &plate, &crate::FontLibrary::default()).expect("world");
        let codes: Vec<&str> = world
            .load_warnings()
            .iter()
            .filter_map(|d| d.code.as_deref())
            .collect();
        assert!(
            codes.contains(&"typst::package_entrypoint_missing"),
            "expected an entrypoint warning, got {codes:?}"
        );
    }
}
