//! The files Typst's own tooling needs to compile a plate outside Quillmark.

use std::path::PathBuf;

use quillmark_core::{
    attachment::Attachments,
    error::{Diagnostic, RenderError},
    plate::Plate,
    quill::Quill,
};

use typst::syntax::package::PackageSpec;

use crate::helper::{self, HELPER_NAME, HELPER_NAMESPACE, HELPER_VERSION};
use crate::images::Decoded;
use crate::index::DocIndex;
use crate::{FontLibrary, SchemaMeta, world};

/// The workspace directory `--package-path` names.
pub const PACKAGES_DIR: &str = "packages";
/// The workspace directory `--font-path` names.
pub const FONTS_DIR: &str = "fonts";
/// The generated helper package's directory, under [`PACKAGES_DIR`]: present in
/// every workspace.
pub const HELPER_DIR: &str = "local/quillmark-helper";

/// A directory from which `typst compile` or `typst watch`, run with
/// `--root <quill>`, `--package-path <dir>/packages`,
/// `--font-path <dir>/fonts`, `--ignore-system-fonts`,
/// `--ignore-embedded-fonts` and `--creation-timestamp` at noon UTC of the
/// render date, compiles the plate against one document's data.
///
/// Typst there reads what Quillmark refuses: any file under the root, a
/// vendored package's file by its path, and a package the quill does not
/// vendor. A plate that compiles from the workspace can still fail to render,
/// and an equation compiles there only in a math face the quill ships: the
/// embedded one answers to Typst's math family inside Quillmark alone. A
/// library face loads there under its own family, so a plate or glyph
/// fallback can reach it as no render lets them.
#[non_exhaustive]
pub struct Workspace {
    /// Paths relative to the workspace directory, every component a plain name.
    pub files: Vec<(PathBuf, Vec<u8>)>,
    /// The plate's path from the quill root: `typst.plate_file`, else
    /// `plate.typ`.
    pub plate_file: String,
    /// The quill's load warnings, the ones a render carries: Typst reports a
    /// package skipped for its manifest only as one it cannot find. Then a
    /// warning per image reference the workspace draws nothing for, as a
    /// render warns of it.
    pub warnings: Vec<Diagnostic>,
}

