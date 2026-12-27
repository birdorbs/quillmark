//! What checking a quill means, in one place: every shell that checks a quill
//! (the native CLI, `quillmark` on npm through WASM) calls [`Engine::check`].

use crate::Engine;
use quillmark_core::{
    document::Document,
    error::{Diagnostic, Severity},
    quill::{CalendarDate, Quill},
    types::RenderOptions,
};
use serde::Serialize;

/// A file at the quill's root that a quill author may take for its example.
const EXAMPLE_FILE: &str = "example.md";

/// The verdict on one quill: the canonical documents that rendered, and every
/// diagnostic the check drew, each once.
#[derive(Debug, Clone, Serialize)]
pub struct QuillCheck {
    /// Of `empty`, `blank` and `example`, those that rendered, in that order.
    pub covered: Vec<&'static str>,
    pub diagnostics: Vec<Diagnostic>,
}

impl QuillCheck {
    /// Whether the quill passes: no error, and under `strict` no warning.
    pub fn passes(&self, strict: bool) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| strict || d.severity == Severity::Error)
    }
}

fn said(severity: Severity, code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(severity, message.into()).with_code(code.to_string())
}

fn push_unique(out: &mut Vec<Diagnostic>, diagnostics: impl IntoIterator<Item = Diagnostic>) {
    for d in diagnostics {
        if !out.contains(&d) {
            out.push(d);
        }
    }
}

impl Engine {
    /// Check `quill` alone: its load warnings and backend files, an acroform
    /// quill's unknown `Form.yaml` keys (`acroform::unknown_key`) and fields no
    /// box binds (`acroform::field_without_box`), then each canonical document
    /// rendered in the backend's first format — the empty document, the blank
    /// form ([`Quill::seed_document`]) and the example where the quill declares
    /// one. Every diagnostic on the example is an
    /// error, a warning included: its values are the author's own.
    ///
    /// Codes it adds: `check::document_failed` for a canonical document that
    /// does not render or renders no bytes, `check::example_not_clean` heading
    /// the example's own diagnostics, and the warning
    /// `check::example_file_ignored` for a root `example.md`.
    pub fn check(&self, quill: &Quill, today: CalendarDate) -> QuillCheck {
        let mut out: Vec<Diagnostic> = quill.warnings().to_vec();
        if let Err(e) = backend_files(quill) {
            push_unique(&mut out, e.into_diagnostics());
        }
        #[cfg(feature = "acroform")]
        if quill.backend_id() == "acroform" {
            push_unique(&mut out, quillmark_acroform::unknown_keys(quill));
            push_unique(&mut out, quillmark_acroform::boxless_fields(quill));
        }
        if quill.files().get_file(EXAMPLE_FILE).is_some() {
            out.push(
                said(
                    Severity::Warning,
                    "check::example_file_ignored",
                    format!("the root `{EXAMPLE_FILE}` is an ordinary file the quill does not read"),
                )
                .with_hint(
                    "The example is `example:` on fields and `body.example` on kinds in Quill.yaml."
                        .to_string(),
                ),
            );
        }
        let mut check = QuillCheck {
            covered: Vec::new(),
            diagnostics: Vec::new(),
        };
        let options = RenderOptions::default();
        let mut render = |label: &'static str, doc: &Document, out: &mut Vec<Diagnostic>| match self
            .render(quill, doc, today, &options)
        {
            Ok(result) if result.artifacts.iter().all(|a| a.bytes.is_empty()) => {
                out.push(said(
                    Severity::Error,
                    "check::document_failed",
                    format!("the {label} document rendered nothing"),
                ));
                None
            }
            Ok(result) => {
                check.covered.push(label);
                Some(result.warnings)
            }
            Err(e) => {
                out.push(said(
                    Severity::Error,
                    "check::document_failed",
                    format!("the {label} document does not render"),
                ));
                push_unique(out, e.into_diagnostics());
                None
            }
        };
        for (label, doc) in [
            ("empty", quill.empty_document()),
            ("blank", quill.seed_document()),
        ] {
            if let Some(warnings) = render(label, &doc, &mut out) {
                push_unique(&mut out, warnings);
            }
        }
        if let Some(example) = quill.example_document() {
            let own = quill.validate(&example);
            let clean = !own.iter().any(|d| d.severity == Severity::Error);
            let rendered = if clean {
                render("example", &example, &mut out).unwrap_or_default()
            } else {
                Vec::new()
            };
            // A warning a canonical document raised too is the plate's.
            let fresh = rendered.into_iter().filter(|d| {
                !out.iter()
                    .any(|o| o.code == d.code && o.message == d.message)
            });
            let mut drawn: Vec<Diagnostic> = Vec::new();
            push_unique(
                &mut drawn,
                own.into_iter().chain(fresh).map(|mut d| {
                    d.severity = Severity::Error;
                    d
                }),
            );
            drawn.retain(|d| !out.contains(d));
            if !drawn.is_empty() {
                out.push(said(
                    Severity::Error,
                    "check::example_not_clean",
                    format!("the example document carries {} diagnostic(s)", drawn.len()),
                ));
                out.extend(drawn);
            }
        }
        let mut diagnostics = Vec::new();
        push_unique(&mut diagnostics, out);
        check.diagnostics = diagnostics;
        check
    }
}

/// The files a quill's backend reads before any document: a Typst quill's
/// plate, an acroform quill's `Form.yaml`.
#[allow(unused_variables)]
fn backend_files(quill: &Quill) -> Result<(), quillmark_core::error::RenderError> {
    match quill.backend_id() {
        #[cfg(feature = "typst")]
        "typst" => quillmark_typst::plate_file(quill).map(|_| ()),
        #[cfg(feature = "acroform")]
        "acroform" => quillmark_acroform::check_form(quill),
        _ => Ok(()),
    }
}
