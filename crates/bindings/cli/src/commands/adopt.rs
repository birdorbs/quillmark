use crate::commands::{lies_within, load_quill, render_date};
use crate::errors::{CliError, Result};
use crate::output::write_file;
use clap::Parser;
use quillmark::typst_adopt::{AdoptSources, adopt};
use quillmark::typst_workspace::PACKAGES_DIR;
use quillmark::{Diagnostic, Engine, Severity};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Parser)]
pub struct AdoptArgs {
    /// The project's main Typst file, as `typst compile` takes it
    #[arg(value_name = "MAIN_TYP")]
    main: PathBuf,

    /// The project root (default: the main file's directory)
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,

    /// Adopt a copy of the project in this new or empty directory, leaving the project as it is
    #[arg(short, long, value_name = "DIR")]
    output: Option<PathBuf>,

    /// The quill's name (default: the root directory's name in snake_case)
    #[arg(long)]
    name: Option<String>,

    /// A directory of packages in Typst's `namespace/name/version` layout, searched before Typst's data directory and package cache; repeat for more
    #[arg(long = "package-path", value_name = "DIR")]
    package_paths: Vec<PathBuf>,

    /// A directory of fonts, searched before the installed fonts; repeat for more
    #[arg(long = "font-path", value_name = "DIR")]
    font_paths: Vec<PathBuf>,

    /// Copy no installed font: a face the project uses from one fails the check render
    #[arg(long)]
    ignore_system_fonts: bool,
}

pub fn execute(args: AdoptArgs) -> Result<()> {
    let root = match &args.root {
        Some(root) => root.clone(),
        None => match args.main.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        },
    };
    let root = fs::canonicalize(&root).map_err(|e| {
        CliError::InvalidArgument(format!("Project root {} not found: {e}", root.display()))
    })?;
    let main = fs::canonicalize(&args.main).map_err(|e| {
        CliError::InvalidArgument(format!("Main file {} not found: {e}", args.main.display()))
    })?;
    let main = main
        .strip_prefix(&root)
        .map_err(|_| {
            CliError::InvalidArgument(format!(
                "{} is outside the project root {}",
                args.main.display(),
                root.display()
            ))
        })?
        .to_path_buf();

    for taken in ["Quill.yaml", PACKAGES_DIR] {
        if root.join(taken).exists() {
            return Err(CliError::InvalidArgument(format!(
                "{} already holds {taken}, which adopt writes; remove it to adopt the project again",
                root.display()
            )));
        }
    }

    let target = match &args.output {
        Some(out) => {
            if lies_within(out, &root)? {
                return Err(CliError::InvalidArgument(format!(
                    "{} is inside the project, which would copy it into itself",
                    out.display()
                )));
            }
            if fs::read_dir(out).is_ok_and(|mut entries| entries.next().is_some()) {
                return Err(CliError::InvalidArgument(format!(
                    "{} is not empty; name an empty or new directory",
                    out.display()
                )));
            }
            let tree = quillmark::tree_from_path(&root)
                .map_err(|e| CliError::InvalidArgument(format!("Failed to read project: {e}")))?;
            for (path, contents) in tree.flatten() {
                write_file(&out.join(path), &contents, false)?;
            }
            out.clone()
        }
        None => root.clone(),
    };

    let name = match args.name {
        Some(name) => name,
        None => snake_case(&target.file_name().unwrap_or_default().to_string_lossy()),
    };
    let mut sources = AdoptSources::system();
    sources.package_paths = args.package_paths;
    sources.font_paths = args.font_paths;
    sources.system_fonts = !args.ignore_system_fonts;

    let today = render_date(None);
    let adoption = adopt(&target, &main, &name, &sources, today)?;
    for (path, contents) in &adoption.files {
        write_file(&target.join(path), contents, false)?;
    }

    let quill = load_quill(&target)?;
    let opened = Engine::new().open(&quill, &quill.seed_document(), today);
    let session = match opened {
        Ok(session) => session,
        Err(e) => {
            eprintln!(
                "Adopted {} as quill '{name}', but its check render failed:",
                target.display()
            );
            return Err(e.into());
        }
    };
    let mut warnings = session.warnings().to_vec();
    if session.page_count() != adoption.pages {
        warnings.push(
            Diagnostic::new(
                Severity::Warning,
                format!(
                    "The quill renders {} pages where the project compiles to {}",
                    session.page_count(),
                    adoption.pages
                ),
            )
            .with_code("typst::adopt_drift".to_string())
            .with_hint(
                "A render sets a link with an unsafe scheme as its text alone and draws an \
                 equation in its own math face when the quill ships none; compare the two outputs."
                    .to_string(),
            ),
        );
    }
    crate::errors::print_warnings(&warnings);

    println!("Adopted {} as quill '{name}'", target.display());
    for package in &adoption.packages {
        println!("  vendored {package}");
    }
    for (path, _) in &adoption.files {
        if path.starts_with(quillmark::typst_workspace::FONTS_DIR) {
            println!("  copied font {}", path.display());
        }
    }
    for (family, path) in &adoption.system_fonts {
        println!(
            "  copied from the system: {family} ({}); check its licence before you share this quill",
            path.display()
        );
    }
    println!(
        "Render it with: quillmark render {} -o {}",
        shell_path(&target),
        Path::new(&main).with_extension("pdf").display()
    );
    Ok(())
}

/// `name` as a quill name: lowercase ASCII, digits and `_`, opening with a
/// letter.
fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.starts_with(|c: char| c.is_ascii_lowercase()) {
        out
    } else {
        format!("project_{out}").trim_end_matches('_').to_string()
    }
}

fn shell_path(path: &Path) -> String {
    let shown = path.display().to_string();
    if shown
        .chars()
        .any(|c| c.is_whitespace() || "'\"$`\\".contains(c))
    {
        format!("'{}'", shown.replace('\'', r"'\''"))
    } else {
        shown
    }
}
