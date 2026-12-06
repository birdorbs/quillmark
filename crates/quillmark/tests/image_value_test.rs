//! An `image` value holding a key no image reads is unclaimed input: the
//! render reads its `src` and `alt`, keeps the rest and warns at it, and the
//! typed write refuses it.

#![cfg(feature = "typst")]

use quillmark::{Attachments, Engine, RenderOptions, Scalars};

mod common;

const QUILL: &str = "quill:\n  name: pictured\n  version: 0.1.0\n  backend: typst\n  description: d\ntypst:\n  plate_file: plate.typ\nschema:\n  main:\n    fields:\n      photo:\n        type: image\n";
const PLATE: &str =
    "#import \"@local/quillmark-helper:0.2.0\" as qm\n#qm.image(qm.data, \"photo\")\n";
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0xf8, 0xcf, 0x50,
    0x0f, 0x00, 0x03, 0x86, 0x01, 0x80, 0x5a, 0x34, 0x7d, 0x6b, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn an_image_holding_an_unread_key_renders_and_warns_at_it() {
    let quill = common::quill_from_files(&[("Quill.yaml", QUILL), ("plate.typ", PLATE)]);
    let doc = quill
        .parse(
            "~~~\n$quill: pictured@0.1.0\nphoto:\n  src: a.png\n  alt: A dot\n  width: 3cm\n~~~\n",
        )
        .expect("parses")
        .document;
    assert_eq!(quill.references(&doc), ["a.png"]);

    let mut attachments = Attachments::new();
    attachments.insert("a.png", PNG.to_vec()).unwrap();
    let result = Engine::new()
        .render_with(
            &quill,
            &doc,
            common::test_date(),
            attachments,
            &RenderOptions::default(),
            Scalars,
        )
        .expect("an unread key leaves the image rendering");
    let warned: Vec<_> = result
        .warnings
        .iter()
        .map(|d| (d.code.as_deref(), d.path.as_deref()))
        .collect();
    assert_eq!(
        warned,
        [(Some("validation::unknown_field"), Some("main.photo.width"))]
    );

    let mut doc = doc;
    let refused = quill.writer(&mut doc).set(
        "photo",
        serde_json::json!({ "src": "b.png", "width": "3cm" }),
    );
    assert!(refused.is_err(), "{refused:?}");
}
