//! `bundle <tectonic.wasm> <out> <texmf>...`: flatten TeX trees into a bundle
//! and build its LaTeX format. A name in two trees comes from the first.

use std::path::Path;

use quillmark_latex_tectonic::TectonicEngine;

/// Directories of a TeX tree no engine reads.
const SKIP: &[&str] = &["doc", "source", "scripts"];

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [module, out, trees @ ..] = args.as_slice() else {
        return Err("usage: bundle <tectonic.wasm> <out> <texmf>...".into());
    };
    let out = Path::new(out);
    std::fs::create_dir_all(out)?;
    let mut count = 0;
    for tree in trees {
        count += flatten(Path::new(tree), out)?;
    }
    TectonicEngine::new(Path::new(module), out)?.write_format()?;
    // What a browser reads the bundle's names from.
    let mut names = Vec::new();
    for entry in std::fs::read_dir(out)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    std::fs::write(out.join("index.json"), serde_json::to_vec(&names)?)?;
    println!("{count} files and latex.fmt in {}", out.display());
    Ok(())
}

fn flatten(dir: &Path, out: &Path) -> std::io::Result<usize> {
    let mut count = 0;
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            if !SKIP.iter().any(|s| entry.file_name() == *s) {
                count += flatten(&path, out)?;
            }
            continue;
        }
        let to = out.join(entry.file_name());
        if !to.exists() && std::fs::hard_link(&path, &to).is_err() {
            std::fs::copy(&path, &to)?;
        }
        count += 1;
    }
    Ok(count)
}
