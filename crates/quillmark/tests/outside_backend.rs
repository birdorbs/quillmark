//! A backend of another crate, registered on an engine: it answers through the
//! same verbs as a built-in one, with formats and files of its own.

use quillmark::{
    Artifact, CalendarDate, Document, Engine, OutputFormat, Quill, RenderError, RenderOptions,
    RenderResult,
};
use quillmark_core::backend::{Backend, CompileInput, Compiled, Compiler};
use quillmark_core::quill::{BlockConstruct, FieldSchema, FieldType};

mod common;

const QUILL: &str = r#"
quill:
  name: page
  version: "1.0.0"
  backend: web
  description: A quill for a backend Quillmark does not ship
web:
  lang: fr
schema:
  main:
    body: {}
"#;

const WEB: OutputFormat = OutputFormat::new("web", "text/html");

#[derive(Debug)]
struct WebBackend;

struct WebCompiler {
    lang: String,
}

struct WebPage(String);

impl Backend for WebBackend {
    fn id(&self) -> &str {
        "web"
    }
    fn supported_formats(&self) -> &[OutputFormat] {
        &[WEB]
    }
    fn declines(&self) -> &[BlockConstruct] {
        &[BlockConstruct::Math]
    }
    fn refuses(&self, field: &FieldSchema) -> Option<&'static str> {
        matches!(field.r#type, FieldType::Bibliography).then_some("it cites nothing")
    }
    fn compiler(&self, source: &Quill) -> Result<Box<dyn Compiler>, RenderError> {
        let lang = source.config().backend_config["lang"].as_str();
        Ok(Box::new(WebCompiler {
            lang: lang.expect("the quill sets one").to_string(),
        }))
    }
}

impl Compiler for WebCompiler {
    fn compile(&mut self, input: CompileInput<'_>) -> Result<Box<dyn Compiled>, RenderError> {
        let body = input.data.main.body.as_ref().expect("main declares one");
        let text = &body.content.text;
        Ok(Box::new(WebPage(format!(
            "<html lang={}><p>{text}",
            self.lang
        ))))
    }
}

impl Compiled for WebPage {
    fn render(&self, format: OutputFormat, _: &RenderOptions) -> Result<RenderResult, RenderError> {
        Ok(RenderResult::new(
            vec![
                Artifact::new(self.0.clone().into_bytes(), format).at("index.html", "text/html"),
                Artifact::new(b"p{}".to_vec(), format).at("style.css", "text/css"),
            ],
            format,
        ))
    }
}

fn setup() -> (Engine, Quill) {
    let mut engine = Engine::new();
    engine.register_backend(Box::new(WebBackend));
    (engine, common::quill_from_files(&[("Quill.yaml", QUILL)]))
}

fn parse(quill: &Quill, body: &str) -> Document {
    let source = format!("~~~card-yaml\n$quill: page\n$kind: main\n~~~\n\n{body}\n");
    quill.parse(&source).expect("parses").document
}

fn today() -> CalendarDate {
    common::test_date()
}

#[test]
fn a_registered_backend_renders_its_own_format_as_named_files() {
    let (engine, quill) = setup();
    assert_eq!(engine.supported_formats(&quill).unwrap(), [WEB]);

    let doc = parse(&quill, "Bonjour");
    let result = engine
        .render(&quill, &doc, today(), &RenderOptions::default())
        .expect("renders");
    let files: Vec<_> = result
        .artifacts
        .iter()
        .map(|a| (a.path.as_deref().unwrap(), &*a.mime_type))
        .collect();
    assert_eq!(
        files,
        [("index.html", "text/html"), ("style.css", "text/css")]
    );
    assert_eq!(result.artifacts[0].bytes, b"<html lang=fr><p>Bonjour");
}

#[test]
fn a_registered_backends_declined_construct_is_warned_of_by_a_render() {
    let (engine, quill) = setup();
    let doc = parse(&quill, "It is $x^2$.");
    let result = engine
        .render(&quill, &doc, today(), &RenderOptions::default())
        .expect("renders");
    let codes: Vec<_> = result
        .warnings
        .iter()
        .filter_map(|d| d.code.as_deref())
        .collect();
    assert_eq!(codes, ["backend::declined_construct"]);
}

#[test]
fn a_registered_backend_refuses_a_quill_declaring_a_type_it_renders_nothing_for() {
    let (engine, _) = setup();
    let field = "    fields:\n      rows:\n        type: array\n        items:\n          \
                 type: object\n          properties:\n            refs: { type: bibliography }\n";
    let quill = common::quill_from_files(&[("Quill.yaml", &format!("{QUILL}{field}"))]);
    let err = engine
        .render(
            &quill,
            &parse(&quill, "Bonjour"),
            today(),
            &RenderOptions::default(),
        )
        .expect_err("the backend cites nothing");
    let refusal = &err.diagnostics()[0];
    assert_eq!(refusal.code.as_deref(), Some("quill::field_unsupported"));
    assert_eq!(refusal.args["field"], "rows[].refs");
    assert_eq!(refusal.args["type"], "bibliography");
}
