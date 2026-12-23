use crate::commands::{Refused, load_quill, read_fonts, render_date};
use crate::errors::{CliError, Result};
use crate::output::{other_pages, page_output_path, print_report, write_file, write_stdout};
use crate::report::Report;
use clap::Parser;
use quillmark::{
    Attachments, CalendarDate, Diagnostic, Document, Engine, OutputFormat, RenderError,
    RenderOptions, Severity,
};
use std::path::{Path, PathBuf};

#[derive(Parser)]
pub struct RenderArgs {
    /// Path to quill directory or .quill bundle
    #[arg(value_name = "QUILL_PATH")]
    quill: PathBuf,

    /// Path to a Markdown document (default: the quill's example, else its
    /// blank form)
    #[arg(value_name = "MARKDOWN_FILE")]
    markdown_file: Option<PathBuf>,

    /// Output file; its extension picks the format, and `-` writes to stdout
    /// (default: beside the document, else `<quill>.<format>`)
    #[arg(short, long, value_name = "FILE")]
    output: Option<PathBuf>,

    /// Output format: pdf, svg, png, docx (default: the -o extension when it
    /// names one, else pdf)
    #[arg(short, long, value_name = "FORMAT")]
    format: Option<String>,

    /// Render the blank form rather than the example
    #[arg(long)]
    blank: bool,

    /// A font file (.ttf, .otf, .ttc, .otc) for the host font library; repeat
    /// for more
    #[arg(long = "font", value_name = "FONT_FILE")]
    fonts: Vec<PathBuf>,

    /// The render date a `today` date renders as (default: the local date)
    #[arg(long, value_name = "YYYY-MM-DD")]
    today: Option<CalendarDate>,

    /// The directory an image's src names a file in (default: the document's
    /// directory; the example and the blank form read none)
    #[arg(long, value_name = "DIR")]
    attachments: Option<PathBuf>,

    /// Pixels per inch for png output (default: 144); pdf, svg and docx ignore it
    #[arg(long, value_name = "PPI")]
    ppi: Option<f32>,

    /// The pdf and docx document title (default: the plate's own, else the
    /// quill's description); png and svg ignore it
    #[arg(long, value_name = "TITLE")]
    title: Option<String>,

    /// Print one JSON report on stdout and nothing else
    #[arg(long)]
    json: bool,

    #[command(flatten)]
    gone: Refused,
}

