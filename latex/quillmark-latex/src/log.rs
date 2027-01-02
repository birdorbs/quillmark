//! What a TeX engine's log says, as diagnostics.

use quillmark_core::error::{Diagnostic, Location, RenderError, Severity};

use crate::engine::{MAIN, TexFailure};

/// The refusal of a job that did not typeset. `plate` is the file the quill
/// holds what the engine read as [`MAIN`] in.
pub(crate) fn failure(failure: TexFailure, plate: &str) -> RenderError {
    let log = match failure {
        TexFailure::Engine { message } => return RenderError::coded("latex::engine", message),
        TexFailure::Document { log } => log,
    };
    let mut diags: Vec<Diagnostic> = log.lines().filter_map(|l| error(l, plate)).collect();
    if diags.is_empty() {
        let tail: Vec<&str> = log.lines().rev().take(5).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        diags.push(compile(format!("LaTeX did not finish: {}", tail.join(" "))));
    }
    RenderError::new(diags)
}

fn compile(message: String) -> Diagnostic {
    Diagnostic::new(Severity::Error, message).with_code("latex::compile".to_string())
}

/// `error: main.tex:12: Undefined control sequence`, after the engine's name.
fn error(line: &str, plate: &str) -> Option<Diagnostic> {
    let rest = line.split_once("error: ")?.1;
    let mut parts = rest.splitn(3, ':');
    if let (Some(file), Some(at), Some(message)) = (parts.next(), parts.next(), parts.next())
        && let Ok(at) = at.parse()
    {
        let message = message.trim();
        return Some(match file.trim_start_matches("./") {
            MAIN => compile(message.to_string()).with_location(Location {
                file: plate.to_string(),
                line: at,
                column: 1,
            }),
            file => compile(format!("{file}:{at}: {message}")),
        });
    }
    None
}

/// One warning naming each character the fonts did not have.
pub(crate) fn missing_glyphs(log: &str) -> Option<Diagnostic> {
    let mut missing: Vec<&str> = log
        .lines()
        .filter_map(|l| {
            l.split_once("Missing character: There is no ")?
                .1
                .split(' ')
                .next()
        })
        .collect();
    // TeX wraps its log by the byte, which can cut a character in two.
    missing.retain(|c| !c.contains('\u{FFFD}'));
    missing.sort_unstable();
    missing.dedup();
    (!missing.is_empty()).then(|| {
        Diagnostic::new(
            Severity::Warning,
            format!("the plate's fonts lack: {}", missing.join(" ")),
        )
        .with_code("latex::missing_glyph".to_string())
        .with_hint("Set the plate in a font that has them.".to_string())
    })
}
