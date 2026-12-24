use serde_json::json;

use crate::document::Document;
use crate::document::tests::parse;

#[test]
fn seed_round_trips_through_markdown_and_storage() {
    let doc = parse(
        "\
~~~card-yaml
$quill: q@1.0
$kind: main
$seed:
  indorsement:
    # pin the squadron office symbol
    from: 49 FW/CC
    signature_block:
      - \"JANE A. DOE, Col, USAF\"
      - Commander
    $body: \"Body override.\"
title: Hi
~~~

Body.
",
    );
    let seed = doc.main().payload().seed().expect("$seed present");
    assert_eq!(seed["indorsement"]["from"], json!("49 FW/CC"));

    let emitted = doc.to_markdown();
    assert!(
        emitted.contains("# pin the squadron office symbol"),
        "{emitted}"
    );
    assert_eq!(doc, parse(&emitted));

    let json = serde_json::to_string(&doc).unwrap();
    let restored: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(doc, restored);
    assert!(json.contains("\"type\":\"seed\""), "{json}");
}

#[test]
fn seed_namespace_mutators_preserve_siblings() {
    let mut doc = parse(
        "\
~~~card-yaml
$quill: q@1.0
$kind: main
~~~
",
    );
    let mut card = doc.main_mut();
    for kind in ["a", "b", "c"] {
        card.store_seed_overlay(kind, json!({ "x": kind })).unwrap();
    }
    let removed = card.remove_seed_overlay("a").unwrap();
    assert_eq!(removed, json!({ "x": "a" }));
    let kinds: Vec<&str> = card.seed().unwrap().keys().map(String::as_str).collect();
    assert_eq!(kinds, ["b", "c"], "the rest keep their order");

    card.remove_seed_overlay("b");
    card.remove_seed_overlay("c");
    assert!(card.seed().is_none());
}

#[test]
fn store_seed_overlay_rejects_invalid_and_reserved_kinds() {
    // `$seed` is keyed by composable card-kind, so the writer must reject
    // names that could never name a composable card (unlike free-form `$ext`).
    let mut doc = parse(
        "\
~~~card-yaml
$quill: q@1.0
$kind: main
~~~
",
    );
    let mut card = doc.main_mut();

    assert!(matches!(
        card.store_seed_overlay("main", json!({ "from": "A" })),
        Err(crate::document::EditError::ReservedKind)
    ));
    assert!(matches!(
        card.store_seed_overlay("Bad-Kind", json!({ "from": "A" })),
        Err(crate::document::EditError::InvalidKindName(_))
    ));

    assert!(card.seed().is_none());
}

#[test]
fn ext_and_seed_are_stripped_from_plate_json() {
    let doc = parse(
        "\
~~~card-yaml
$quill: q@1.0
$kind: main
$ext:
  presentation:
    title: \"Should not reach the backend\"
$seed:
  indorsement:
    from: \"Should not reach the backend\"
title: Hi
~~~
",
    );
    let plate = doc.to_plate_json_gated(true, None);
    let obj = plate.as_object().expect("plate is an object");
    for key in ["$ext", "ext", "$seed", "seed"] {
        assert!(!obj.contains_key(key), "plate carries `{key}`: {plate}");
    }
    assert_eq!(obj.get("title").and_then(|v| v.as_str()), Some("Hi"));
}
