//! What `qmcli` does past the grammar `conformance.rs` holds: the files it
//! writes and refuses to overwrite, and what lands on stdout and stderr.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_qmcli"))
}

fn status_report() -> PathBuf {
    quillmark_fixtures::quills_path("status_report")
}

fn run(args: &[&str]) -> Output {
    cli()
        .args(args)
        .output()
        .expect("the built binary is executable")
}

/// Exit 0, with stderr echoed on failure so a red run names its own cause.
fn ok(args: &[&str]) -> String {
    ok_in(Path::new("."), args)
}

/// [`ok`] run from `dir`.
fn ok_in(dir: &Path, args: &[&str]) -> String {
    let out = cli()
        .current_dir(dir)
        .args(args)
        .output()
        .expect("the built binary is executable");
    assert!(
        out.status.success(),
        "`qmcli {}` exited {:?}\nstderr: {}",
        args.join(" "),
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("stdout is UTF-8")
}

/// A document `sample_memo` renders with a warning: a number where its
/// `references` hold richtext, which conform leaves as authored.
fn warning_doc(dir: &tempfile::TempDir) -> PathBuf {
    let doc = dir.path().join("warning.md");
    std::fs::write(
        &doc,
        "~~~card-yaml\n$quill: sample_memo\n$kind: main\nreferences: [42]\n~~~\n\none\n",
    )
    .expect("write the input document");
    doc
}

/// A status report long enough to span pages.
fn long_doc(dir: &tempfile::TempDir) -> PathBuf {
    let doc = dir.path().join("long.md");
    let body: String = (0..120)
        .map(|i| format!("Paragraph {i} of a body long enough to span pages.\n\n"))
        .collect();
    std::fs::write(
        &doc,
        format!("~~~card-yaml\n$quill: status_report\nproject: Long\nlead: Tester\n~~~\n\n{body}"),
    )
    .expect("write the input document");
    doc
}

/// A quill that does not load exits 1, since a panic exits otherwise, and says
/// why: the path no directory is at, or what `Quill.yaml` lacks.
#[test]
fn a_quill_that_does_not_load_exits_one_saying_why() {
    let unloadable = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        unloadable.path().join("Quill.yaml"),
        "quill:\n  name: broken\n  backend: typst\n",
    )
    .expect("write Quill.yaml");
    for (path, why) in [
        ("/nonexistent/quill/path", "/nonexistent/quill/path"),
        (
            unloadable.path().to_str().unwrap(),
            "quill::missing_version",
        ),
    ] {
        for cmd in ["render", "check"] {
            let out = run(&[cmd, path]);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "`qmcli {cmd}`: {stderr}");
            assert!(stderr.contains(why), "`qmcli {cmd}`: {stderr}");
        }
    }
}

/// With no document `render` writes the quill's example, and under `--blank`
/// its blank form.
#[test]
fn blank_renders_no_example() {
    let dir = tempfile::tempdir().expect("tempdir");
    let quill = status_report();
    let render = |name: &str, args: &[&str]| {
        let base = ["render", quill.to_str().unwrap(), "-o", name];
        ok_in(dir.path(), &[&base[..], args].concat());
        std::fs::read_to_string(dir.path().join(name)).expect("written")
    };
    assert_ne!(
        render("example.svg", &[]),
        render("blank.svg", &["--blank"])
    );
}

/// A typst quill named `q`: `schema`'s YAML, possibly none, over `plate`.
fn typst_quill(schema: &str, plate: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let yaml = format!(
        "quill:\n  name: q\n  version: 0.1.0\n  backend: typst\n  description: q\n\
         typst:\n  plate_file: plate.typ\n{schema}"
    );
    std::fs::write(dir.path().join("Quill.yaml"), yaml).expect("write Quill.yaml");
    std::fs::write(dir.path().join("plate.typ"), plate).expect("write plate.typ");
    dir
}

