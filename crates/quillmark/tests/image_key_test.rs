//! A string outside the attachment-key grammar is no key: it draws nothing
//! and warns at the field or link that names it, `references` leaves it out,
//! and the typed write refuses it.

#![cfg(feature = "typst")]

use quillmark::{Attachments, Engine, RenderOptions, Scalars};

mod common;

const QUILL: &str = "quill:\n  name: pictured\n  version: 0.1.0\n  backend: typst\n  description: d\ntypst:\n  plate_file: plate.typ\nschema:\n  main:\n    body: {}\n    fields:\n      photo:\n        type: image\n";
const PLATE: &str = "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.image(qm.data, \"photo\")\n#qm.data.at(\"$body\")\n";

#[test]
fn a_string_that_is_no_key_renders_nothing_and_warns_where_it_is_named() {
    let quill = common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", PLATE)]);
    let doc = quill
        .parse(
            "~~~\n$quill: pictured@0.1.0\nphoto:\n  src: ../a.png\n~~~\n\n![A dot](https://example.com/a.png)\n\n![Another](b.png)\n",
        )
        .expect("parses")
        .document;
    assert_eq!(quill.references(&doc), ["b.png"]);

    let result = Engine::new()
        .render_with(
            &quill,
            &doc,
            common::test_date(),
            Attachments::new(),
            &RenderOptions::default(),
            Scalars,
        )
        .expect("a string that is no key leaves the render succeeding");
    let warned: Vec<_> = result
        .warnings
        .iter()
        .map(|d| {
            (
                d.code.as_deref().unwrap(),
                d.path.as_deref().unwrap(),
                d.args.get("scheme").and_then(|s| s.as_str()),
            )
        })
        .collect();
    assert_eq!(
        warned,
        [
            ("image::invalid_key", "main.photo", None),
            ("image::invalid_key", "main.body", Some("https")),
            ("image::missing", "main.body", None),
        ]
    );

    let mut doc = doc;
    for src in [
        serde_json::json!({ "src": "/b.png" }),
        serde_json::json!("https://example.com/b.png"),
    ] {
        let refused = quill.writer(&mut doc).set("photo", src.clone());
        assert!(refused.is_err(), "{src}: {refused:?}");
    }
    quill
        .writer(&mut doc)
        .set("photo", serde_json::json!({ "src": "images/b.png" }))
        .expect("a key writes");
}
