//! The backend's build for `@quillmark/wasm`: that package's own `Quill`,
//! `Document`, `Engine` and `LiveSession`, over an engine that holds LaTeX.

use js_sys::{Array, Function, Reflect, Uint8Array};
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

/// An `Engine` whose one backend is `latex`, typesetting through `typeset`.
#[wasm_bindgen(js_name = latexEngine)]
pub fn latex_engine(typeset: Function) -> quillmark_wasm::Engine {
    let mut engine = quillmark::Engine::new();
    engine.register_backend(Box::new(LatexBackend::new(WorkerEngine(typeset))));
    engine.into()
}
