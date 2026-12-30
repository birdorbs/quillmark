//! A backend of another crate, registered on an engine: it answers through the
//! same verbs as a built-in one, with formats and files of its own.

use quillmark::{
    Artifact, CalendarDate, Document, Engine, OutputFormat, Quill, RenderError, RenderOptions,
    RenderResult,
};
use quillmark_core::backend::{Backend, CompileInput, Compiled, Compiler, Declared, Refusal};
use quillmark_core::quill::{BlockConstruct, FieldType};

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
  document:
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
    fn refuses(&self, declared: Declared<'_>) -> Option<Refusal> {
        let why = match declared {
            Declared::Body => return None,
            Declared::Title => "writes no headings",
            Declared::Bibliography => "lists no works",
            Declared::CardKinds => return None,
            Declared::Field(field) => match &field.r#type {
                FieldType::Image => "writes no pictures",
                FieldType::Object => "writes no records",
                FieldType::Array
                | FieldType::Number
                | FieldType::Integer
                | FieldType::Boolean
                | FieldType::Date
                | FieldType::DateTime
                | FieldType::RichText { .. }
                | FieldType::Text { .. }
                | FieldType::Enum { .. }
                | FieldType::Matrix { .. } => return None,
            },
        };
        Some(Refusal {
            why,
            hint: "Render the quill with the typst backend.",
        })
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
        let body = input.plate.document.body.as_ref();
        let text = body.map_or("", |body| body.content.text.as_str());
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
    let source = format!("~~~yaml\n$quill: page\n~~~\n\n{body}\n");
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
fn a_backend_no_engine_registers_is_refused_when_it_is_asked_for() {
    let (_, quill) = setup();
    let err = Engine::new()
        .supported_formats(&quill)
        .expect_err("an unregistered backend does not resolve");
    assert_eq!(
        err.diagnostics()[0].code.as_deref(),
        Some("engine::backend_not_found")
    );
}

/// A quill of a backend core does not name loads whatever it declares, and a
/// session refuses all of it at once: slots on every card, and a refused
/// container in place of what it holds.
#[test]
fn a_registered_backend_refuses_a_declaration_when_a_session_opens() {
    let (engine, _) = setup();
    let yaml = format!(
        "{QUILL}    title: {{}}
    fields:
      kin:
        type: object
        properties:
          photo: {{ type: image }}
      logos: {{ type: array, items: {{ type: image }} }}
  note:
    title: {{}}
    fields:
      icon: {{ type: image }}
"
    );
    let quill = common::quill_from_files(&[("Quill.yaml", &yaml)]);
    let err = engine
        .open(&quill, &parse(&quill, "Bonjour"), today())
        .err()
        .expect("refused");
    let refused: Vec<_> = err
        .diagnostics()
        .iter()
        .map(|d| {
            let arg = |key: &str| d.args.get(key).and_then(|v| v.as_str()).unwrap_or("");
            (d.code.as_deref().unwrap(), arg("field"), arg("type"))
        })
        .collect();
    assert_eq!(
        refused,
        [
            ("quill::title_unsupported", "", ""),
            ("quill::title_unsupported", "", ""),
            ("quill::field_unsupported", "kin", "object"),
            ("quill::field_unsupported", "logos[]", "image"),
            ("quill::field_unsupported", "icon", "image"),
        ]
    );
}