/// The workspace for `source` rendering `plate`, a document typed by it, drawing
/// `attachments` as a render handed them draws them.
///
/// The generated helper package lands under `packages/` beside every vendored
/// package, at the `{namespace}/{name}/{version}` path Typst's package
/// resolution reads, with each attachment a render would draw in its
/// `attachments/`. `fonts/` holds each file the session loads: the quill's
/// own, each `library` file, and the embedded fallback when the quill ships no
/// fonts. A vendored package whose manifest names no valid package spec, or
/// names the helper's, is skipped.
///
/// Fails with `typst::wrong_backend` for a quill of another backend, and with
/// each plate refusal a render's `open` raises.
pub fn workspace(
    source: &Quill,
    plate: &Plate<'_>,
    library: &FontLibrary,
    attachments: &Attachments,
) -> Result<Workspace, RenderError> {
    if source.backend_id() != "typst" {
        return Err(RenderError::coded(
            "typst::wrong_backend",
            format!(
                "quill '{}' renders through the '{}' backend, not Typst",
                source.name(),
                source.backend_id()
            ),
        ));
    }
    let json_data = &plate.to_json();
    let source_plate = crate::read_plate(source)?;
    let world = crate::quill_world(source, &source_plate, library)?;
    crate::check_helper_imports(&world)?;
    let mut warnings = world.load_warnings().to_vec();
    let mut refs = Vec::new();
    source.config().each_plate_image(json_data, &mut |at, key| {
        refs.push((at.clone(), key.to_string()))
    });
    let mut decoded = Decoded::default();
    let resolution = attachments.resolve(
        refs.iter().map(|(at, key)| (at.clone(), key.as_str())),
        |key, file, format| decoded.of(key, file, format).1,
    );
    warnings.extend(resolution.warnings.iter().cloned());

    let meta = SchemaMeta::from_config(source.config());
    let (index, reference_warnings) = DocIndex::read(source.config(), json_data);
    warnings.extend(reference_warnings);
    let mut families = world.families().clone();
    for (family, alias) in &mut families.offered {
        alias.clone_from(family);
    }
    let (lib_typ, _) = helper::generate_lib_typ(json_data, &meta, &families, &resolution, &index)?;
    let helper_dir = PathBuf::from(PACKAGES_DIR)
        .join(HELPER_DIR)
        .join(HELPER_VERSION);
    let mut files = vec![
        (helper_dir.join("lib.typ"), lib_typ.into_bytes()),
        (
            helper_dir.join("typst.toml"),
            helper::generate_typst_toml().into_bytes(),
        ),
        (
            helper_dir.join("hints.typ"),
            helper::HINTS_TYP.as_bytes().to_vec(),
        ),
    ];
    for (slot, key) in resolution.keys().enumerate() {
        if let Some(bytes) = attachments.get(key) {
            files.push((
                helper_dir.join(helper::attachment_file(slot)),
                bytes.to_vec(),
            ));
        }
    }

    let helper_spec = format!("@{HELPER_NAMESPACE}/{HELPER_NAME}:{HELPER_VERSION}");
    for package_dir in source.files().list_directories("packages") {
        let Some(spec) = source
            .files()
            .get_file(package_dir.join("typst.toml"))
            .and_then(|toml| world::parse_package_toml(&world::source_text(toml)).ok())
            .and_then(|info| {
                format!("@{}/{}:{}", info.namespace, info.name, info.version)
                    .parse::<PackageSpec>()
                    .ok()
            })
            .filter(|spec| spec.to_string() != helper_spec)
        else {
            continue;
        };
        let target = PathBuf::from(PACKAGES_DIR)
            .join(spec.namespace.as_str())
            .join(spec.name.as_str())
            .join(spec.version.to_string());
        for path in source.files().files_under(&package_dir) {
            let (Ok(relative), Some(contents)) = (
                path.strip_prefix(&package_dir),
                source.files().get_file(&path),
            ) else {
                continue;
            };
            files.push((target.join(relative), contents.to_vec()));
        }
    }

    let fonts = world::quill_fonts(source);
    if fonts.is_empty() {
        for (name, contents) in world::FALLBACK_FONTS {
            files.push((PathBuf::from(FONTS_DIR).join(name), contents.to_vec()));
        }
    } else {
        for (path, contents) in fonts {
            files.push((PathBuf::from(FONTS_DIR).join(path), contents.to_vec()));
        }
    }
    files.extend(host_fonts(library));

    files.retain(|(path, _)| {
        path.components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    });
    Ok(Workspace {
        files,
        plate_file: source_plate.file,
        warnings,
    })
}

/// The [`workspace`] with the quill's own files beside it, so the directory
/// compiles alone: `typst compile`, run inside it with `--package-path packages`,
/// `--font-path fonts` and the flags [`Workspace`] names, needs neither the
/// quill nor Quillmark.
///
/// The quill's `packages/` stays out, since `packages/` holds the same
/// packages at the paths Typst resolves. A quill file at a path the workspace
/// writes stays out too, so the generated file is the one Typst reads.
pub fn standalone(
    source: &Quill,
    plate: &Plate<'_>,
    library: &FontLibrary,
    attachments: &Attachments,
) -> Result<Workspace, RenderError> {
    let mut ws = workspace(source, plate, library, attachments)?;
    let generated = ws.files.len();
    for (path, contents) in source.files().flatten() {
        let path = PathBuf::from(path);
        let taken = ws.files[..generated].iter().any(|(p, _)| *p == path);
        if !path.starts_with(PACKAGES_DIR) && !taken {
            ws.files.push((path, contents));
        }
    }
    Ok(ws)
}

/// Each file of `library`, as `host-<n>`.
fn host_fonts(library: &FontLibrary) -> Vec<(PathBuf, Vec<u8>)> {
    let mut held: Vec<&typst::foundations::Bytes> = Vec::new();
    for face in library.faces() {
        if !held.contains(&face.data()) {
            held.push(face.data());
        }
    }
    held.into_iter()
        .enumerate()
        .map(|(i, data)| {
            let ext = match data.first_chunk::<4>() {
                Some(b"ttcf") => "ttc",
                Some(b"OTTO") => "otf",
                _ => "ttf",
            };
            (
                PathBuf::from(FONTS_DIR).join(format!("host-{i}.{ext}")),
                data.to_vec(),
            )
        })
        .collect()
}
