use quillmark::RenderError;

/// [`print_cli_error`] renders full diagnostics for the render and parse
/// variants, a plain line for `Io` and `InvalidArgument`, and nothing for
/// `Reported`, whose diagnostics the command has already written.
#[derive(Debug)]
pub enum CliError {
    Io(std::io::Error),
    Render(RenderError),
    Parse(quillmark::ParseError),
    InvalidArgument(String),
    Reported,
}

impl From<std::io::Error> for CliError {
    fn from(err: std::io::Error) -> Self {
        CliError::Io(err)
    }
}

impl From<RenderError> for CliError {
    fn from(err: RenderError) -> Self {
        CliError::Render(err)
    }
}

impl From<quillmark::ParseError> for CliError {
    fn from(err: quillmark::ParseError) -> Self {
        CliError::Parse(err)
    }
}

impl From<quillmark::BoundParseError> for CliError {
    fn from(err: quillmark::BoundParseError) -> Self {
        use quillmark::BoundParseError as E;
        match err {
            E::Parse(e) => CliError::Parse(e),
            E::Mismatch(e) => CliError::Render(e),
            E::StaleBase(e) => CliError::InvalidArgument(e.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, CliError>;

impl CliError {
    /// `2` when the invocation is wrong, `1` when the thing it names is.
    pub fn exit_code(&self) -> i32 {
        match self {
            CliError::InvalidArgument(_) => 2,
            _ => 1,
        }
    }

    /// The error as the diagnostics a `--json` report carries.
    pub fn diagnostics(&self) -> Vec<quillmark::Diagnostic> {
        use quillmark::{Diagnostic, Severity};
        let plain = |code: &str, message: String| {
            vec![Diagnostic::new(Severity::Error, message).with_code(code.to_string())]
        };
        match self {
            CliError::Render(e) => e.diagnostics().to_vec(),
            CliError::Parse(e) => vec![e.to_diagnostic()],
            CliError::Io(e) => plain("cli::io", e.to_string()),
            CliError::InvalidArgument(msg) => plain("cli::usage", msg.clone()),
            CliError::Reported => Vec::new(),
        }
    }
}

pub fn print_cli_error(err: &CliError) {
    match err {
        CliError::Render(render_err) => {
            for diag in render_err.diagnostics() {
                eprintln!("{}", diag.fmt_pretty());
            }
        }
        CliError::Parse(parse_err) => {
            eprintln!("{}", parse_err.to_diagnostic().fmt_pretty());
        }
        CliError::Io(io_err) => {
            eprintln!("[ERROR] I/O error: {}", io_err);
        }
        CliError::InvalidArgument(msg) => {
            eprintln!("[ERROR] Invalid argument: {}", msg);
        }
        CliError::Reported => {}
    }
}

pub fn print_warnings(warnings: &[quillmark::Diagnostic]) {
    if warnings.is_empty() {
        return;
    }

    for warning in warnings {
        eprintln!("{}", warning.fmt_pretty());
    }
}

/// `diag` with a hint naming `npx quillmark adopt`, which vendors a
/// `@preview` package into the quill directory at `quill`. A `.quill` bundle
/// is not a directory adopt tops up, and keeps the engine's hint.
pub fn with_adopt_hint(
    mut diag: quillmark::Diagnostic,
    quill: &std::path::Path,
) -> quillmark::Diagnostic {
    let preview = diag
        .args
        .get("package")
        .and_then(|spec| spec.as_str())
        .is_some_and(|spec| spec.starts_with("@preview/"));
    if diag.code.as_deref() == Some("typst::package_not_found") && preview && quill.is_dir() {
        let at = match quill.to_str() {
            Some("." | "./") => String::new(),
            _ => format!(" {}", quill.display()),
        };
        diag.hint = Some(format!(
            "npx quillmark adopt{at} fetches the packages it imports"
        ));
    }
    diag
}
