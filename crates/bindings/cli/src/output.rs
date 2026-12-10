use crate::errors::Result;
use quillmark::Report;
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

/// Removes the pages an earlier render to `path` wrote and a render of `pages`
/// did not: the unnumbered `path` beside numbered pages, and the numbered run
/// above `pages`, up to the first number that is not a file.
pub fn remove_stale_pages(path: &Path, pages: usize) -> Result<()> {
    if pages > 1 {
        remove_file(path)?;
    }
    let mut page = if pages > 1 { pages + 1 } else { 1 };
    while remove_file(&page_output_path(path, page))? {
        page += 1;
    }
    Ok(())
}

fn remove_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {
            fs::remove_file(path)?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