pub fn execute(args: RenderArgs) -> Result<()> {
    args.gone.refuse()?;
    let json = args.json;
    let stdout = args.output.as_deref() == Some(Path::new("-"));
    if stdout && json {
        return Err(CliError::InvalidArgument(
            "--json and -o - both write to stdout: drop one".to_string(),
        ));
    }
    if args.blank && args.markdown_file.is_some() {
        return Err(CliError::InvalidArgument(
            "--blank renders the blank form, and a document was named".to_string(),
        ));
    }
    let output_format = resolve_format(
        args.format.as_deref(),
        args.output.as_deref().filter(|_| !stdout),
    )?;
    if let Some(out) = args.output.as_deref().filter(|_| !stdout)
        && out.is_dir()
    {
        return Err(CliError::InvalidArgument(format!(
            "-o names a file, and {} is a directory: give -o {}",
            out.display(),
            out.join(format!("<name>.{output_format}")).display()
        )));
    }

    let today = render_date(args.today);
    let quill = load_quill(&args.quill)?;
    let (document, mut said) = match args.markdown_file.as_deref() {
        Some(path) => read_document(&quill, path)?,
        None if !args.blank => match quill.example_document() {
            Some(example) => (example, Vec::new()),
            None => (quill.seed_document(), Vec::new()),
        },
        None => (quill.seed_document(), Vec::new()),
    };

    let mut options = RenderOptions::default().with_output_format(output_format);
    options.ppi = args.ppi;
    options.title = args.title;
    let engine = Engine::with_fonts(read_fonts(&args.fonts)?)?;
    let images = args
        .attachments
        .clone()
        .or_else(|| args.markdown_file.as_deref().map(dir_of));
    let mut read: Vec<PathBuf> = [&args.quill]
        .into_iter()
        .chain(&args.markdown_file)
        .chain(&args.fonts)
        .filter_map(|path| path.canonicalize().ok())
        .collect();
    let attachments = match &images {
        Some(dir) => read_attachments(dir, &quill.references(&document), &mut read)?,
        None => Attachments::new(),
    };
    let hinted = |d: Diagnostic| attachment_hint(d, images.as_deref());
    let result = match engine.render_with(&quill, &document, today, attachments, &options) {
        Ok(result) => result,
        Err(e) => {
            // Only a result carries `validate`'s warnings, and a failed render
            // may be failing on the input they name.
            let unclaimed = quill
                .validate(&document)
                .into_iter()
                .filter(|d| d.severity == Severity::Warning);
            said.extend(unclaimed);
            // A failed render carries the warnings raised before it, which
            // print with the others, ahead of its errors.
            let (errors, warnings): (Vec<_>, Vec<_>) = e
                .into_diagnostics()
                .into_iter()
                .partition(|d| d.severity == Severity::Error);
            said.extend(warnings);
            said.extend(errors);
            let said: Vec<_> = said
                .into_iter()
                .map(|d| crate::errors::with_adopt_hint(d, &args.quill))
                .map(hinted)
                .collect();
            if json {
                print_report(&Report::new(false, &said));
                return Err(CliError::Reported);
            }
            return Err(CliError::Render(RenderError::new(said)));
        }
    };
    said.extend(result.warnings);
    let said: Vec<_> = said.into_iter().map(hinted).collect();

    if result.artifacts.is_empty() {
        return Err(CliError::Render(RenderError::coded(
            "check::document_failed",
            "the render produced nothing",
        )));
    }

    if stdout {
        if result.artifacts.len() > 1 {
            return Err(CliError::InvalidArgument(format!(
                "{} renders {} pages, one file each, and -o - carries one; give -o a file to write the pages",
                output_format,
                result.artifacts.len()
            )));
        }
        crate::errors::print_warnings(&said);
        write_stdout(&result.artifacts[0].bytes)?;
        return Ok(());
    }
    let output_path = args.output.unwrap_or_else(|| {
        let default = match &args.markdown_file {
            Some(path) => path.with_extension(output_format.as_str()),
            None => PathBuf::from(format!("{}.{}", quill.name(), output_format)),
        };
        into_out(default, &args.quill)
    });
    let pages = result.artifacts.len();
    // Every page numbered, page one included: an unnumbered file beside
    // numbered ones reads as the whole document.
    let files: Vec<PathBuf> = match pages {
        1 => vec![output_path.clone()],
        _ => (1..=pages)
            .map(|page| page_output_path(&output_path, page))
            .collect(),
    };
    if let Some(path) = files
        .iter()
        .find(|path| path.canonicalize().is_ok_and(|path| read.contains(&path)))
    {
        return Err(CliError::InvalidArgument(format!(
            "the output {} is a file this render reads: name another with -o",
            path.display()
        )));
    }
    for (path, artifact) in files.iter().zip(&result.artifacts) {
        write_file(path, &artifact.bytes)?;
    }
    // A format that writes one file never numbers a page.
    let others = match output_format {
        OutputFormat::SVG | OutputFormat::PNG => other_pages(&output_path, pages),
        _ => Vec::new(),
    };

    let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    if json {
        print_report(&Report::new(true, &said).with_files(files));
    } else {
        crate::errors::print_warnings(&said);
        for file in files {
            println!("{file}");
        }
        if let [first, rest @ ..] = others.as_slice() {
            let to = rest.last().map(|last| format!(" to {}", last.display()));
            eprintln!(
                "note: this render did not write {}{}, beside its pages",
                first.display(),
                to.unwrap_or_default()
            );
        }
    }
    Ok(())
}