/// The plate contract, which only a render reaches: this plate indexes
/// a card the seeded document carries and the empty document does not, so
/// `render` passes it and `check` does not.
#[test]
fn check_renders_the_empty_document_a_seeded_render_would_miss() {
    let dir = typst_quill(
        "schema:
  main:
    fields:
      title: { type: text }
  note:
    fields:
      author: { type: text }
",
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #qm.data.title\n\
         #qm.data.at(\"$cards\").at(0).author\n",
    );
    let path = dir.path().to_str().unwrap();

    let out = run(&["check", path]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "a plate that cannot render the empty document exited {:?}",
        out.status.code()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.matches("check::document_failed").count() == 1
            && stderr.contains("the empty document"),
        "the empty document alone should fail: {stderr}"
    );

    let elsewhere = tempfile::tempdir().expect("tempdir");
    ok(&[
        "render",
        path,
        "--blank",
        "-o",
        elsewhere.path().join("blank.pdf").to_str().unwrap(),
    ]);
}

/// A warning line on stdout does not garble a message, it corrupts the PDF the
/// caller is redirecting. `render` parses through the bound door, so the value
/// conform cannot rest warns.
#[test]
fn chatter_does_not_contaminate_the_stdout_artifact() {
    let dir = tempfile::tempdir().expect("tempdir");
    let doc = warning_doc(&dir);
    let memo = quillmark_fixtures::quills_path("sample_memo");
    let out = run(&[
        "render",
        memo.to_str().unwrap(),
        doc.to_str().unwrap(),
        "-o",
        "-",
    ]);

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "render -o - failed: {stderr}");
    assert!(
        out.stdout.starts_with(b"%PDF-"),
        "stdout starts with {:?}, not PDF bytes",
        String::from_utf8_lossy(&out.stdout[..out.stdout.len().min(40)])
    );
    assert!(
        out.stdout.ends_with(b"%%EOF\n") || out.stdout.ends_with(b"%%EOF"),
        "stdout has trailing bytes after the PDF trailer"
    );
    assert!(
        stderr.contains("conform::field_decode"),
        "the warning went somewhere other than stderr: {stderr}"
    );
}

/// A render numbers every page of several, deletes no file, and refuses `-o -`
/// rather than writing page one as the document.
#[test]
fn multi_page_svg_writes_one_file_per_page_and_refuses_stdout() {
    let dir = tempfile::tempdir().expect("tempdir");
    let doc = long_doc(&dir);
    let (quill, doc) = (status_report(), doc.to_str().unwrap().to_owned());
    let quill = quill.to_str().unwrap();

    let out = dir.path().join("out.svg");
    ok(&[
        "render",
        quill,
        &doc,
        "-f",
        "svg",
        "-o",
        out.to_str().unwrap(),
    ]);
    assert!(
        !out.exists(),
        "an unnumbered out.svg sits beside the numbered pages"
    );
    for page in 1..=2 {
        let path = dir.path().join(format!("out-{page}.svg"));
        let svg = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("page {page} was not written: {e}"));
        assert!(svg.contains("<svg"), "page {page} is not SVG");
    }

    let short = run(&["render", quill, "-f", "svg", "-o", out.to_str().unwrap()]);
    assert!(short.status.success());
    assert!(out.exists(), "a one-page render wrote no out.svg");
    for page in 1..=2 {
        let path = dir.path().join(format!("out-{page}.svg"));
        assert!(path.exists(), "the render deleted {}", path.display());
    }

    let out = run(&["render", quill, &doc, "-f", "svg", "-o", "-"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "multi-page -o - was not refused"
    );
    assert!(
        out.stdout.is_empty(),
        "a refused -o - still wrote {} bytes",
        out.stdout.len()
    );
}

/// A page's number can spell the name of an image the document draws.
#[test]
fn an_output_over_a_file_the_render_reads_is_refused_before_any_is_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let doc = long_doc(&dir);
    let mut body = std::fs::read_to_string(&doc).unwrap();
    body.push_str("![A chart](long-2.svg)\n");
    std::fs::write(&doc, body).unwrap();
    let chart = dir.path().join("long-2.svg");
    std::fs::write(&chart, "mine").unwrap();

    let out = run(&[
        "render",
        status_report().to_str().unwrap(),
        doc.to_str().unwrap(),
        "-f",
        "svg",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("long-2.svg"));
    assert_eq!(std::fs::read_to_string(&chart).unwrap(), "mine");
    assert!(!dir.path().join("long-1.svg").exists());
}

