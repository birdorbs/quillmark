//! Tectonic as the TeX engine of `quillmark-latex`.
//!
//! Tectonic is XeTeX built to a WASI module, which one build of runs
//! everywhere: under Wasmtime on a host with a filesystem, `TectonicEngine`,
//! and in a browser worker under a WASI shim, which `web/tectonic.js` holds.
//! Neither the module nor the TeX files it reads are part of this crate.

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::TectonicEngine;

#[cfg(target_arch = "wasm32")]
mod web;
