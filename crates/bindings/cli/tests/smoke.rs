//! Both subcommands, against fixture quills. The bin carries
//! `test = false` (its name collides with the library crate), so these drive
//! the built executable: arg parsing, exit status, and the bytes that land on
//! stdout/stderr. Depth belongs to the core tests the commands delegate to.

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
    let out = run(args);
    assert!(
        out.status.success(),
        "`qmcli {}` exited {:?}\nstderr: {}",
        args.join(" "),
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("stdout is UTF-8")
}

/// A shipped quill passes `check` alone, and each verb the CLI no longer
/// carries exits 2 naming where it went.
#[test]
fn check_passes_a_shipped_quill_and_gone_verbs_name_their_place() {
    let quill = status_report();
    let stdout = ok(&["check", quill.to_str().unwrap()]);
    assert!(stdout.starts_with("pass "), "{stdout}");
    for (verb, instead) in [
        ("validate", "qmcli check"),
        ("info", "quill.schema"),
        ("schema", "quill.schema"),
        ("pack", "quill.toBundle()"),
        ("workspace", "typstWorkspace(engine, quill, doc)"),
    ] {
        let out = run(&[verb, quill.to_str().unwrap()]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{verb}: {stderr}");
        assert!(stderr.contains(instead), "{verb}: {stderr}");
    }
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

/// A quill directory carrying just `yaml`, for the failure paths no shipped
/// fixture covers.
fn quill_with_config(yaml: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("Quill.yaml"), yaml).expect("write Quill.yaml");
    dir
}

/// A quill whose plate is missing fails `check` once, under one FAIL line.
#[test]
fn a_failing_check_prints_one_verdict() {
    let dir = quill_with_config(
        r#"quill:
  name: broken
  version: 0.1.0
  backend: typst
  description: Names a plate that is not there
typst:
  plate_file: absent.typ
schema:
  main:
    fields:
      title:
        description: title of document
        type: text
"#,
    );

    let out = run(&["check", dir.path().to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "a failing check exited {:?}",
        out.status.code()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stderr
            .lines()
            .filter(|line| line.starts_with("FAIL"))
            .count(),
        1,
        "expected one verdict line: {stderr}"
    );
    assert!(stderr.contains("typst::plate_missing"), "{stderr}");
}

/// The plate contract, which only a render reaches: this plate indexes
/// a card the seeded document carries and the empty document does not, so
/// `render` passes it and `check` does not.
#[test]
fn check_renders_the_empty_document_a_seeded_render_would_miss() {
    let dir = quill_with_config(
        r#"quill:
  name: brittle
  version: 0.1.0
  backend: typst
  description: A plate that indexes a card the empty document does not carry
typst:
  plate_file: plate.typ
schema:
  main:
    fields:
      title:
        description: title of document
        type: text
  note:
    description: A note
    fields:
      author:
        description: who wrote it
        type: text
"#,
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #qm.data.title\n\
         #qm.data.at(\"$cards\").at(0).author\n",
    )
    .expect("write plate.typ");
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

/// A warning on the example fails the quill, which it fails on no canonical
/// document. A root `example.md` is an ordinary file, which warns: the example
/// is what the quill declares.
#[test]
fn check_fails_a_quill_whose_example_warns() {
    let config = |body: &str| {
        format!(
            "quill:\n  name: w\n  version: 0.1.0\n  backend: typst\n  description: w\n\
             typst:\n  plate_file: plate.typ\nschema:\n  main:\n{body}    fields:\n      \
             title:\n        description: title of document\n        type: text\n"
        )
    };
    let dir = quill_with_config(&config(""));
    std::fs::write(dir.path().join("plate.typ"), "hi\n").expect("write plate.typ");
    std::fs::write(
        dir.path().join("example.md"),
        "~~~\n$quill: w\ntitel: x\n~~~\n",
    )
    .expect("write example.md");
    let path = dir.path().to_str().unwrap();

    let out = run(&["check", path]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("check::example_file_ignored"), "{stderr}");
    assert_eq!(run(&["check", path, "--strict"]).status.code(), Some(1));

    std::fs::write(
        dir.path().join("Quill.yaml"),
        config("    body:\n      example: \"![a](a.png)\"\n"),
    )
    .expect("write Quill.yaml");

    let out = run(&["check", path]);
    assert_eq!(out.status.code(), Some(1), "{:?}", out.status.code());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("check::example_not_clean"), "{stderr}");
    let declines = stderr.matches("image::missing").count();
    assert_eq!(
        declines, 1,
        "the image is reported {declines} times: {stderr}"
    );
}

/// A backend load warning each canonical render repeats is reported once,
/// whether the renders succeed or fail.
#[test]
fn check_reports_a_load_warning_once() {
    for plate in ["hi\n", "#nowhere\n"] {
        let dir = quill_with_config(
            "quill:\n  name: w\n  version: 0.1.0\n  backend: typst\n  description: w\n",
        );
        std::fs::write(dir.path().join("plate.typ"), plate).expect("write plate.typ");
        std::fs::create_dir_all(dir.path().join("packages/bare")).expect("mkdir");
        std::fs::write(dir.path().join("packages/bare/lib.typ"), "#let x = 1\n")
            .expect("write a package with no manifest");
        let out = run(&["check", dir.path().to_str().unwrap()]);
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            text.matches("typst::package_manifest").count(),
            1,
            "{plate:?}: {text}"
        );
    }
}

/// `check` runs the plate check a render would, a quill holding no plate at
/// all included.
#[test]
fn check_refuses_a_plate_a_render_refuses() {
    for (typst, plate) in [
        ("typst:\n  plate_file: tpl/../plate.typ\n", "plate.typ"),
        ("", "main.typ"),
    ] {
        let dir = quill_with_config(&format!(
            "quill:\n  name: d\n  version: 0.1.0\n  backend: typst\n  description: d\n{typst}"
        ));
        std::fs::write(dir.path().join(plate), "hi\n").expect("write the plate");
        let out = run(&["check", dir.path().to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(1), "{typst:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("typst::plate_missing"),
            "{typst:?}: {stderr}"
        );
    }
}

/// `check` reads an acroform quill's `Form.yaml` as `open` does: one absent
/// or unparseable fails it.
#[test]
fn check_refuses_a_form_spec_a_render_refuses() {
    let form = quillmark_fixtures::quills_path("sample_form");
    let quill = |spec: Option<(&str, &[u8])>| {
        let dir = tempfile::tempdir().expect("tempdir");
        for file in ["Quill.yaml", "form.pdf"] {
            std::fs::copy(form.join(file), dir.path().join(file)).expect("copy the fixture");
        }
        if let Some((name, bytes)) = spec {
            std::fs::write(dir.path().join(name), bytes).expect("write the spec");
        }
        dir
    };
    let spec = std::fs::read(form.join("Form.yaml")).expect("read Form.yaml");

    ok(&[
        "check",
        quill(Some(("Form.yaml", &spec))).path().to_str().unwrap(),
    ]);
    for (spec, code) in [
        (None, "acroform::missing_form_spec"),
        (
            Some(("Form.yaml", &b"fields: [\n"[..])),
            "acroform::invalid_form_spec",
        ),
    ] {
        let dir = quill(spec);
        let out = run(&["check", dir.path().to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(1), "{code}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains(code), "{code}: {stderr}");
    }
}

/// A config that will not load is a quill failure, and reads as one.
#[test]
fn an_unloadable_quill_is_not_an_invalid_argument() {
    let dir = quill_with_config("quill:\n  name: broken\n  backend: typst\n");

    let out = run(&["check", dir.path().to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "an unloadable quill exited {:?}",
        out.status.code()
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("quill::missing_version"),
        "the load diagnostics are missing: {stderr}"
    );
    assert!(
        !stderr.contains("Invalid argument"),
        "a load failure is labelled an invalid argument: {stderr}"
    );
}

/// `-o` names a directory that does not exist yet, and the artifact still lands
/// there.
#[test]
fn render_writes_a_pdf_creating_parent_directories() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("nested").join("deeper").join("out.pdf");

    let out = run(&[
        "render",
        status_report().to_str().unwrap(),
        "-o",
        path.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "render exited nonzero: {stderr}");

    let bytes = std::fs::read(&path).expect("the -o file exists");
    assert!(
        bytes.starts_with(b"%PDF-"),
        "output is not a PDF (first bytes: {:?})",
        &bytes[..bytes.len().min(8)]
    );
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

/// A render numbers every page of several, deletes no file, naming the ones
/// beside its pages that it did not write, and refuses `-o -` rather than
/// writing page one as the document.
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
    let said = String::from_utf8_lossy(&short.stderr);
    assert!(out.exists(), "a one-page render wrote no out.svg");
    for page in 1..=2 {
        let path = dir.path().join(format!("out-{page}.svg"));
        assert!(path.exists(), "the render deleted {}", path.display());
    }
    assert!(
        said.contains(dir.path().join("out-1.svg").to_str().unwrap()),
        "{said}"
    );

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
    let dir = quill_with_config(
        r#"quill:
  name: longq
  version: 0.1.0
  backend: typst
  description: One page long on one axis
typst:
  plate_file: plate.typ
schema:
  main:
    fields: {}
"#,
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        "#set page(width: 612pt, height: 9000pt)\nLong\n",
    )
    .expect("write plate.typ");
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

/// A warning passes and `--strict` fails it; an error fails either way, and a
/// document that is missing or fails to read or parse does not stop the ones
/// after it being checked, and a location names the file it is in.
#[test]
fn check_lists_every_diagnostic_and_strict_fails_on_a_warning() {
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

    let out = run(&["check", quill, typo]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "warnings alone failed check: {stderr}"
    );
    assert!(
        stderr.contains("validation::unknown_field"),
        "check omits the warning: {stderr}"
    );

    let out = run(&["check", "--strict", quill, typo]);
    assert_eq!(out.status.code(), Some(1), "--strict passed a warning");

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

    let dir = quill_with_config(
        "quill:\n  name: failing\n  version: 0.1.0\n  backend: typst\n  description: d\n\
         typst:\n  plate_file: plate.typ\n",
    );
    std::fs::write(dir.path().join("plate.typ"), "#panic(\"PLATE FAILURE\")\n")
        .expect("write the plate");
    let doc = dir.path().join("doc.md");
    std::fs::write(&doc, "~~~card-yaml\n$quill: failing\n$kind: main\n~~~\n")
        .expect("write the document");
    let (quill, doc) = (dir.path().to_str().unwrap(), doc.to_str().unwrap());
    ok(&["check", quill, doc]);
    let out = run(&["check", "--regions", quill, doc]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("PLATE FAILURE"), "{stderr}");
}

/// `render` prints the input its page leaves out, once.
#[test]
fn render_warns_on_unclaimed_input() {
    let dir = tempfile::tempdir().expect("tempdir");
    let doc = dir.path().join("typo.md");
    std::fs::write(&doc, TYPO_DOC).expect("write the input document");

    let out = run(&[
        "render",
        status_report().to_str().unwrap(),
        doc.to_str().unwrap(),
        "-o",
        dir.path().join("typo.pdf").to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "render exited nonzero: {stderr}");
    assert_eq!(
        stderr.matches("validation::unknown_field").count(),
        1,
        "the undeclared key should warn once: {stderr}"
    );
}

/// A plate that reads every card as its one declared kind fails on a misspelled
/// `$kind`, and the warning naming the card prints ahead of the plate's error.
#[test]
fn a_failed_render_still_names_unclaimed_input() {
    let dir = quill_with_config(
        r#"quill:
  name: tasks
  version: 0.1.0
  backend: typst
  description: A plate that reads every card as a task
typst:
  plate_file: plate.typ
schema:
  task:
    description: A task
    fields:
      title:
        description: what the task delivers
        type: text
"#,
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #for card in qm.data.at(\"$cards\") [#qm.ink(card, \"title\")]\n",
    )
    .expect("write plate.typ");
    let doc = dir.path().join("typo.md");
    std::fs::write(
        &doc,
        "~~~card-yaml\n$quill: tasks\n~~~\n\n~~~\n$kind: tsk\ntitle: Ship\n~~~\n",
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

/// Exit 2 rather than 1: a script reading the status can tell an invocation
/// `clap` rejected from a command that ran and refused.
#[test]
fn a_usage_error_exits_two_with_stderr() {
    let out = run(&["render", "--bogus"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "expected a usage exit 2, got {:?}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.stderr.is_empty(),
        "usage error wrote nothing to stderr"
    );
}

/// The Typst `--version` names is the one a plate compiles against: a plate
/// asserting `sys.version` equals it validates.
#[test]
fn version_names_the_typst_a_plate_compiles_against() {
    let version = ok(&["--version"]);
    let typst = version
        .trim()
        .strip_suffix(')')
        .and_then(|v| v.split_once(" (Typst "))
        .map(|(_, typst)| typst.to_owned())
        .unwrap_or_else(|| panic!("`--version` names no Typst: {version}"));

    let dir = quill_with_config(
        r#"quill:
  name: typst_version
  version: 0.1.0
  backend: typst
  description: Asserts the Typst it compiles against
typst:
  plate_file: plate.typ
schema:
  main:
    fields:
      title:
        description: title of document
        type: text
"#,
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        format!("#assert.eq(str(sys.version), \"{typst}\")\n"),
    )
    .expect("write plate.typ");
    ok(&["check", dir.path().to_str().unwrap()]);
}

/// Both commands route a typo'd path through the loader, which names the path
/// rather than the `Quill.yaml` a directory that does not exist cannot be
/// missing. Exit 1 rather than any non-zero code: a panic exits differently,
/// so a script reading the status can tell a refusal from a crash.
#[test]
fn a_missing_quill_path_exits_one_naming_the_path_on_every_command() {
    for cmd in ["render", "check"] {
        let out = run(&[cmd, "/nonexistent/quill/path"]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "`qmcli {cmd}`: {stderr}");
        assert!(
            stderr.contains("/nonexistent/quill/path") && !stderr.contains("Quill.yaml"),
            "`qmcli {cmd}` on a missing path: {stderr}"
        );
    }
}

#[test]
fn unknown_format_fails_loudly() {
    let quill = status_report();
    let out = run(&["render", quill.to_str().unwrap(), "-f", "odt", "-o", "-"]);
    assert_eq!(out.status.code(), Some(2), "unknown format was not refused");
    assert!(
        !out.stderr.is_empty(),
        "unknown format wrote nothing to stderr"
    );
}

/// An `-o` extension naming a format supplies an omitted `-f` and refuses a
/// disagreeing one before any file is written; an extension naming none is
/// written as given.
#[test]
fn the_output_extension_reconciles_with_the_format_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let quill = status_report();
    let quill = quill.to_str().unwrap();
    let path = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();

    ok(&["render", quill, "-o", &path("inferred.SVG")]);
    let svg = std::fs::read_to_string(dir.path().join("inferred.SVG"))
        .expect("render wrote the inferred file");
    assert!(svg.contains("<svg"), "-o inferred.SVG did not write SVG");

    let out = run(&["render", quill, "-f", "png", "-o", &path("clash.pdf")]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "-f png -o clash.pdf was not refused"
    );
    let written: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|name| name != "inferred.SVG")
        .collect();
    assert!(written.is_empty(), "a refused render wrote {written:?}");

    ok(&["render", quill, "-f", "svg", "-o", &path("page.bin")]);
    let svg = std::fs::read_to_string(dir.path().join("page.bin")).expect("page.bin exists");
    assert!(svg.contains("<svg"), "-f svg -o page.bin did not write SVG");
}

/// `--format` parses case-insensitively, and the derived filename is the
/// quill's name and the parsed format's id, not the flag as typed.
#[test]
fn format_casing_does_not_reach_the_output_filename() {
    let dir = tempfile::tempdir().expect("tempdir");
    let quill = status_report();

    let out = cli()
        .current_dir(dir.path())
        .args(["render", quill.to_str().unwrap(), "-f", "PDF"])
        .output()
        .expect("the built binary is executable");
    assert!(
        out.status.success(),
        "render -f PDF exited {:?}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        dir.path().join("status_report.pdf").is_file(),
        "status_report.pdf missing; dir holds {:?}",
        std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect::<Vec<_>>()
    );
}

/// `--json` prints one report and nothing else, on success and on a refusal,
/// and the old spellings fail naming their replacements.
#[test]
fn json_prints_one_report_and_old_spellings_name_their_replacements() {
    let dir = tempfile::tempdir().expect("tempdir");
    let doc = warning_doc(&dir);
    let out_path = dir.path().join("out.pdf");
    let memo = quillmark_fixtures::quills_path("sample_memo");
    let report = |out: &Output| -> serde_json::Value {
        assert!(
            out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("stdout is one JSON object")
    };

    let out = run(&[
        "render",
        memo.to_str().unwrap(),
        doc.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
        "--json",
    ]);
    assert!(out.status.success(), "exited {:?}", out.status.code());
    let said = report(&out);
    assert_eq!(said["ok"], true);
    assert_eq!(said["files"][0], out_path.to_str().unwrap());
    assert!(
        said["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "conform::field_decode" && d["severity"] == "warning"),
        "{said}"
    );

    let out = run(&["render", memo.to_str().unwrap(), "-f", "odt", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(report(&out)["ok"], false);

    for (flag, instead) in [
        (&["--stdout"][..], "-o -"),
        (&["--quiet"], "--json"),
        (&["--seed"], "--blank"),
        (&["--output-data", "d.json"], "compile_data"),
    ] {
        let out = run(&[&["render", memo.to_str().unwrap()][..], flag].concat());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{flag:?}: {stderr}");
        assert!(stderr.contains(instead), "{flag:?}: {stderr}");
    }
}

/// With no document `render` writes the quill's example, or under `--blank`
/// its blank form, as `<quill>.<format>`; a document's file lands beside it.
#[test]
fn render_names_its_file_after_the_quill_or_beside_the_document() {
    let dir = tempfile::tempdir().expect("tempdir");
    let memo = quillmark_fixtures::quills_path("sample_memo");
    let in_dir = |args: &[&str]| {
        let out = cli()
            .current_dir(dir.path())
            .args(args)
            .output()
            .expect("the built binary is executable");
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("stdout is UTF-8")
    };
    assert_eq!(
        in_dir(&["render", memo.to_str().unwrap()]).trim(),
        "sample_memo.pdf"
    );
    let example = std::fs::read(dir.path().join("sample_memo.pdf")).expect("written");
    in_dir(&["render", memo.to_str().unwrap(), "--blank"]);
    let blank = std::fs::read(dir.path().join("sample_memo.pdf")).expect("written");
    assert_ne!(example, blank, "--blank rendered the example");

    let doc = warning_doc(&dir);
    in_dir(&[
        "render",
        memo.to_str().unwrap(),
        doc.to_str().unwrap(),
        "-f",
        "docx",
    ]);
    assert!(dir.path().join("warning.docx").is_file());

    for args in [
        vec![
            "render",
            memo.to_str().unwrap(),
            doc.to_str().unwrap(),
            "--blank",
        ],
        vec![
            "render",
            memo.to_str().unwrap(),
            "-o",
            dir.path().to_str().unwrap(),
        ],
    ] {
        assert_eq!(run(&args).status.code(), Some(2), "{args:?}");
    }
}

/// A render with no `-o` run inside a quill lands in its reserved `out/`, so the
/// quill never carries it; an explicit `-o` is written as given.
#[test]
fn a_default_render_inside_a_quill_lands_in_its_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let quill = dir.path().join("status_report");
    copy_dir(&status_report(), &quill);
    let in_quill = |args: &[&str]| {
        let out = cli()
            .current_dir(&quill)
            .args(args)
            .output()
            .expect("the built binary is executable");
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("stdout is UTF-8")
    };
    assert_eq!(in_quill(&["render", "."]).trim(), "out/status_report.pdf");
    assert!(quill.join("out/status_report.pdf").is_file());
    assert!(!quill.join("status_report.pdf").exists());
    assert!(
        quillmark::quill_from_path(&quill)
            .unwrap()
            .files()
            .get_node("out")
            .is_none()
    );

    in_quill(&["render", ".", "-o", "kept.pdf"]);
    assert!(quill.join("kept.pdf").is_file());
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read_dir") {
        let path = entry.expect("entry").path();
        let at = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &at);
        } else {
            std::fs::copy(&path, &at).expect("copy");
        }
    }
}

/// `--today` is the render date a `today` field renders as; without it the CLI
/// supplies the local date, and a plate asking `datetime.today()` still renders.
#[test]
fn render_dates_a_today_field() {
    let dir = quill_with_config(
        r#"quill:
  name: dated
  version: 0.1.0
  backend: typst
  description: A field dated by the day it renders
typst:
  plate_file: plate.typ
schema:
  main:
    fields:
      issued: { type: date, default: today }
"#,
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n\
         #assert.eq(qm.data.issued, datetime.today())\n",
    )
    .expect("write plate.typ");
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
    ok(&["check", quill]);
    assert_eq!(
        run(&["render", quill, "--today", "today"]).status.code(),
        Some(2)
    );
}

/// file. The load's warning prints with the others ahead of that error.
#[test]
fn a_skipped_package_warns_on_a_failed_render() {
    let dir = quill_with_config(
        "quill:\n  name: pkg\n  version: 0.1.0\n  backend: typst\n  description: d\n\
         typst:\n  plate_file: plate.typ\n",
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        "#import \"@local/broken:0.1.0\": x\n#x\n",
    )
    .expect("write plate.typ");
    std::fs::create_dir_all(dir.path().join("packages/broken")).expect("mkdir");
    std::fs::write(dir.path().join("packages/broken/lib.typ"), "#let x = 1\n")
        .expect("write lib.typ");
    let quill = dir.path().to_str().unwrap();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let path = |name: &str| elsewhere.path().join(name).to_str().unwrap().to_owned();

    let out = run(&["render", quill, "-o", &path("out.pdf")]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let at = |code: &str| {
        stderr
            .find(code)
            .unwrap_or_else(|| panic!("no {code}: {stderr}"))
    };
    assert!(
        at("typst::package_manifest") < at("typst::package_not_found"),
        "{stderr}"
    );
}

/// The engine names the spec a render reaches and the quill does not vendor;
/// the CLI names the command that fetches it.
#[test]
fn an_unvendored_preview_package_names_adopt() {
    let dir = quill_with_config(
        "quill:\n  name: pkg\n  version: 0.1.0\n  backend: typst\n  description: d\n\
         typst:\n  plate_file: plate.typ\n",
    );
    std::fs::write(
        dir.path().join("plate.typ"),
        "#import \"@preview/cetz:0.4.2\": canvas\n",
    )
    .expect("write plate.typ");
    let quill = dir.path().to_str().unwrap();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let out_path = elsewhere.path().join("out.pdf");

    let out = run(&["render", quill, "-o", out_path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("@preview/cetz:0.4.2"), "{stderr}");
    assert!(
        stderr.contains(&format!("npx quillmark adopt {quill} fetches")),
        "{stderr}"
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
    let quill = quill_with_config(
        "quill:\n  name: pictured\n  version: 0.1.0\n  backend: typst\n  description: p\n\
         typst:\n  plate_file: plate.typ\nschema:\n  main:\n    body:\n      description: prose\n",
    );
    std::fs::write(
        quill.path().join("plate.typ"),
        "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.data.at(\"$body\")\n",
    )
    .expect("write plate.typ");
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
        "~~~\n$quill: pictured\n~~~\n\n![A photo](photo.png)\n\n![A secret](link.png)\n",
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
