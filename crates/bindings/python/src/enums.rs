use pyo3::prelude::*;
use quillmark_core::{error::Severity, types::OutputFormat};

macro_rules! py_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident / $py_name:literal {
            $($variant:ident),* $(,)?
        }
    ) => {
        #[pyclass(name = $py_name, eq, eq_int, hash, frozen, from_py_object)]
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        $(#[$meta])*
        $vis enum $name {
            $($variant),*
        }

        #[pymethods]
        impl $name {
            fn __repr__(&self) -> String {
                format!("<{}.{}>", $py_name, self.name())
            }

            #[getter]
            fn name(&self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant)),*
                }
            }

            #[staticmethod]
            fn all() -> Vec<Self> {
                vec![$(Self::$variant),*]
            }
        }
    };
}

py_enum! {
    /// A format to render to.
    pub enum PyOutputFormat / "OutputFormat" {
        PDF,
        SVG,
        PNG,
        DOCX,
    }
}

py_enum! {
    /// How serious a diagnostic is.
    pub enum PySeverity / "Severity" {
        ERROR,
        WARNING,
    }
}

impl From<PyOutputFormat> for OutputFormat {
    fn from(val: PyOutputFormat) -> Self {
        match val {
            PyOutputFormat::PDF => OutputFormat::PDF,
            PyOutputFormat::SVG => OutputFormat::SVG,
            PyOutputFormat::PNG => OutputFormat::PNG,
            PyOutputFormat::DOCX => OutputFormat::DOCX,
        }
    }
}

impl From<OutputFormat> for PyOutputFormat {
    fn from(val: OutputFormat) -> Self {
        match val {
            OutputFormat::PDF => PyOutputFormat::PDF,
            OutputFormat::SVG => PyOutputFormat::SVG,
            OutputFormat::PNG => PyOutputFormat::PNG,
            OutputFormat::DOCX => PyOutputFormat::DOCX,
            other => unreachable!("no backend this package registers renders to {other}"),
        }
    }
}

impl From<Severity> for PySeverity {
    fn from(val: Severity) -> Self {
        match val {
            Severity::Warning => PySeverity::WARNING,
            Severity::Error => PySeverity::ERROR,
        }
    }
}
