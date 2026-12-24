//! The shared grammar, held: every case in `conformance.json` produces its
//! exit code, its report's `ok`, its files and any codes or `checked` it lists.
//! `quillmark` on npm runs the same file, so the two shells cannot drift on what
//! an invocation means.

use std::path::Path;
use std::process::Command;

const CASES: &str = include_str!("conformance.json");

fn lay(dir: &Path, files: &serde_json::Map<String, serde_json::Value>) {
    for (path, contents) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).expect("mkdir");
        std::fs::write(at, contents.as_str().expect("contents are text")).expect("write");
    }
}

/// Every file under `dir` that the case did not lay, by its path from `dir`.
fn written(dir: &Path, laid: &[String]) -> Vec<String> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(at).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                out.push(rel.replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.retain(|f| !laid.contains(f));
    out.sort();
    out
}

#[test]
fn every_case_produces_its_exit_report_and_files() {
    let spec: serde_json::Value = serde_json::from_str(CASES).expect("conformance.json parses");
    for case in spec["cases"].as_array().expect("cases") {
        let args: Vec<&str> = case["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let dir = tempfile::tempdir().expect("tempdir");
        let mut laid = Vec::new();
        for (name, files) in spec["quills"].as_object().unwrap() {
            let files = files.as_object().unwrap();
            lay(&dir.path().join(name), files);
            laid.extend(files.keys().map(|f| format!("{name}/{f}")));
        }
        let documents = spec["documents"].as_object().unwrap();
        lay(dir.path(), documents);
        laid.extend(documents.keys().cloned());

        let out = Command::new(env!("CARGO_BIN_EXE_qmcli"))
            .current_dir(dir.path())
            .args(&args)
            .arg("--json")
            .output()
            .expect("the built binary is executable");
        let what = format!(
            "qmcli {}\nstdout: {}\nstderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            out.status.code(),
            case["exit"].as_i64().map(|c| c as i32),
            "{what}"
        );
        assert!(out.stderr.is_empty(), "{what}");
        let report: serde_json::Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {what}"));
        assert_eq!(report["ok"], case["ok"], "{what}");
        let expected: Vec<String> = case["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(written(dir.path(), &laid), expected, "{what}");
        let reported: Vec<String> = report["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap().replace('\\', "/"))
            .collect();
        assert_eq!(reported, expected, "{what}");
        if let Some(checked) = case.get("checked") {
            let judged: Vec<serde_json::Value> = report["checked"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}"))
                .iter()
                .map(|c| serde_json::json!([c["what"], c["ok"]]))
                .collect();
            assert_eq!(serde_json::Value::Array(judged), *checked, "{what}");
        }
        if let Some(codes) = case.get("codes") {
            let said: Vec<&serde_json::Value> = report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| &d["code"])
                .collect();
            let codes: Vec<&serde_json::Value> = codes.as_array().unwrap().iter().collect();
            assert_eq!(said, codes, "{what}");
        }
    }
}
