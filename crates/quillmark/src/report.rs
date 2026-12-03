//! The one JSON object a command prints under `--json`, in every shell: the
//! native CLI serializes it, and `quillmark` on npm prints the same shape.

use quillmark_core::error::{Diagnostic, Severity};
use serde::Serialize;

/// What a command did: whether it succeeded, the files it wrote, every
/// diagnostic it drew, and what to run next where there is a next step.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub ok: bool,
    pub files: Vec<String>,
    pub diagnostics: Vec<ReportDiagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A [`Diagnostic`] flattened for a reader that is not a Quillmark binding:
/// its location's file, line and column are fields of their own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReportDiagnostic {
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl From<&Diagnostic> for ReportDiagnostic {
    fn from(d: &Diagnostic) -> Self {
        Self {
            severity: d.severity,
            code: d.code.clone(),
            message: d.message.clone(),
            file: d.location.as_ref().map(|l| l.file.clone()),
            line: d.location.as_ref().map(|l| l.line),
            col: d.location.as_ref().map(|l| l.column),
            hint: d.hint.clone(),
        }
    }
}
