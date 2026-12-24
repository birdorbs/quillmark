//! The workspace Typst's own tooling compiles a plate from.

use quillmark_core::plate::PlateData;
use quillmark_core::quill::{FileTreeNode, Quill};
use quillmark_typst::workspace::{standalone, workspace};

mod common;

/// `files` are inserted under their `/`-joined tree paths.
fn quill(yaml: &str, files: &[(&str, &[u8])]) -> Quill {
    let mut root = FileTreeNode::Directory {
        files: Default::default(),
    };
    for (path, contents) in [("Quill.yaml", yaml.as_bytes())].iter().chain(files) {
        root.insert(
            path,
            FileTreeNode::File {
                contents: contents.to_vec(),
            },
        )
        .expect("insert");
    }
    Quill::from_tree(root).expect("load quill")
}

fn typed(quill: &Quill, data: serde_json::Value) -> PlateData<'_> {
    quill.config().plate_data_from_json(&data).expect("typed")
}

/// A vendored package lands at the spec its manifest names, not its directory
/// name, and a quill shipping no fonts exports the faces it renders in.
#[test]
fn a_workspace_lays_out_packages_by_spec_and_carries_the_fallback_fonts() {
    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
         schema:\n  main:\n    fields:\n      title: { type: text }\n",
        &[
            ("plate.typ", b"#import \"@preview/p:1.2.0\": x\n"),
            (
                "packages/vendor-x/typst.toml",
                b"[package]\nnamespace = \"preview\"\nname = \"p\"\nversion = \"1.2.0\"\n\
                  entrypoint = \"src/lib.typ\"\n",
            ),
            ("packages/vendor-x/src/lib.typ", b"#let x = 1\n"),
        ],
    );
    let ws = workspace(
        &q,
        &typed(&q, serde_json::json!({ "title": "Quarterly Findings" })),
        &Default::default(),
        &Default::default(),
    )
    .expect("workspace");
    assert_eq!(ws.plate_file, "plate.typ");

    let file = |path: &str| {
        ws.files
            .iter()
            .find(|(p, _)| p.as_path() == std::path::Path::new(path))
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
            .unwrap_or_else(|| {
                panic!(
                    "{path} missing from {:?}",
                    ws.files.iter().map(|(p, _)| p).collect::<Vec<_>>()
                )
            })
    };
    assert!(file("packages/local/quillmark-helper/0.2.0/lib.typ").contains("Quarterly Findings"));
    file("packages/local/quillmark-helper/0.2.0/typst.toml");
    file("packages/preview/p/1.2.0/typst.toml");
    file("packages/preview/p/1.2.0/src/lib.typ");
    file("fonts/Roboto.ttf");
}

#[test]
fn a_quill_of_another_backend_has_no_workspace() {
    let q = quill(
        "quill:\n  name: f\n  version: 0.1.0\n  backend: acroform\n  description: f\n",
        &[],
    );
    let Err(err) = workspace(
        &q,
        &typed(&q, serde_json::json!({})),
        &Default::default(),
        &Default::default(),
    ) else {
        panic!("an acroform quill exported a Typst workspace");
    };
    assert_eq!(
        err.diagnostics()[0].code.as_deref(),
        Some("typst::wrong_backend")
    );
}