/// `default` moved into the quill's `out/` when it would land inside the quill,
/// so a render nobody pointed with `-o` is never part of the quill: `out` at
/// its root is reserved, and no load or pack reads it.
fn into_out(default: PathBuf, quill: &Path) -> PathBuf {
    if !quill.is_dir() {
        return default;
    }
    let Some(name) = default.file_name().map(PathBuf::from) else {
        return default;
    };
    let dir = match default.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let (Ok(quill), Ok(dir)) = (quill.canonicalize(), dir.canonicalize()) else {
        return default;
    };
    if !dir.starts_with(&quill) {
        return default;
    }
    let out = quill.join(quillmark_core::quill::OUT_DIR).join(name);
    let Ok(cwd) = std::env::current_dir().and_then(|d| d.canonicalize()) else {
        return out;
    };
    if let Ok(below) = out.strip_prefix(&cwd) {
        return below.to_path_buf();
    }
    match (cwd.strip_prefix(&quill), out.strip_prefix(&quill)) {
        (Ok(above), Ok(below)) => above
            .components()
            .map(|_| Path::new(".."))
            .collect::<PathBuf>()
            .join(below),
        _ => out,
    }
}

/// The directory a document's images are read from: its own.
pub fn dir_of(document: &Path) -> PathBuf {
    match document.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The bytes of each key in `keys`, every one a relative path in the key
/// grammar, that is a file inside `dir`. A key that resolves through a link
/// to a file outside `dir` is not read, nor is one naming no file, so the
/// render warns `image::missing` for it. Each file read joins `read`.
pub fn read_attachments(
    dir: &Path,
    keys: &[String],
    read: &mut Vec<PathBuf>,
) -> Result<Attachments> {
    let mut attachments = Attachments::new();
    let Ok(root) = dir.canonicalize() else {
        return Err(CliError::InvalidArgument(format!(
            "--attachments {} is not a directory",
            dir.display()
        )));
    };
    for key in keys {
        let Ok(path) = root.join(key).canonicalize() else {
            continue;
        };
        if path.starts_with(&root) && path.is_file() {
            let _ = attachments.insert(key.clone(), std::fs::read(&path)?);
            read.push(path);
        }
    }
    Ok(attachments)
}

/// `d` with the hint saying where the CLI looked, when it reports an image
/// the render was handed no bytes for.
fn attachment_hint(d: Diagnostic, dir: Option<&Path>) -> Diagnostic {
    if d.code.as_deref() != Some("image::missing") {
        return d;
    }
    let hint = match dir {
        Some(dir) => format!(
            "an image's src is read as the file at that relative path inside {}. \
             --attachments names another directory.",
            dir.display()
        ),
        None => "an image is read only beside a named document, or in the \
                 directory --attachments names."
            .to_string(),
    };
    d.with_hint(hint)
}

/// `path` parsed against `quill`, beside its parse warnings.
fn read_document(quill: &quillmark::Quill, path: &Path) -> Result<(Document, Vec<Diagnostic>)> {
    if !path.exists() {
        return Err(CliError::InvalidArgument(format!(
            "{} does not exist",
            path.display()
        )));
    }
    let markdown = std::fs::read_to_string(path)
        .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    let output = quill.parse(&markdown)?;
    Ok((output.document, output.warnings))
}

/// An `-o` extension that names a format is a second statement of it: it
/// supplies an omitted `-f` and must agree with a given one. Any other
/// extension needs `-f`, and the file is then written as given.
fn resolve_format(flag: Option<&str>, output: Option<&Path>) -> Result<OutputFormat> {
    let flag = flag
        .map(str::parse::<OutputFormat>)
        .transpose()
        .map_err(|e| CliError::InvalidArgument(e.to_string()))?;
    let named = output.and_then(|path| {
        let format = path.extension()?.to_str()?.parse::<OutputFormat>().ok()?;
        Some((format, path))
    });
    match (flag, named) {
        (Some(flag), Some((named, path))) if flag != named => {
            Err(CliError::InvalidArgument(format!(
                "-f {flag} disagrees with -o {}, which names {named}; \
                 drop -f to write {named}, or give -o a .{flag} extension",
                path.display()
            )))
        }
        (None, None) if let Some(path) = output => Err(CliError::InvalidArgument(format!(
            "-o {} names no format: give it a .pdf, .docx, .png or .svg extension, or pass -f",
            path.display()
        ))),
        (flag, named) => Ok(flag
            .or(named.map(|(format, _)| format))
            .unwrap_or(OutputFormat::PDF)),
    }
}
