//! `render <tectonic.wasm> <bundle> <quill> <document.md> <today> <out>`:
//! write a document's PDF and pages, and how long each step took.

use std::path::Path;
use std::time::{Duration, Instant};

use quillmark::{Engine, OutputFormat, RenderOptions};
use quillmark_core::attachment::Attachments;
use quillmark_latex::LatexBackend;
use quillmark_latex_tectonic::TectonicEngine;

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [module, bundle, quill, document, today, out] = args.as_slice() else {
        return Err(
            "usage: render <tectonic.wasm> <bundle> <quill> <document.md> <today> <out>".into(),
        );
    };
    let started = Instant::now();
    let tectonic = TectonicEngine::new(Path::new(module), Path::new(bundle))?
        .with_time_limit(Duration::from_secs(10));
    eprintln!("module ready in {} ms", started.elapsed().as_millis());

    let mut engine = Engine::new();
    engine.register_backend(Box::new(LatexBackend::new(tectonic)));
    let quill = quillmark::quill_from_path(quill).map_err(|e| e.to_string())?;
    let source = std::fs::read_to_string(document)?;
    let doc = quill.parse(&source).map_err(|e| format!("{e:?}"))?.document;
    let mut attachments = Attachments::new();
    let beside = Path::new(document).parent().unwrap_or(Path::new("."));
    for key in quill.references(&doc) {
        if let Ok(bytes) = std::fs::read(beside.join(&key)) {
            attachments
                .insert(&key, bytes)
                .map_err(|e| format!("{e:?}"))?;
        }
    }

    let started = Instant::now();
    let today = today.parse().map_err(|e| format!("{e:?}"))?;
    let session = engine
        .open_with(&quill, &doc, today, attachments)
        .map_err(|e| format!("{:#?}", e.diagnostics()))?;
    eprintln!("typeset in {} ms", started.elapsed().as_millis());
    for warning in session.warnings() {
        eprintln!("warning: {warning}");
    }
    for region in session.regions() {
        eprintln!(
            "{} on page {}: {:.0?}",
            region.field,
            region.page + 1,
            region.rect
        );
    }
    std::fs::create_dir_all(out)?;
    for format in [OutputFormat::PDF, OutputFormat::PNG] {
        let started = Instant::now();
        let result = session.render(&RenderOptions::default().with_output_format(format))?;
        eprintln!("{format} in {} ms", started.elapsed().as_millis());
        for (n, artifact) in result.artifacts.iter().enumerate() {
            let path = Path::new(out).join(format!("page-{}.{format}", n + 1));
            std::fs::write(&path, &artifact.bytes)?;
            println!("{}", path.display());
        }
    }
    Ok(())
}
