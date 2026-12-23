use crate::errors::Result;
use crate::report::Report;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub fn write_stdout(bytes: &[u8]) -> Result<()> {
    io::stdout().write_all(bytes)?;
    Ok(())
}

pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(())
}

/// The `--json` report, the one thing on stdout.
pub fn print_report(report: &Report) {
    println!(
        "{}",
        serde_json::to_string_pretty(report).expect("a report serializes")
    );
}

/// `path` with `-{page}` appended to its file stem: `out.svg` at page 2 is
/// `out-2.svg`. A path with no stem keeps the number as its whole name.
pub fn page_output_path(path: &Path, page: usize) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
    let mut name = match stem {
        Some(stem) if !stem.is_empty() => format!("{stem}-{page}"),
        _ => page.to_string(),
    };
    if let Some(ext) = path.extension() {
        name.push('.');
        name.push_str(&ext.to_string_lossy());
    }
    path.with_file_name(name)
}

/// The files beside `path` that read as pages of a render of `pages` and are
/// not: the unnumbered `path` beside numbered pages, and the numbered run above
/// `pages`, up to the first number that is not a file. An earlier render to
/// `path` left them, or they are someone's own.
pub fn other_pages(path: &Path, pages: usize) -> Vec<PathBuf> {
    let unnumbered = (pages > 1).then(|| path.to_path_buf());
    let above = if pages > 1 { pages + 1 } else { 1 };
    unnumbered
        .into_iter()
        .filter(|p| p.is_file())
        .chain(
            (above..)
                .map(|page| page_output_path(path, page))
                .take_while(|p| p.is_file()),
        )
        .collect()
}
