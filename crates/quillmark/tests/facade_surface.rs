//! Compile gate on the facade: an app that names only `quillmark::` and
//! annotates what it holds, so a name dropped from `crates/quillmark/src/lib.rs`
//! that an app writes stops this compiling.

use std::collections::HashMap;

use quillmark::{
    AnchorSelector, Attachments, BoundParseError, CalendarDate, Diagnostic, DocPath, DocSeg,
    Document, EditError, ParseError, Quill, QuillValue, Receipt, Target, TypedWriter,
};

mod common;

const QUILL: &str = r#"
quill:
  name: facade_surface
  version: "1.0.0"
  backend: typst
  description: Facade re-export surface test

schema:
  main:
    fields:
      subject:
        type: richtext

  note:
    fields:
      prose:
        type: richtext
        shape: blocks
"#;

fn quill() -> Quill {
    common::quill_from_files(&[("Quill.yaml", QUILL)])
}

/// One refusal type over every verb, as an HTTP handler has.
#[derive(Debug)]
struct Refused(Vec<Diagnostic>);

impl From<ParseError> for Refused {
    fn from(e: ParseError) -> Self {
        Self(vec![e.to_diagnostic()])
    }
}

impl From<BoundParseError> for Refused {
    fn from(e: BoundParseError) -> Self {
        Self(e.to_diagnostics())
    }
}

impl From<EditError> for Refused {
    fn from(e: EditError) -> Self {
        Self(vec![e.to_diagnostic(e.doc_path(&DocPath::main()))])
    }
}

fn fill(w: &mut TypedWriter<'_>, name: &str, value: QuillValue) -> Result<(), Refused> {
    w.set(name, value)?;
    Ok(())
}

#[test]
fn an_app_fills_a_document_and_routes_each_refusal() {
    let quill = quill();
    let mut doc: Document = quill.empty_document();
    let mut writer = quill.writer(&mut doc);
    fill(&mut writer, "subject", "Hello **world**".into()).expect("richtext");
    writer
        .add_card("note", [("prose", "a *card*")], None, None)
        .expect("note is a declared card kind");
    let Refused(typo) = fill(&mut writer, "nope", "x".into()).expect_err("undeclared");
    assert_eq!(typo[0].path.as_deref(), Some("main.nope"));

    let read = |quill: &Quill, md: &str| -> Result<Document, Refused> {
        let _ = Document::parse(md)?;
        Ok(quill.parse(md)?.document)
    };
    assert_eq!(read(&quill, &doc.to_markdown()).expect("reads"), doc);
    assert!(read(&quill, "no block").is_err());
}

#[test]
fn an_editor_guards_a_write_and_keeps_its_comments() {
    let quill = quill();
    let mut doc = quill.empty_document();
    let base = doc.main().hash_of("subject").expect("a content field");
    let mut write = |text: &str| -> Result<Receipt, EditError> {
        quill
            .writer(&mut doc)
            .revise(Target::Field("subject"), text, Some(&base))
    };
    let receipt = write("Hello").expect("the base is current");
    assert_ne!(receipt.hash, base);
    assert!(matches!(write("Bye"), Err(EditError::StaleBase(_))));

    let comments: Vec<AnchorSelector> = doc.anchor_contexts();
    assert!(doc.reattach(&comments, &HashMap::new()).orphaned.is_empty());
}

#[cfg(feature = "typst")]
#[test]
fn a_preview_routes_a_click_to_its_card() {
    use quillmark::{
        ChangeSet, ContentHit, Engine, HitGranularity, LiveSession, RenderedRegion,
        plate_addr_to_doc_path,
    };

    let engine = Engine::new();
    let quill = quillmark::quill_from_path(quillmark_fixtures::quills_path("sample_memo"))
        .expect("sample_memo should load");
    let mut doc = quill.seed_document();
    let today: CalendarDate = "2026-03-14".parse().expect("a date");
    let mut session: LiveSession = engine
        .open_with(&quill, &doc, today, Attachments::new())
        .expect("open a session");

    quill
        .writer(&mut doc)
        .card(0)
        .expect("the seeded card")
        .revise(Target::Body, "A card body.", None)
        .expect("markdown");
    let change: ChangeSet = session.update(&doc).expect("compiles");
    assert!(!change.dirty_pages.is_empty());

    let regions: Vec<RenderedRegion> = session.regions();
    let region = regions
        .iter()
        .find(|r| r.field.starts_with("$cards.") && r.field.ends_with("$body"))
        .expect("the card's body draws");
    let [x0, y0, x1, y1] = region.rect;
    let hit: ContentHit = session
        .position_at(region.page, (x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.0)
        .expect("a click inside the body");
    assert!(matches!(
        hit.granularity,
        Some(HitGranularity::Cluster | HitGranularity::Segment)
    ));

    let kinds: Vec<Option<&str>> = doc.cards().iter().map(|c| c.kind()).collect();
    let path: DocPath = plate_addr_to_doc_path(&hit.field, &kinds).expect("a document path");
    assert!(matches!(
        path.segs(),
        [DocSeg::Card { index: 0, .. }, DocSeg::Body]
    ));
}

/// A server holds one `Engine` and renders on many threads.
#[test]
fn engine_and_inputs_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}

    assert_send_sync::<quillmark::Engine>();
    assert_send_sync::<Quill>();
    assert_send_sync::<Document>();
}
