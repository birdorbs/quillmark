//! The seam between the backend and a TeX engine.

use std::collections::BTreeMap;

/// The file every job typesets.
pub const MAIN: &str = "main.tex";

/// One document to typeset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexJob {
    /// Every file of the document by its `/`-separated path, [`MAIN`] included.
    /// Class, package and font files are the engine's own.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The Unix time `\today` and the PDF's dates read.
    pub epoch: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexOutput {
    pub pdf: Vec<u8>,
    /// What the engine printed, which the backend reads for missing glyphs.
    pub log: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TexFailure {
    /// The document does not typeset. The log says why.
    Document { log: String },
    /// The engine itself failed: it did not start, ran out of time or memory,
    /// or lacks a file of its own.
    Engine { message: String },
}

/// A TeX engine that reads LaTeX and writes PDF, running as many passes as
/// references need.
///
/// The crate names no engine, so the licence of one reaches only the build
/// that supplies it.
pub trait TexEngine: Send + Sync + std::fmt::Debug {
    /// Synchronous, and a function of `job` alone: the same job gives the same
    /// pages.
    fn typeset(&self, job: &TexJob) -> Result<TexOutput, TexFailure>;
}
