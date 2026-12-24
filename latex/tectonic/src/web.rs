//! The backend's build for a worker. `@quillmark/wasm` publishes no crate, so
//! this binds the parts of a session the page's `LatexEngine` reads.

use js_sys::{Array, Function, Reflect, Uint8Array};
use quillmark::{Document, Engine, OutputFormat, Quill, RenderOptions};
use quillmark_core::attachment::Attachments;
use quillmark_core::error::{Diagnostic, RenderError, Severity};
use quillmark_core::quill::FileTreeNode;
use quillmark_core::session::LiveSession;
use quillmark_latex::{LatexBackend, TexEngine, TexFailure, TexJob, TexOutput};
use serde_json::{Value, json};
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

/// A failure as the JSON of its diagnostics, which is what the page rethrows.
fn thrown(diagnostics: &[Diagnostic]) -> JsValue {
    json!(diagnostics).to_string().into()
}

fn refused(error: RenderError) -> JsValue {
    thrown(error.diagnostics())
}

fn said(message: impl ToString) -> JsValue {
    thrown(&[Diagnostic::new(Severity::Error, message.to_string())])
}

/// `map`'s entries, a `Map<string, Uint8Array>`.
fn files(map: &js_sys::Map) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    map.for_each(&mut |bytes, path| {
        out.push((
            path.as_string().unwrap_or_default(),
            Uint8Array::new(&bytes).to_vec(),
        ));
    });
    out
}

fn stored(json: &str) -> Result<Document, JsValue> {
    Ok(Document::from_stored(json).map_err(said)?.document)
}

/// A quill and one document of it.
#[wasm_bindgen]
pub struct Session {
    inner: LiveSession,
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn open(
        typeset: Function,
        quill: &js_sys::Map,
        document: &str,
        today: &str,
        attachments: &js_sys::Map,
    ) -> Result<Session, JsValue> {
        let mut tree = FileTreeNode::Directory {
            files: Default::default(),
        };
        for (path, contents) in files(quill) {
            tree.insert(&path, FileTreeNode::File { contents })
                .map_err(said)?;
        }
        let quill = Quill::from_tree(tree).map_err(|d| thrown(&d))?;
        let mut held = Attachments::new();
        for (key, bytes) in files(attachments) {
            held.insert(key, bytes)
                .map_err(|e| thrown(&[e.to_diagnostic()]))?;
        }
        let mut engine = Engine::new();
        engine.register_backend(Box::new(LatexBackend::new(WorkerEngine(typeset))));
        let today = today.parse().map_err(|_| said("today is not YYYY-MM-DD"))?;
        let inner = engine
            .open_with(&quill, &stored(document)?, today, held)
            .map_err(refused)?;
        Ok(Session { inner })
    }

    /// The indices of the pages to repaint.
    pub fn update(&mut self, document: &str) -> Result<Vec<usize>, JsValue> {
        let change = self.inner.update(&stored(document)?).map_err(refused)?;
        Ok(change.dirty_pages)
    }

    /// `{ warnings, pages: [{ widthPt, heightPt }] }` as JSON.
    pub fn snapshot(&self) -> String {
        let pages: Vec<Value> = (0..self.inner.page_count())
            .filter_map(|page| self.inner.page_size_pt(page))
            .map(|(width, height)| json!({ "widthPt": width, "heightPt": height }))
            .collect();
        json!({ "warnings": self.inner.warnings(), "pages": pages }).to_string()
    }

    /// `[width, height, rgba]`.
    pub fn paint(&self, page: usize, scale: f32) -> Result<Array, JsValue> {
        let raster = self.inner.render_rgba(page, scale).map_err(refused)?;
        let (width, height, rgba) = raster.ok_or_else(|| said("no such page"))?;
        let rgba = js_sys::Uint8ClampedArray::from(&rgba[..]);
        Ok(Array::of3(&width.into(), &height.into(), &rgba.into()))
    }

    /// One `Uint8Array` per file.
    pub fn render(&self, format: &str) -> Result<Vec<Uint8Array>, JsValue> {
        let format: OutputFormat = format.parse().map_err(|_| said("unknown format"))?;
        let options = RenderOptions::default().with_output_format(format);
        let result = self.inner.render(&options).map_err(refused)?;
        Ok(result
            .artifacts
            .iter()
            .map(|a| Uint8Array::from(&a.bytes[..]))
            .collect())
    }
}
