//! `links`: what each link covers and where it leads, read off the laid-out
//! frames.

use quillmark_core::link::{LinkTarget, PageLink};
use quillmark_core::session::LiveSession;
use quillmark_typst::TypstBackend;

mod common;

const PLATE: &str = r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: 200pt, margin: 20pt)
#set text(size: 10pt)
#link("https://quill.example")[Fixed]

#qm.data.at("$body")
"#;

fn open(markdown: &str) -> LiveSession {
    open_plate(PLATE, markdown)
}

fn open_plate(plate: &str, markdown: &str) -> LiveSession {
    LiveSession::open_data(
        &TypstBackend::default(),
        &common::quill_with_plate(
            &common::yaml("schema:\n  main:\n    body:\n    fields: {}\n"),
            plate,
        ),
        &serde_json::json!({ "$body": common::content(markdown) }),
        common::test_date(),
        quillmark_core::attachment::Attachments::new(),
    )
    .expect("compiles")
}

fn to_url<'a>(links: &'a [PageLink], want: &str) -> Vec<&'a PageLink> {
    links
        .iter()
        .filter(|l| matches!(&l.target, LinkTarget::Url { url } if url == want))
        .collect()
}

fn field_under(session: &LiveSession, link: &PageLink) -> Option<String> {
    let [x0, y0, x1, y1] = link.rect;
    session.field_at(link.page, (x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.0)
}

#[test]
fn a_link_covers_its_ink_and_one_box_a_line() {
    let label = "a label that runs long enough to be broken over the end of its line for certain";
    let session = open(&format!("See [{label}](https://e.example)."));
    let links = session.links();

    let written = to_url(&links, "https://e.example");
    assert_eq!(written.len(), 2, "{links:?}");
    assert!(written[0].rect[1] >= written[1].rect[3] - 1.0, "{links:?}");
    for link in written {
        assert_eq!(field_under(&session, link).as_deref(), Some("$body"));
    }

    let fixed = to_url(&links, "https://quill.example");
    assert_eq!(fixed.len(), 1);
    assert_eq!(field_under(&session, fixed[0]), None);
}

#[test]
fn a_reference_leads_to_its_target_after_an_edit_that_moves_it_alone() {
    let body = |filler: usize| {
        format!(
            "By @eq:a.\n\n{}$$x$$ {{#eq:a}}\n",
            "Filler.\n\n".repeat(filler)
        )
    };
    let place = |session: &LiveSession| {
        let links = session.links();
        let places: Vec<_> = links
            .iter()
            .filter_map(|l| match l.target {
                LinkTarget::Place { page, x, y } => Some((l.page, page, x, y)),
                LinkTarget::Url { .. } => None,
            })
            .collect();
        assert_eq!(places.len(), 1, "{links:?}");
        let (from, page, x, y) = places[0];
        let (w, h) = session.page_size_pt(page).expect("the target's page");
        assert!((0.0..=w).contains(&x) && (0.0..=h).contains(&y));
        (from, page, y)
    };

    let mut session = open(&body(1));
    let (from, page, near) = place(&session);
    assert_eq!((from, page), (0, 0));

    let data = |n: usize| serde_json::json!({ "$body": common::content(&body(n)) });
    session.update_data(&data(3)).expect("compiles");
    let (_, page, lower) = place(&session);
    assert_eq!(page, 0);
    assert!(lower < near, "y counts up from the foot: {lower} < {near}");

    session.update_data(&data(12)).expect("compiles");
    let (_, page, _) = place(&session);
    assert!(page > 0);
    let change = session.update_data(&data(30)).expect("compiles");
    let (from, further, _) = place(&session);
    assert!(further > page);
    assert!(!change.dirty_pages.contains(&from), "{change:?}");
}

#[test]
fn a_reference_to_a_floated_figure_leads_to_where_it_floated() {
    let plate = |placement: &str| {
        format!(
            r#"
#import "@local/quillmark-helper:0.2.0" as qm
#set page(width: 300pt, height: 200pt, margin: 20pt)
#set text(size: 10pt)
See @held.

Before.
#figure(placement: {placement}, caption: [Held])[Body] <held>
After.
"#
        )
    };
    let y = |placement: &str| {
        let session = open_plate(&plate(placement), "");
        let links = session.links();
        let [
            PageLink {
                target: LinkTarget::Place { page: 0, y, .. },
                ..
            },
        ] = links[..]
        else {
            panic!("{links:?}");
        };
        y
    };
    let (_, height) = open("").page_size_pt(0).expect("a page");
    assert!(y("top") > height - 21.0, "the top margin: {}", y("top"));
    assert!(y("bottom") < y("none"));
}