/// A page 9000 pt long passes the 16384 px raster ceiling at the default
/// 144 ppi, and renders at the ppi the refusal names.
#[test]
fn a_long_page_renders_png_at_a_lower_ppi() {
    let dir = typst_quill("", "#set page(width: 612pt, height: 9000pt)\nLong\n");
    let (quill, png) = (dir.path().to_str().unwrap(), dir.path().join("long.png"));
    let png_arg = png.to_str().unwrap();

    let out = run(&["render", quill, "-o", png_arg]);
    assert_eq!(out.status.code(), Some(1), "1224x18000 px was not refused");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("backend::invalid_raster_scale"), "{stderr}");

    ok(&["render", quill, "-o", png_arg, "--ppi", "131"]);
    let bytes = std::fs::read(&png).expect("the png was written");
    assert!(bytes.starts_with(b"\x89PNG"), "output is not a PNG");
}

/// status_report obliges `project`; `projet` is a typo of it.
const TYPO_DOC: &str = "~~~card-yaml\n$quill: status_report\nprojet: Hello\n~~~\n\nBody.\n";

/// A document that is missing or fails to read or parse does not stop the ones
/// after it being checked, and a location names the file it is in.
#[test]
fn check_lists_every_documents_diagnostics() {
    let dir = tempfile::tempdir().expect("tempdir");
    let typo = dir.path().join("typo.md");
    std::fs::write(&typo, TYPO_DOC).expect("write the typo document");
    let bad = dir.path().join("bad.md");
    std::fs::write(
        &bad,
        "~~~card-yaml\n$quill: status_report\nproject: [1\n~~~\n",
    )
    .expect("write the malformed document");
    let binary = dir.path().join("binary.md");
    std::fs::write(&binary, b"\xff\xfe").expect("write the non-UTF-8 document");
    let missing = dir.path().join("missing.md");
    let quill = status_report();
    let (quill, typo, bad, binary, missing) = (
        quill.to_str().unwrap(),
        typo.to_str().unwrap(),
        bad.to_str().unwrap(),
        binary.to_str().unwrap(),
        missing.to_str().unwrap(),
    );

    let out = run(&["check", quill, missing, binary, bad, typo]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(1),
        "a parse error passed check: {stderr}"
    );
    assert!(
        stderr.contains("check::unreadable_document")
            && stderr.contains("parse::")
            && stderr.contains("validation::unknown_field"),
        "check stopped at a failing document: {stderr}"
    );
    assert!(
        stderr.contains(&format!("{bad}:")) && !stderr.contains("input.md"),
        "a location does not name its file: {stderr}"
    );
}

/// `check --regions` renders each document and reports, without failing it,
/// the filled fields no click reaches and those an enclosing field's region
/// reaches; a render that fails is the document's error.
#[test]
fn check_regions_reports_reach_and_fails_only_on_a_failed_render() {
    let memo = quillmark_fixtures::quills_path("sample_memo");
    let example_dir = tempfile::tempdir().expect("tempdir");
    let example = example_dir.path().join("example.md");
    let markdown = quillmark::quill_from_path(&memo)
        .expect("the fixture loads")
        .example_document()
        .expect("the fixture declares examples")
        .to_markdown();
    std::fs::write(&example, markdown).expect("write the example");
    let stdout = ok(&[
        "check",
        "--regions",
        memo.to_str().unwrap(),
        example.to_str().unwrap(),
    ]);
    assert!(
        stdout.contains("unreachable  main.memo_style")
            && stdout.contains("coarse       main.signature_block[0] ← main.signature_block"),
        "{stdout}"
    );

    let dir = typst_quill("", "#panic(\"PLATE FAILURE\")\n");
    let doc = dir.path().join("doc.md");
    std::fs::write(&doc, "~~~card-yaml\n$quill: q\n$kind: main\n~~~\n")
        .expect("write the document");
    let (quill, doc) = (dir.path().to_str().unwrap(), doc.to_str().unwrap());
    let out = run(&["check", "--regions", quill, doc]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("PLATE FAILURE"), "{stderr}");
}

