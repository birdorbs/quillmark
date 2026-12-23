use crate::commands::render::{dir_of, read_attachments};
use crate::commands::{Refused, load_quill, render_date};
use crate::errors::{CliError, Result};
use crate::output::print_report;
use crate::report::{Checked, CheckedRegions, Report};
use clap::Parser;
use quillmark::{
    Attachments, Diagnostic, Document, Engine, Quill, RenderOptions, Severity,
    plate_addr_to_doc_path,
};
use quillmark_core::{error::DOCUMENT_FILE, region::FieldCoverage};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Parser)]
pub struct CheckArgs {
    /// Path to quill directory or .quill bundle
    #[arg(value_name = "QUILL_PATH")]
    quill: PathBuf,

    /// Markdown documents to check against the quill; without one, the quill
    /// itself is checked
    #[arg(value_name = "MARKDOWN_FILE")]
    markdown_files: Vec<PathBuf>,

    /// Exit 1 on any warning, not only on an error
    #[arg(long)]
    strict: bool,

    /// Render each document and report the filled fields no click on the page
    /// reaches, and those only an enclosing field's region reaches
    #[arg(long)]
    regions: bool,

    /// Print one JSON report on stdout and nothing else
    #[arg(long)]
    json: bool,

    #[command(flatten)]
    gone: Refused,
}

pub fn execute(args: CheckArgs) -> Result<()> {
    args.gone.refuse()?;
    if args.regions && args.markdown_files.is_empty() {
        return Err(CliError::InvalidArgument(
            "--regions checks documents: name one".to_string(),
        ));
    }
    let quill = load_quill(&args.quill)?;
    if args.markdown_files.is_empty() {
        return check_quill(&args, &quill);
    }

    let (mut errors, mut warnings) = (0, 0);
    let mut checked: Vec<Checked> = Vec::new();
    for path in &args.markdown_files {
        let (mut diagnostics, document) = check_document(&quill, path);
        let mut regions = None;
        let clean = !diagnostics.iter().any(|d| d.severity == Severity::Error);
        if let (true, true, Some(document)) = (args.regions, clean, document) {
            let keys = quill.references(&document);
            let images = read_attachments(&dir_of(path), &keys, &mut Vec::new())?;
            match coverage(&quill, &document, images) {
                Ok((coverage, rendered)) => {
                    let found = CheckedRegions::of(&coverage);
                    if !args.json {
                        print_regions(path, &found);
                    }
                    regions = Some(found);
                    let fresh: Vec<Diagnostic> = rendered
                        .into_iter()
                        .filter(|w| {
                            !diagnostics
                                .iter()
                                .any(|d| d.code == w.code && d.message == w.message)
                        })
                        .collect();
                    diagnostics.extend(fresh);
                }
                Err(failure) => diagnostics.extend(failure),
            }
        }
        for diag in &diagnostics {
            match diag.severity {
                Severity::Error => errors += 1,
                Severity::Warning => warnings += 1,
            }
        }
        if !args.json && !diagnostics.is_empty() {
            eprintln!("{}", path.display());
            for diag in &diagnostics {
                eprintln!("{}", diag.fmt_pretty());
            }
        }
        let ok = !diagnostics
            .iter()
            .any(|d| args.strict || d.severity == Severity::Error);
        checked
            .push(Checked::new(path.display().to_string(), ok, &diagnostics).with_regions(regions));
    }

    let documents = args.markdown_files.len();
    let ok = checked.iter().all(|c| c.ok);
    if args.json {
        print_report(&Report::of_checked(checked));
        return if ok { Ok(()) } else { Err(CliError::Reported) };
    }
    let count = |n: usize, noun: &str| format!("{n} {noun}{}", if n == 1 { "" } else { "s" });
    let counts = format!(
        "{}, {} in {}",
        count(errors, "error"),
        count(warnings, "warning"),
        count(documents, "document")
    );
    if ok {
        println!("Check passed: {counts}");
        Ok(())
    } else {
        eprintln!("\nCheck failed: {counts}");
        Err(CliError::Reported)
    }
}