/// A manifest is untrusted input: one naming no valid spec, or the helper's, is
/// not exported, so no file lands outside the workspace or over the helper.
#[test]
fn a_manifest_cannot_escape_the_workspace_or_replace_the_helper() {
    let manifest = |ns: &str, name: &str, version: &str| {
        format!(
            "[package]\nnamespace = \"{ns}\"\nname = \"{name}\"\nversion = \"{version}\"\n\
             entrypoint = \"lib.typ\"\n"
        )
    };
    let absolute = manifest("/tmp/escaped", "p", "0.1.0");
    let parent = manifest("preview", "../../escaped", "0.1.0");
    let version = manifest("preview", "p", "../../escaped");
    let helper = manifest("local", "quillmark-helper", "0.2.0");
    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
         typst:\n  plate_file: plate.typ\n",
        &[
            ("plate.typ", b"hi\n"),
            ("packages/a/typst.toml", absolute.as_bytes()),
            ("packages/a/lib.typ", b"#let x = 1\n"),
            ("packages/b/typst.toml", parent.as_bytes()),
            ("packages/b/lib.typ", b"#let x = 1\n"),
            ("packages/c/typst.toml", version.as_bytes()),
            ("packages/c/lib.typ", b"#let x = 1\n"),
            ("packages/d/typst.toml", helper.as_bytes()),
            ("packages/d/lib.typ", b"#let data = none\n"),
        ],
    );
    let ws = workspace(
        &q,
        &typed(&q, serde_json::json!({})),
        &Default::default(),
        &Default::default(),
    )
    .expect("workspace");
    let packages: Vec<_> = ws
        .files
        .iter()
        .map(|(p, _)| p)
        .filter(|p| p.starts_with("packages"))
        .collect();
    assert_eq!(
        packages,
        [
            std::path::Path::new("packages/local/quillmark-helper/0.2.0/lib.typ"),
            std::path::Path::new("packages/local/quillmark-helper/0.2.0/typst.toml"),
            std::path::Path::new("packages/local/quillmark-helper/0.2.0/hints.typ"),
        ],
    );
}

/// The workspace warns of what the quill's load skipped as a render does.
#[test]
fn a_workspace_carries_the_load_warnings_a_render_does() {
    use quillmark_core::quill::CalendarDate;

    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
         typst:\n  plate_file: plate.typ\n",
        &[
            ("plate.typ", b"hi\n"),
            ("packages/bare/lib.typ", b"#let x = 1\n"),
        ],
    );
    let ws = workspace(
        &q,
        &typed(&q, serde_json::json!({})),
        &Default::default(),
        &Default::default(),
    )
    .expect("workspace");
    let today = CalendarDate::new(2026, 3, 14).expect("a calendar day");
    let session = quillmark_core::session::LiveSession::open_data(
        &quillmark_typst::TypstBackend::default(),
        &q,
        &serde_json::json!({}),
        today,
        quillmark_core::attachment::Attachments::new(),
    )
    .expect("the plate renders");
    assert_eq!(ws.warnings, session.warnings());
    let codes: Vec<_> = ws.warnings.iter().map(|d| d.code.as_deref()).collect();
    assert_eq!(codes, [Some("typst::package_manifest")]);
}

/// Every library file lands in the workspace beside the fallback, as the
/// session loads them.
#[test]
fn a_workspace_carries_the_library_font_files() {
    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n",
        &[("plate.typ", b"hi\n")],
    );
    let roboto = include_bytes!("../src/fonts/Roboto.ttf").to_vec();
    let library = quillmark_typst::FontLibrary::new(vec![roboto]).expect("library");
    let ws = workspace(
        &q,
        &typed(&q, serde_json::json!({})),
        &library,
        &Default::default(),
    )
    .expect("workspace");
    let fonts: Vec<_> = ws
        .files
        .iter()
        .map(|(p, _)| p.to_string_lossy().into_owned())
        .filter(|p| p.starts_with("fonts/host-"))
        .collect();
    assert_eq!(fonts, ["fonts/host-0.ttf"]);
}

/// A standalone export carries the quill's files at their own paths, and its
/// packages only at the paths Typst resolves.
#[test]
fn a_standalone_export_carries_the_quill_beside_the_workspace() {
    let manifest = b"[package]\nnamespace = \"preview\"\nname = \"p\"\nversion = \"1.2.0\"\n\
                     entrypoint = \"lib.typ\"\n";
    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n",
        &[
            ("plate.typ", b"#import \"@preview/p:1.2.0\": x\n"),
            ("assets/seal.svg", b"<svg/>"),
            ("packages/vendor-x/typst.toml", manifest),
            ("packages/vendor-x/lib.typ", b"#let x = 1\n"),
        ],
    );
    let ws = standalone(
        &q,
        &typed(&q, serde_json::json!({})),
        &Default::default(),
        &Default::default(),
    )
    .expect("standalone");
    let has = |path: &str| {
        ws.files
            .iter()
            .any(|(p, _)| p.as_path() == std::path::Path::new(path))
    };
    assert!(has("plate.typ") && has("assets/seal.svg"));
    assert!(has("packages/preview/p/1.2.0/lib.typ"));
    assert!(has("packages/local/quillmark-helper/0.2.0/lib.typ"));
    assert!(!has("packages/vendor-x/lib.typ"));
}

