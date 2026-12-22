use std::fs;
use std::process::Command;

/// A main file below the root finds `hints.typ` beside it, a `@local`
/// package under `--package-path`, and `sys.inputs` from `--input`.
#[test]
fn a_nested_main_file_resolves_hints_packages_and_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let package = root.join("packages/local/greet/0.1.0");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("typst.toml"),
        "[package]\nname = \"greet\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n",
    )
    .unwrap();
    fs::write(package.join("lib.typ"), "#let greet(who) = [Hello, #who.]").unwrap();
    fs::create_dir_all(root.join("doc")).unwrap();
    fs::write(
        root.join("doc/main.typ"),
        "#import \"hints.typ\"\n\
         #import \"@local/greet:0.1.0\": greet\n\
         #assert.eq(sys.inputs.who, \"Word\")\n\
         #hints.list(((format: \"decimal\", suffix: \". \"),))[\n\
           #hints.label(1)[1.#h(4pt)]#greet(sys.inputs.who)\n\
         ]\n",
    )
    .unwrap();

    let out = root.join("out.docx");
    let run = Command::new(env!("CARGO_BIN_EXE_qmdocx"))
        .arg(root.join("doc/main.typ"))
        .arg(&out)
        .args(["--root", root.to_str().unwrap()])
        .args(["--package-path", root.join("packages").to_str().unwrap()])
        .args(["--input", "who=Word", "--ignore-system-fonts"])
        .env("XDG_CACHE_HOME", root.join("cache"))
        .output()
        .unwrap();

    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(fs::read(&out).unwrap().starts_with(b"PK\x03\x04"));
}

#[test]
fn a_main_file_outside_the_root_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("root")).unwrap();
    fs::write(dir.path().join("main.typ"), "Hi").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_qmdocx"))
        .arg(dir.path().join("main.typ"))
        .args(["--root", dir.path().join("root").to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1));
}

#[test]
fn an_input_that_is_not_typ_is_refused_as_an_invocation_error() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("paper.tex"), "Hi").unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_qmdocx"))
        .arg(dir.path().join("paper.tex"))
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(2));
    assert!(!dir.path().join("paper.docx").exists());
}

#[test]
fn a_second_source_in_the_outputs_place_is_refused_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.typ", "b.typ"] {
        fs::write(dir.path().join(name), "Hi").unwrap();
    }
    let run = Command::new(env!("CARGO_BIN_EXE_qmdocx"))
        .args(["a.typ", "b.typ"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(2));
    assert_eq!(fs::read(dir.path().join("b.typ")).unwrap(), b"Hi");
}

/// `-` reads the main file from stdin, at the top of the current directory,
/// so `hints.typ` and a relative image resolve from there.
#[test]
fn a_main_file_piped_in_resolves_from_the_current_directory() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("dot.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'><rect width='1' height='1'/></svg>",
    )
    .unwrap();
    let out = dir.path().join("out.docx");
    let mut child = Command::new(env!("CARGO_BIN_EXE_qmdocx"))
        .args(["-", out.to_str().unwrap(), "--ignore-system-fonts"])
        .current_dir(dir.path())
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"#import \"hints.typ\"\n\
              #hints.list(((format: \"decimal\", suffix: \". \"),))[\n\
                #hints.label(1)[1.#h(4pt)]Piped in.\n\
              ]\n\
              #image(\"dot.svg\", width: 10pt)\n",
        )
        .unwrap();
    let run = child.wait_with_output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(fs::read(&out).unwrap().starts_with(b"PK\x03\x04"));
}

#[test]
fn stdin_with_no_output_is_an_invocation_error() {
    let dir = tempfile::tempdir().unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_qmdocx"))
        .arg("-")
        .current_dir(dir.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(2));
}
