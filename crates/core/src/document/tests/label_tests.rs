use super::parse;
use crate::document::{Card, CardWire, Document, EditError, STORAGE_V0_155_0};
use serde_json::json;

const SOURCE: &str = "\
~~~yaml
$quill: q@1.0
~~~

# note :: The *law* {#sec:law}

See [@sec:law].

# note :: {#bare}

# note :: In \\{#braces}
";

fn labels(doc: &Document) -> Vec<Option<&str>> {
    doc.cards().iter().map(Card::label).collect()
}

#[test]
fn a_label_is_the_cards_and_no_text_of_its_title() {
    let doc = parse(SOURCE);
    assert_eq!(labels(&doc), [Some("sec:law"), Some("bare"), None]);
    let titles: Vec<_> = doc.cards().iter().map(Card::title_markdown).collect();
    assert_eq!(titles[0].as_deref(), Some("The *law*"));
    assert_eq!(titles[1], None);
    assert_eq!(doc.cards()[2].title().unwrap().text, "In {#braces}");
}

#[test]
fn every_carrier_returns_it() {
    let doc = parse(SOURCE);
    let written = doc.to_markdown();
    assert_eq!(parse(&written), doc, "{written}");
    assert_eq!(parse(&written).to_markdown(), written);

    let row = serde_json::to_value(&doc).unwrap();
    assert_eq!(serde_json::from_value::<Document>(row).unwrap(), doc);

    for card in doc.cards() {
        assert_eq!(&Card::try_from(CardWire::from(card)).unwrap(), card);
    }
}

#[test]
fn a_row_holds_one_only_where_a_reader_of_its_tag_takes_it() {
    let row = serde_json::to_value(parse(SOURCE)).unwrap();
    let refused = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut row = row.clone();
        change(&mut row);
        serde_json::from_value::<Document>(row).is_err()
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|row| row["schema"] = json!(STORAGE_V0_155_0)));
    assert!(refused(&|row| row["main"]["label"] = json!("sec:x")));
    assert!(refused(&|row| row["cards"][0]["label"] = json!("a b")));
}

#[test]
fn a_write_sets_and_clears_one_and_refuses_what_is_none() {
    let mut doc = parse(SOURCE);
    doc.set_card_label(2, Some("sec:new")).unwrap();
    doc.set_card_label(0, None).unwrap();
    assert_eq!(labels(&doc), [None, Some("bare"), Some("sec:new")]);

    let bad = EditError::InvalidLabel("a b".to_string());
    assert_eq!(doc.set_card_label(0, Some("a b")), Err(bad.clone()));
    let mut wire = CardWire::from(&doc.cards()[0]);
    wire.label = Some("a b".to_string());
    assert_eq!(Card::try_from(wire).unwrap_err().code(), bad.code());
}

#[test]
fn a_revise_takes_the_incoming_one() {
    let mut doc = parse(SOURCE);
    let revised = doc
        .to_markdown()
        .replace(" {#sec:law}", "")
        .replace("{#bare}", "{#other}");
    let _ = doc.revise(&revised).unwrap();
    assert_eq!(labels(&doc), [None, Some("other"), None]);
}
