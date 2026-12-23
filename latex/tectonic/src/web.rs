//! The backend for a browser worker, whose script holds the module.

use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use quillmark::{Engine, OutputFormat, Quill, RenderOptions};
use quillmark_core::error::{Diagnostic, RenderError};
use quillmark_core::quill::FileTreeNode;
use quillmark_core::session::LiveSession;
use quillmark_latex::{LatexBackend, TexEngine, TexFailure, TexJob, TexOutput};
use wasm_bindgen::prelude::*;

/// The worker's `typeset(files, epoch)`: `files` is `[path, bytes]` pairs, and
/// it answers `{ pdf, log }`, `{ log }` for a document that does not typeset,
/// or `{ message }` for an engine that failed.
#[derive(Debug)]
struct WorkerEngine(Function);

// SAFETY: a wasm32 module built without atomics has one thread.
#[cfg(not(target_feature = "atomics"))]
unsafe impl Send for WorkerEngine {}
#[cfg(not(target_feature = "atomics"))]
unsafe impl Sync for WorkerEngine {}

impl TexEngine for WorkerEngine {
    fn typeset(&self, job: &TexJob) -> Result<TexOutput, TexFailure> {
        let files: Array = job
            .files
            .iter()
            .map(|(name, bytes)| {
                Array::of2(&name.as_str().into(), &Uint8Array::from(&bytes[..]).into())
            })
            .collect();
        let engine = |message: String| TexFailure::Engine { message };
        let answer = self
            .0
            .call2(&JsValue::NULL, &files, &(job.epoch as f64).into())
            .map_err(|e| engine(format!("the worker's engine threw: {e:?}")))?;
        let read = |key: &str| Reflect::get(&answer, &key.into()).unwrap_or_default();
        if let Some(message) = read("message").as_string() {
            return Err(engine(message));
        }
        let log = read("log").as_string().unwrap_or_default();
        match read("pdf").dyn_into::<Uint8Array>() {
            Ok(pdf) => Ok(TexOutput {
                pdf: pdf.to_vec(),
                log,
            }),
            Err(_) => Err(TexFailure::Document { log }),
        }
    }
}

/// One quill, and the document last given to it.
#[wasm_bindgen]
pub struct Renderer {
    engine: Engine,
    quill: Quill,
    session: Option<LiveSession>,
}

/// A failure as the JSON of its diagnostics.
fn thrown(diagnostics: &[Diagnostic]) -> JsError {
    JsError::new(&serde_json::to_string(diagnostics).unwrap_or_default())
}

fn refused(error: RenderError) -> JsError {
    thrown(error.diagnostics())
}

#[wasm_bindgen]
impl Renderer {
    /// `files` holds the quill's files by path, each a `Uint8Array`.
    #[wasm_bindgen(constructor)]
    pub fn new(files: Object, typeset: Function) -> Result<Renderer, JsError> {
        let mut tree = FileTreeNode::Directory {
            files: Default::default(),
        };
        for entry in Object::entries(&files).iter() {
            let entry = Array::from(&entry);
            let path = entry.get(0).as_string().unwrap_or_default();
            let contents = Uint8Array::new(&entry.get(1)).to_vec();
            tree.insert(&path, FileTreeNode::File { contents })
                .map_err(|e| JsError::new(&e.to_string()))?;
        }
        let mut engine = Engine::new();
        engine.register_backend(Box::new(LatexBackend::new(WorkerEngine(typeset))));
        Ok(Renderer {
            engine,
            quill: Quill::from_tree(tree).map_err(|d| thrown(&d))?,
            session: None,
        })
    }

    /// Typeset `markdown`, answering the indices of the pages to repaint.
    pub fn update(&mut self, markdown: &str, today: &str) -> Result<Vec<usize>, JsError> {
        let doc = self
            .quill
            .parse(markdown)
            .map_err(|e| JsError::new(&e.to_string()))?
            .document;
        if let Some(session) = &mut self.session {
            return Ok(session.update(&doc).map_err(refused)?.dirty_pages);
        }
        let today = today
            .parse()
            .map_err(|_| JsError::new("today is not YYYY-MM-DD"))?;
        let session = self
            .engine
            .open(&self.quill, &doc, today)
            .map_err(refused)?;
        let pages = (0..session.page_count()).collect();
        self.session = Some(session);
        Ok(pages)
    }

    /// The session's warnings as JSON.
    pub fn warnings(&self) -> String {
        let warnings = self.session.as_ref().map(|s| s.warnings());
        serde_json::to_string(warnings.unwrap_or_default()).unwrap_or_default()
    }

    /// The document as `pdf`, one file, or `png`, one per page.
    pub fn render(&self, format: &str) -> Result<Vec<Uint8Array>, JsError> {
        let format: OutputFormat = format
            .parse()
            .map_err(|_| JsError::new("the format is neither pdf nor png"))?;
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| JsError::new("no document is typeset"))?;
        let result = session
            .render(&RenderOptions::default().with_output_format(format))
            .map_err(refused)?;
        Ok(result
            .artifacts
            .iter()
            .map(|a| Uint8Array::from(&a.bytes[..]))
            .collect())
    }
}