/// The quill alone, judged by [`Engine::check`].
fn check_quill(args: &CheckArgs, quill: &Quill) -> Result<()> {
    let check = Engine::new().check(quill, render_date(None));
    let ok = check.passes(args.strict);
    if args.json {
        print_report(&Report::of_checked(vec![
            Checked::new(args.quill.display().to_string(), ok, &check.diagnostics)
                .with_covered(check.covered),
        ]));
    } else {
        let label = args.quill.display();
        if ok {
            println!("pass  {label} ({})", check.covered.join(", "));
        } else {
            eprintln!("FAIL  {label}");
        }
        for diag in &check.diagnostics {
            eprintln!("{}", diag.fmt_pretty());
        }
    }
    if ok { Ok(()) } else { Err(CliError::Reported) }
}

/// Every diagnostic one document draws against `quill`: the bound parse's
/// warnings, then `Quill::validate`'s, beside the parsed document. A document
/// that does not read or parse draws only that failure, there being no
/// document to validate. A location in the document names `path`.
fn check_document(quill: &Quill, path: &Path) -> (Vec<Diagnostic>, Option<Document>) {
    let markdown = match fs::read_to_string(path) {
        Ok(markdown) => markdown,
        Err(e) => {
            return (
                vec![
                    Diagnostic::new(
                        Severity::Error,
                        format!("the document could not be read: {e}"),
                    )
                    .with_code("check::unreadable_document".to_string()),
                ],
                None,
            );
        }
    };
    let (mut diagnostics, document) = match quill.parse(&markdown) {
        Ok(parsed) => {
            let mut diagnostics = parsed.warnings;
            diagnostics.extend(quill.validate(&parsed.document));
            (diagnostics, Some(parsed.document))
        }
        Err(e) => (e.to_diagnostics(), None),
    };
    let file = path.display().to_string();
    for loc in diagnostics.iter_mut().filter_map(|d| d.location.as_mut()) {
        if loc.file == DOCUMENT_FILE {
            loc.file = file.clone();
        }
    }
    (diagnostics, document)
}

/// `document`'s coverage over the regions a render with `images` reports, with each
/// address spelled as a `DocPath`, beside the render's warnings. The render's
/// failure is the document's.
fn coverage(
    quill: &Quill,
    document: &Document,
    images: Attachments,
) -> std::result::Result<(Vec<FieldCoverage>, Vec<Diagnostic>), Vec<Diagnostic>> {
    let today = super::render_date(None);
    let options = RenderOptions::default().with_regions(true);
    let rendered = Engine::new()
        .render_with(quill, document, today, images, &options)
        .map_err(|e| e.into_diagnostics())?;
    let data = quill
        .compile_checked(document, today)
        .map_err(|e| e.into_diagnostics())?;
    let card_kinds: Vec<Option<&str>> = document.cards().iter().map(|card| card.kind()).collect();
    let doc_path =
        |addr: String| plate_addr_to_doc_path(&addr, &card_kinds).map_or(addr, |p| p.to_string());
    let coverage = quillmark_core::region::coverage(quill.config(), &data, &rendered.regions)
        .into_iter()
        .map(|c| FieldCoverage {
            field: doc_path(c.field),
            covered_by: c.covered_by.map(doc_path),
        })
        .collect();
    Ok((coverage, rendered.warnings))
}

/// The filled fields no click reaches, then those an enclosing field's region
/// reaches, under the document's path. A report: neither moves the exit code,
/// since a quill may leave a field unprinted on purpose.
fn print_regions(path: &Path, regions: &CheckedRegions) {
    println!(
        "{}: {} unreachable, {} coarse",
        path.display(),
        regions.unreachable.len(),
        regions.coarse.len()
    );
    for field in &regions.unreachable {
        println!("  unreachable  {field}");
    }
    for c in &regions.coarse {
        println!("  coarse       {} ← {}", c.field, c.covered_by);
    }
}
