//! The parity corpus, `crates/fixtures/resources/parity/parity.json`, asserted
//! on every surface (`crates/fixtures/resources/parity/README.md`).

#![cfg(feature = "typst")]

use quillmark::{Diagnostic, Document, Engine, OutputFormat, Quill, RenderOptions};
use quillmark_content::{
    markdown::{from_markdown, to_markdown},
    model::Content,
};
use quillmark_core::document::Target;
use quillmark_fixtures::{quills_path, resource_path};
use serde_json::{Value, json};

mod common;

const FRONTMATTER: &str = "# Parity\n\n~~~yaml\n$quill: table_demo@0.1.0\n~~~\n";

#[test]
fn every_entry_holds_on_every_surface() {
    let corpus = std::fs::read_to_string(resource_path("parity/parity.json")).expect("reads");
    let corpus: Vec<Value> = serde_json::from_str(&corpus).expect("a JSON array");

    // The corpus sets its font runs in Roboto, which only a library offers.
    let roboto = include_bytes!("../../backends/typst/src/fonts/Roboto.ttf").to_vec();
    let engine = Engine::with_fonts(vec![roboto]).expect("Roboto is a font library");
    let quill = quillmark::quill_from_path(quills_path("table_demo")).expect("table_demo loads");
    let failures: Vec<String> = corpus
        .iter()
        .flat_map(|entry| {
            let name = entry["name"].as_str().expect("every entry has a name");
            check(entry, &engine, &quill)
                .into_iter()
                .map(move |f| format!("{name}: {f}"))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn check(entry: &Value, engine: &Engine, quill: &Quill) -> Vec<String> {
    let value = &entry["content"];
    let content = match Content::from_value(value) {
        Ok(c) => c,
        Err(e) => return vec![format!("content does not decode: {e}")],
    };
    let mut failures = Vec::new();
    if content.to_value() != *value {
        failures.push(format!("content is not canonical: {}", content.to_value()));
    }
    let reimports = entry.get("reimports").unwrap_or(value);
    match from_markdown(&to_markdown(&content)) {
        Ok(again) if again.content.to_value() == *reimports && again.warnings.is_empty() => {}
        again => failures.push(format!("to_markdown re-imports as {again:?}")),
    }

    let held = holding(&content);
    let mut revised = held.clone();
    match revised.revise(&held.to_markdown_annotated().markdown) {
        Ok(r) if *revised.document_card().body() == content && r.warnings.is_empty() => {}
        r => failures.push(format!(
            "the annotated read revises to {}: {r:?}",
            revised.document_card().body().to_value()
        )),
    }

    let doc = match entry["markdown"].as_str() {
        Some(markdown) => match Document::parse(&format!("{FRONTMATTER}\n{markdown}\n")) {
            Ok(parsed) => {
                let body = parsed.document.document_card().body().to_value();
                if body != *value {
                    failures.push(format!("a body stores {body}"));
                }
                let dropped = dropped_constructs(&parsed.warnings);
                if dropped != entry["signals"]["import"] {
                    failures.push(format!("a parse warns {dropped}"));
                }
                parsed.document
            }
            Err(e) => return vec![format!("a body does not parse: {e}")],
        },
        None => held,
    };
    failures.extend(surfaces(entry, engine, quill, &doc));
    failures
}

/// A document whose body holds `content`, written through `replace`.
fn holding(content: &Content) -> Document {
    let mut doc = Document::parse(FRONTMATTER)
        .expect("frontmatter parses")
        .document;
    doc.document_card_mut()
        .replace(Target::Body, content, None)
        .expect("a canonical content replaces the empty body");
    doc
}

/// The lowering, `validate` and a one-shot render of `doc` through `quill`.
fn surfaces(entry: &Value, engine: &Engine, quill: &Quill, doc: &Document) -> Vec<String> {
    let mut failures = Vec::new();
    let signals = &entry["signals"];
    let lowering = match lowering(quill, doc) {
        Ok(l) => l,
        Err(e) => return vec![e],
    };
    let Some(properties) = entry["typst"].as_array() else {
        return vec!["typst is not an array".into()];
    };
    for property in properties {
        let Some(property) = property.as_str() else {
            failures.push(format!("typst holds a non-string {property}"));
            continue;
        };
        if !lowering.contains(property) {
            failures.push(format!("lowering lacks {property:?}:\n{lowering}"));
        }
    }

    let validated = quill.validate(doc);
    let codes: Value = validated.iter().filter_map(|d| d.code.clone()).collect();
    if codes != *signals.get("validate").unwrap_or(&json!([])) {
        failures.push(format!("validate warns {codes}"));
    }

    match engine.render(
        quill,
        doc,
        common::test_date(),
        &RenderOptions::default().with_output_format(OutputFormat::SVG),
    ) {
        Ok(result) => {
            let codes: Value = result
                .warnings
                .iter()
                .filter_map(|d| d.code.clone())
                .collect();
            if codes != signals["render"] {
                failures.push(format!("render warns {codes}"));
            }
            let at_validate = declines(&validated);
            let at_render = declines(&result.warnings);
            if at_validate != at_render {
                failures.push(format!(
                    "validate declines {at_validate:?} where the render declines {at_render:?}"
                ));
            }
        }
        Err(e) => failures.push(format!("render fails: {e:?}")),
    }
    failures
}

fn declines(diags: &[Diagnostic]) -> Vec<Diagnostic> {
    let mut declines: Vec<_> = diags
        .iter()
        .filter(|d| d.code.as_deref() == Some("backend::declined_construct"))
        .cloned()
        .collect();
    declines.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.message.cmp(&b.message)));
    declines
}

fn dropped_constructs(warnings: &[Diagnostic]) -> Value {
    warnings
        .iter()
        .filter(|d| d.code.as_deref() == Some("parse::dropped_construct"))
        .map(|d| json!({ "construct": d.args.get("construct"), "count": d.args.get("count") }))
        .collect()
}

/// The body's markup block in the generated helper, the one `emit_content`
/// writes: the `_qm_cN` block the data literal's `$body` names, from its `#let`
/// to the next top-level `#let` or doc comment. A blank body lowers to `""`
/// and has no block.
fn lowering(quill: &Quill, doc: &Document) -> Result<String, String> {
    let plate = quill
        .plate_checked(doc, common::test_date())
        .map_err(|e| format!("compile fails: {e:?}"))?;
    let workspace = quillmark_typst::workspace::workspace(
        quill,
        &plate,
        &Default::default(),
        &Default::default(),
    )
    .map_err(|e| format!("workspace fails: {e:?}"))?;
    let lib = workspace
        .files
        .iter()
        .find(|(path, _)| path.ends_with("lib.typ"))
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .ok_or("the workspace holds no lib.typ")?;
    let id = match lib.split_once("\"$body\": _qm_c") {
        Some((_, rest)) => {
            let n = rest.bytes().take_while(u8::is_ascii_digit).count();
            format!("_qm_c{}", &rest[..n])
        }
        None if lib.contains("\"$body\": \"\"") => return Ok(String::new()),
        None => return Err("the helper's data literal names no `$body` block".into()),
    };
    let at = lib
        .find(&format!("#let {id} = [\n"))
        .ok_or_else(|| format!("the helper binds no `{id}` block"))?;
    let block = &lib[at..];
    let end = ["\n#let ", "\n///"]
        .iter()
        .filter_map(|stop| block[1..].find(stop).map(|i| i + 1))
        .min()
        .unwrap_or(block.len());
    Ok(block[..end].to_string())
}
