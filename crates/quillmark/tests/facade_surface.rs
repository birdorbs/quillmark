//! Compile gate on the facade: an app names only `quillmark::`, so a name
//! dropped from `crates/quillmark/src/lib.rs` that an app writes stops this
//! compiling.

#[allow(unused_imports)]
use quillmark::{
    AnchorSelector, Attachments, BoundParseError, CalendarDate, Diagnostic, DocPath, DocSeg,
    Document, EditError, ParseError, Quill, QuillValue, Receipt, Target, TypedWriter,
};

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
