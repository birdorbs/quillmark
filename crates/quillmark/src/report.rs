//! The one JSON object a command prints under `--json`, in every shell: the
//! native CLI serializes it, and `quillmark` on npm prints the same shape.
//!
//! A reader ignores a key it does not know: a release may add one. Removing or
//! renaming a key is a break.

use quillmark_core::{
    error::{Diagnostic, Severity},
    region::FieldCoverage,
};
use serde::Serialize;
use std::collections::BTreeMap;

/// What a command did: whether it succeeded, the files it wrote, every
/// diagnostic it drew, and what to run next where there is a next step.
#[derive(Debug, Clone, Default, Serialize)]
#[non_exhaustive]
pub struct Report {
    pub ok: bool,
    pub files: Vec<String>,
    /// Every diagnostic the command drew, those under [`checked`](Self::checked)
    /// included.
    pub diagnostics: Vec<ReportDiagnostic>,
    /// What `check` judged, one entry per document, or one for the quill
    /// alone. Absent from any other command.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checked: Vec<Checked>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl Report {
    pub fn new<'a>(ok: bool, diagnostics: impl IntoIterator<Item = &'a Diagnostic>) -> Self {
        Self {
            ok,
            diagnostics: diagnostics.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    pub fn with_files(mut self, files: Vec<String>) -> Self {
        self.files = files;
        self
    }

    /// The report of a `check`: `ok` where every entry is, and each entry's
    /// diagnostics in order.
    pub fn of_checked(checked: Vec<Checked>) -> Self {
        Self {
            ok: checked.iter().all(|c| c.ok),
            diagnostics: checked
                .iter()
                .flat_map(|c| c.diagnostics.iter().cloned())
                .collect(),
            checked,
            ..Self::default()
        }
    }
}

/// The verdict on one document, or on the quill alone.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct Checked {
    /// The document's path, or the quill.
    pub what: String,
    pub ok: bool,
    /// Of `empty`, `blank` and `example`, those a quill rendered; empty for a
    /// document.
    pub covered: Vec<&'static str>,
    pub diagnostics: Vec<ReportDiagnostic>,
    /// Under `--regions`, for a document that rendered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regions: Option<CheckedRegions>,
}

impl Checked {
    pub fn new<'a>(
        what: String,
        ok: bool,
        diagnostics: impl IntoIterator<Item = &'a Diagnostic>,
    ) -> Self {
        Self {
            what,
            ok,
            covered: Vec::new(),
            diagnostics: diagnostics.into_iter().map(Into::into).collect(),
            regions: None,
        }
    }

    pub fn with_covered(mut self, covered: Vec<&'static str>) -> Self {
        self.covered = covered;
        self
    }

    pub fn with_regions(mut self, regions: Option<CheckedRegions>) -> Self {
        self.regions = regions;
        self
    }
}

/// The filled fields a click on the page does not reach by their own region.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct CheckedRegions {
    /// The fields no click reaches.
    pub unreachable: Vec<String>,
    /// The fields only an enclosing field's region reaches.
    pub coarse: Vec<CoarseField>,
}

/// A field, and the enclosing field whose region a click on it lands in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct CoarseField {
    pub field: String,
    pub covered_by: String,
}

impl CheckedRegions {
    pub fn of(coverage: &[FieldCoverage]) -> Self {
        let mut out = Self::default();
        for c in coverage {
            match &c.covered_by {
                None => out.unreachable.push(c.field.clone()),
                Some(by) if *by != c.field => out.coarse.push(CoarseField {
                    field: c.field.clone(),
                    covered_by: by.clone(),
                }),
                Some(_) => {}
            }
        }
        out
    }
}

/// A [`Diagnostic`] flattened for a reader that is not a Quillmark binding:
/// its location's file, line and column are fields of their own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[non_exhaustive]
pub struct ReportDiagnostic {
    pub severity: Severity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub message: String,
    /// The field, card or body at fault, as [`Diagnostic::path`] spells it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The facts the message interpolates, as [`Diagnostic::args`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, serde_json::Value>,
}

impl From<&Diagnostic> for ReportDiagnostic {
    fn from(d: &Diagnostic) -> Self {
        Self {
            severity: d.severity,
            code: d.code.clone(),
            message: d.message.clone(),
            path: d.path.clone(),
            file: d.location.as_ref().map(|l| l.file.clone()),
            line: d.location.as_ref().map(|l| l.line),
            column: d.location.as_ref().map(|l| l.column),
            hint: d.hint.clone(),
            args: d.args.clone(),
        }
    }
}
