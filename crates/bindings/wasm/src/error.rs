use crate::types::Diagnostic as WasmDiagnostic;
use quillmark_core::error::{Diagnostic, ParseError, RenderError, Severity};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// Every error crossing to JS as one shape: a non-empty list of diagnostics,
/// surfaced as the thrown `Error`'s `.diagnostics` property.
#[derive(Debug, Clone)]
pub struct WasmError {
    pub diagnostics: Vec<Diagnostic>,
}

impl WasmError {
    /// The primary diagnostic's message, or a `"… N error(s)"` aggregate.
    pub fn message(&self) -> String {
        match self.diagnostics.as_slice() {
            [] => "Unknown error".to_string(),
            diags => RenderError::summary_message(diags),
        }
    }

    /// A real JS `Error` whose `.diagnostics` array uses the same diagnostic
    /// shape as `RenderResult.warnings`.
    pub fn to_js_value(&self) -> JsValue {
        let err = js_sys::Error::new(&self.message());
        let wasm_diags: Vec<WasmDiagnostic> =
            self.diagnostics.iter().cloned().map(Into::into).collect();
        if let Ok(data) = to_js(&wasm_diags) {
            let _ = js_sys::Reflect::set(&err, &JsValue::from_str("diagnostics"), &data);
        }
        err.into()
    }
}

/// `value` as plain objects and arrays, an integer a JS number cannot hold
/// exactly as a `bigint`.
pub fn to_js<T: Serialize + ?Sized>(value: &T) -> Result<JsValue, serde_wasm_bindgen::Error> {
    let serializer = serde_wasm_bindgen::Serializer::new()
        .serialize_maps_as_objects(true)
        .serialize_missing_as_null(true);
    value.serialize(&serializer).or_else(|_| {
        // The serializer refuses such an integer, or makes a `bigint` of every
        // one.
        value
            .serialize(&serializer.serialize_large_number_types_as_bigints(true))
            .map(narrow_bigints)
    })
}

/// `value` with each `bigint` a number holds exactly made that number.
fn narrow_bigints(value: JsValue) -> JsValue {
    const MAX_SAFE: i64 = (1 << 53) - 1;
    if value.is_bigint() {
        return match i64::try_from(value) {
            Ok(n) if (-MAX_SAFE..=MAX_SAFE).contains(&n) => JsValue::from_f64(n as f64),
            Ok(n) => n.into(),
            Err(value) => value,
        };
    }
    if let Some(items) = value.dyn_ref::<js_sys::Array>() {
        for i in 0..items.length() {
            items.set(i, narrow_bigints(items.get(i)));
        }
    } else if let Some(object) = value.dyn_ref::<js_sys::Object>() {
        for entry in js_sys::Object::entries(object) {
            let entry: js_sys::Array = entry.unchecked_into();
            let _ = js_sys::Reflect::set(object, &entry.get(0), &narrow_bigints(entry.get(1)));
        }
    }
    value
}

/// The JS `Error` for anything that converts to a [`WasmError`].
pub fn js_err(error: impl Into<WasmError>) -> JsValue {
    error.into().to_js_value()
}

impl From<ParseError> for WasmError {
    fn from(error: ParseError) -> Self {
        WasmError {
            diagnostics: vec![error.to_diagnostic()],
        }
    }
}

impl From<RenderError> for WasmError {
    fn from(error: RenderError) -> Self {
        WasmError {
            diagnostics: error.into_diagnostics(),
        }
    }
}

impl From<Vec<Diagnostic>> for WasmError {
    fn from(diagnostics: Vec<Diagnostic>) -> Self {
        WasmError { diagnostics }
    }
}

impl From<String> for WasmError {
    fn from(message: String) -> Self {
        WasmError {
            diagnostics: vec![Diagnostic::new(Severity::Error, message)],
        }
    }
}

impl From<&str> for WasmError {
    fn from(message: &str) -> Self {
        WasmError::from(message.to_string())
    }
}
