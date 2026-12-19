use quillmark_content::markdown::{from_markdown, to_markdown, to_markdown_checked};

fn show(name: &str, md: &str) {
    println!("===== {name}");
    let im = from_markdown(md).expect("import");
    for w in &im.warnings {
        println!("warning: {w:?}");
    }
    let c = im.content;
    c.validate().expect("valid");
    let wire = c.to_json();
    println!("wire: {wire}");
    let ex = to_markdown_checked(&c);
    println!("--- export\n{}\n--- losses {:?}", ex.markdown, ex.losses);
    let back = from_markdown(&ex.markdown).expect("reimport").content;
    let again = to_markdown(&back);
    println!("export-idempotent: {}", again == ex.markdown);
    println!("content-equal-after-roundtrip: {}", back == c);
    let reread = quillmark_content::model::Content::from_json(&wire).expect("wire read");
    println!("wire-roundtrip-equal: {}", reread == c);
}

#[test]
fn spike() {
    let dir = std::env::var("SPIKE_DIR").unwrap_or("/home/claude/spike/md".into());
    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "md") {
            show(&p.display().to_string(), &std::fs::read_to_string(&p).unwrap());
        }
    }
}
