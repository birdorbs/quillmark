use serde_json::json;

use super::{decompose, parse};
use crate::document::{Document, EditError, STORAGE_V0_155_0};

const LEE: &str = "@article{lee, author={Lee, Ann}, title={One}, year={2020}}";

const SOURCE: &str = "\
~~~yaml
$quill: q@1.0
$bibliography: |
  @article{lee,
    author={Lee, Ann},
  }
subject: Orbits
~~~

See [@lee].

# note ::

A note cites [@lee] too.
";

#[test]
fn it_round_trips_and_is_saved_below_the_fields() {
    let doc = parse(SOURCE);
    let text = "@article{lee,\n  author={Lee, Ann},\n}\n";
    assert_eq!(doc.bibliography(), Some(text));

    let written = doc.to_markdown();
    let (slot, field) = (
        written.find("$bibliography:").unwrap(),
        written.find("subject:").unwrap(),
    );
    assert!(slot > field, "{written}");
    assert_eq!(parse(&written), doc);
    assert_eq!(parse(&written).to_markdown(), written);

    let row = serde_json::to_value(&doc).unwrap();
    assert_eq!(row["bibliography"], text);
    assert_eq!(serde_json::from_value::<Document>(row).unwrap(), doc);
}

#[test]
fn a_blank_one_is_none() {
    for value in ["", " \"\"", " |\n\n", " null"] {
        let doc = parse(&format!("~~~yaml\n$quill: q\n$bibliography:{value}\n~~~\n"));
        assert_eq!(doc.bibliography(), None, "{value:?}");
        assert!(!doc.to_markdown().contains("$bibliography"), "{value:?}");
        let row = serde_json::to_value(&doc).unwrap();
        assert!(row.get("bibliography").is_none(), "{value:?}");
    }
}

#[test]
fn only_text_in_the_documents_block_is_one() {
    for (source, names) in [
        (
            "~~~yaml\n$quill: q\n$bibliography: [a]\n~~~\n",
            "$bibliography",
        ),
        (
            "~~~yaml\n$quill: q\n$bibliography: { a: b }\n~~~\n",
            "$bibliography",
        ),
        (
            "~~~yaml\n$quill: q\n~~~\n\n# note ::\n\n~~~yaml\n$bibliography: x\n~~~\n",
            "`note`",
        ),
    ] {
        let refusal = decompose(source).expect_err(source).to_string();
        assert!(refusal.contains(names), "{refusal}");
    }
}

/// The key above a comment holds no payload item, so the comment does not
/// attach to the field over it.
#[test]
fn a_comment_beside_the_key_stays_off_the_field_above() {
    let doc = parse("~~~yaml\n$quill: q\nsubject: Orbits\n$bibliography: x # refs.bib\n~~~\n");
    let written = doc.to_markdown();
    assert!(written.contains("subject: Orbits\n"), "{written}");
    assert!(written.contains("# refs.bib"), "{written}");
    assert_eq!(parse(&written), doc);
}

#[test]
fn a_0_155_0_row_loads_with_none_and_is_refused_with_one() {
    let mut doc = parse(SOURCE);
    let mut row = serde_json::to_value(&doc).unwrap();
    row["schema"] = json!(STORAGE_V0_155_0);
    assert!(serde_json::from_value::<Document>(row.clone()).is_err());

    doc.set_bibliography(None, None).unwrap();
    row.as_object_mut().unwrap().remove("bibliography");
    assert_eq!(serde_json::from_value::<Document>(row).unwrap(), doc);
}

#[test]
fn a_write_lands_under_the_hash_now_and_refuses_a_stale_one() {
    let mut doc = parse("~~~yaml\n$quill: q\n~~~\n");
    let empty = doc.bibliography_hash();
    doc.set_bibliography(Some(LEE), Some(&empty)).unwrap();
    assert_eq!(doc.bibliography(), Some(LEE));

    let err = doc.set_bibliography(None, Some(&empty)).unwrap_err();
    match err {
        EditError::StaleBase(stale) => assert_eq!(stale.current, doc.bibliography_hash()),
        other => panic!("not a base refusal: {other:?}"),
    }
    assert_eq!(doc.bibliography(), Some(LEE));

    doc.set_bibliography(Some(" \n"), None).unwrap();
    assert_eq!(doc.bibliography_hash(), empty);
}

#[test]
fn a_revise_takes_the_incoming_one() {
    let mut doc = parse(SOURCE);
    let _ = doc
        .revise("~~~yaml\n$quill: q@1.0\n$bibliography: x\n~~~\n")
        .unwrap();
    assert_eq!(doc.bibliography(), Some("x"));
    let _ = doc.revise("~~~yaml\n$quill: q@1.0\n~~~\n").unwrap();
    assert_eq!(doc.bibliography(), None);
}