/// A plate that reads every card as its one declared kind fails on a misspelled
/// `$kind`, and the warning naming the card prints ahead of the plate's error.
#[test]
fn a_failed_render_still_names_unclaimed_input() {
    let dir = typst_quill(
        "schema:\n  task:\n    fields:\n      title: { type: text }\n",
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #for card in qm.data.at(\"$cards\") [#qm.ink(card, \"title\")]\n",
    );
    let doc = dir.path().join("typo.md");
    std::fs::write(
        &doc,
        "~~~card-yaml\n$quill: q\n~~~\n\n~~~\n$kind: tsk\ntitle: Ship\n~~~\n",
    )
    .expect("write the input document");

    let out = run(&[
        "render",
        dir.path().to_str().unwrap(),
        doc.to_str().unwrap(),
        "-o",
        dir.path().join("typo.pdf").to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(1),
        "the plate did not fail: {stderr}"
    );
    let warning = stderr.find("validation::unknown_card");
    let error = stderr.find("typst::");
    assert!(
        warning.is_some() && error.is_some() && warning < error,
        "the warning should print ahead of the plate's error: {stderr}"
    );
}

/// `--today` is the render date a `today` field renders as; without it the CLI
/// supplies the local date, and a plate asking `datetime.today()` still renders.
#[test]
fn render_dates_a_today_field() {
    let dir = typst_quill(
        "schema:\n  main:\n    fields:\n      issued: { type: date, default: today }\n",
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #assert.eq(qm.data.issued, datetime.today())\n",
    );
    let quill = dir.path().to_str().unwrap();
    let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();

    ok(&[
        "render",
        quill,
        "--today",
        "2026-03-14",
        "-o",
        &path("pinned.svg"),
    ]);
    ok(&["render", quill, "-o", &path("local.svg")]);
    assert_eq!(
        run(&["render", quill, "--today", "today"]).status.code(),
        Some(2)
    );
}

/// An image beside the document draws; one reached through a link out of
/// the directory is not read, and its warning says where the CLI looked.
#[cfg(unix)]
#[test]
fn render_reads_images_beside_the_document_and_no_further() {
    const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R', 0,
        0, 0, 2, 0, 0, 0, 2, 8, 2, 0, 0, 0, 0xfd, 0xd4, 0x9a, 0x73, 0, 0, 0, 0x0e, b'I', b'D',
        b'A', b'T', 0x78, 0x9c, 0x63, 0x38, 0x01, 0x06, 0x0c, 0x10, 0x0a, 0x00, 0x41, 0xae, 0x09,
        0x61, 0x03, 0xa7, 0x9d, 0xc3, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
    ];
    let quill = typst_quill(
        "schema:\n  main:\n    body: {}\n",
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.data.at(\"$body\")\n",
    );
    let outside = tempfile::tempdir().expect("tempdir");
    std::fs::write(outside.path().join("secret.png"), PNG).expect("write secret.png");
    let docs = tempfile::tempdir().expect("tempdir");
    std::fs::write(docs.path().join("photo.png"), PNG).expect("write photo.png");
    std::os::unix::fs::symlink(
        outside.path().join("secret.png"),
        docs.path().join("link.png"),
    )
    .expect("symlink");
    let doc = docs.path().join("doc.md");
    std::fs::write(
        &doc,
        "~~~\n$quill: q\n~~~\n\n![A photo](photo.png)\n\n![A secret](link.png)\n",
    )
    .expect("write doc.md");

    let out = run(&[
        "render",
        quill.path().to_str().unwrap(),
        doc.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("report");
    let said: Vec<(&str, &str)> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["code"].as_str().unwrap(), d["message"].as_str().unwrap()))
        .collect();
    assert!(
        matches!(said[..], [("image::missing", message)] if message.contains("link.png")),
        "{said:?}"
    );
    let hint = report["diagnostics"][0]["hint"].as_str().unwrap();
    assert!(hint.contains("relative path inside"), "{hint}");
}