/// A package's whole directory lands under its spec, whatever characters the
/// directory name holds.
#[test]
fn a_workspace_carries_each_package_file_below_its_directory() {
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nentrypoint = \"src/lib.typ\"\n")
    };
    let (p, q) = (manifest("p"), manifest("q"));
    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
         typst:\n  plate_file: plate.typ\n",
        &[
            ("plate.typ", b"hi\n"),
            ("packages/p/typst.toml", p.as_bytes()),
            ("packages/p/src/lib.typ", b""),
            ("packages/p/img/logo.png", b""),
            ("packages/q[1]/typst.toml", q.as_bytes()),
            ("packages/q[1]/src/lib.typ", b""),
        ],
    );
    let ws = workspace(
        &q,
        &typed(&q, serde_json::json!({})),
        &Default::default(),
        &Default::default(),
    )
    .expect("workspace");
    let mut packaged: Vec<_> = ws
        .files
        .iter()
        .filter_map(|(path, _)| path.strip_prefix("packages/local").ok())
        .filter(|path| !path.starts_with("quillmark-helper"))
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    packaged.sort();
    assert_eq!(
        packaged,
        [
            "p/0.1.0/img/logo.png",
            "p/0.1.0/src/lib.typ",
            "p/0.1.0/typst.toml",
            "q/0.1.0/src/lib.typ",
            "q/0.1.0/typst.toml",
        ]
    );
}

/// An image a render would draw lands in the helper package at the path its
/// generated source reads, and one it would not draws nothing there and warns
/// as a render warns.
#[test]
fn a_workspace_carries_the_attachments_a_render_draws() {
    let q = quill(
        "quill:\n  name: t\n  version: 0.1.0\n  backend: typst\n  description: t\n\
         schema:\n  main:\n    fields:\n      photo: { type: image }\n      logo: { type: image }\n",
        &[(
            "plate.typ",
            b"#import \"@local/quillmark-helper:0.2.0\" as qm\n\
              #qm.image(qm.data, \"photo\", decorative: true)\n\
              #qm.image(qm.data, \"logo\", decorative: true)\n",
        )],
    );
    let mut attachments = quillmark_core::attachment::Attachments::new();
    attachments.insert("site.png", common::png(2, 2)).unwrap();
    let data = serde_json::json!({ "photo": { "src": "site.png" }, "logo": { "src": "gone.png" } });
    let ws = workspace(&q, &typed(&q, data), &Default::default(), &attachments).expect("workspace");

    let helper = std::path::Path::new("packages/local/quillmark-helper/0.2.0");
    let lib = ws
        .files
        .iter()
        .find(|(p, _)| p == &helper.join("lib.typ"))
        .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
        .expect("lib.typ");
    let carried: Vec<_> = ws
        .files
        .iter()
        .filter_map(|(p, b)| {
            p.strip_prefix(helper.join("attachments"))
                .ok()
                .map(|n| (n, b))
        })
        .collect();
    assert_eq!(carried.len(), 1, "{carried:?}");
    let (name, bytes) = carried[0];
    assert!(
        lib.contains(&format!("attachments/{}", name.display())),
        "{lib}"
    );
    assert_eq!(bytes.as_slice(), common::png(2, 2).as_slice());
    let codes: Vec<_> = ws
        .warnings
        .iter()
        .filter_map(|w| w.code.as_deref())
        .collect();
    assert_eq!(codes, ["image::missing"]);
}
