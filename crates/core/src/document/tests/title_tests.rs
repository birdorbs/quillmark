use serde_json::{Value, json};

use super::parse;
use crate::document::{
    Card, Document, DocumentRevised, Edit, STORAGE_V0_124_0, STORAGE_V0_129_0, STORAGE_V0_131_0,
    STORAGE_V0_134_0, STORAGE_V0_135_0, STORAGE_V0_153_0, STORAGE_V0_154_0, STORAGE_V0_157_0,
    TITLE_FIELD, Target,
};
use crate::path::{DocPath, DocSeg};
use quillmark_content::structural::StructuralEdit;

fn content(markdown: &str) -> quillmark_content::model::Content {
    quillmark_content::markdown::from_markdown(markdown)
        .unwrap()
        .content
}

/// A row of `schema` whose document card and one `chapter` hold `title` as their
/// field of that name.
fn stored(schema: &str, title: &Value) -> Value {
    let body = match schema {
        STORAGE_V0_131_0 | STORAGE_V0_129_0 | STORAGE_V0_124_0 => {
            json!({"islands": [], "lines": [{"containers": [], "kind": "para"}], "marks": [], "text": ""})
        }
        _ => json!({"text": "", "blocks": [{"id": "b0", "kind": "para"}]}),
    };
    let seeded = match title {
        Value::Null => &json!("Untitled"),
        title => title,
    };
    let field = |key: &str, value: &Value| json!({"type": "field", "key": key, "value": value});
    json!({
        "schema": schema,
        "main": {"payload": {"items": [
            {"type": "quill", "value": "book@1.0"},
            {"type": "kind", "value": "main"},
            {"type": "seed", "value": {"chapter": {"speaker": "Orby", "title": seeded}}},
            {"type": "comment", "text": "above", "inline": false},
            field("title", title),
            {"type": "comment", "text": "beside", "inline": true},
            field("author", &json!("Dwight Space")),
            field("party_1", &json!({"title": "Regional Manager"})),
        ]}, "body": body},
        "cards": [{"payload": {"items": [
            {"type": "kind", "value": "chapter"},
            {"type": "comment", "text": "kind", "inline": true},
            field("title", title),
        ]}, "body": body}],
    })
}

/// Every tag before `0.155.0` keeps a title among the fields: the load makes
/// it the card's, a content value whole with its marks and anchors and a
/// string as written, warning nothing of it, and each comment beside it stands on
/// its own line. No field inside a value is a title.
#[test]
fn an_older_rows_title_field_is_the_cards_title() {
    let mut formatted = content("The *Printer* Chronicles");
    formatted.blocks[0].id = "kept".into();
    formatted.anchors.push(quillmark_content::model::Anchor {
        id: "c1".into(),
        start: 4,
        end: 11,
    });
    let formatted = formatted.to_value();
    for schema in [
        STORAGE_V0_154_0,
        STORAGE_V0_153_0,
        STORAGE_V0_135_0,
        STORAGE_V0_134_0,
        STORAGE_V0_131_0,
        STORAGE_V0_129_0,
        STORAGE_V0_124_0,
    ] {
        for title in [formatted.clone(), json!("The *Printer* Chronicles")] {
            let row = stored(schema, &title).to_string();
            let parsed = Document::from_stored(&row).unwrap();
            assert!(
                parsed
                    .warnings
                    .iter()
                    .all(|w| w.path.as_deref().unwrap().ends_with(".body")),
                "{schema}: {:?}",
                parsed.warnings
            );
            let doc = parsed.document;
            for card in [doc.document_card(), &doc.cards()[0]] {
                let held = card.title().unwrap();
                if title.is_object() {
                    assert_eq!(held.to_value(), title, "{schema}");
                }
                let words = match title.as_str() {
                    Some(literal) => literal,
                    None => "The Printer Chronicles",
                };
                assert_eq!(held.text, words, "{schema}");
                assert_eq!(held.is_plain(), title.is_string(), "{schema}");
            }
            let saved = serde_json::to_value(&doc).unwrap();
            assert_eq!(saved["schema"], STORAGE_V0_157_0);
            let held = doc.document_card().title().unwrap().to_value();
            assert_eq!(saved["main"]["title"], held);
            assert_eq!(saved["main"]["kind"], "main");
            assert_eq!(saved["cards"][0]["kind"], "chapter");
            assert_eq!(
                saved["main"]["payload"]["items"],
                json!([
                    {"type": "quill", "value": "book@1.0"},
                    {"type": "seed", "value": {"chapter": {"speaker": "Orby", "$title": title}}},
                    {"type": "comment", "text": "above", "inline": false},
                    {"type": "comment", "text": "beside", "inline": false},
                    {"type": "field", "key": "author", "value": "Dwight Space"},
                    {"type": "field", "key": "party_1", "value": {"title": "Regional Manager"}},
                ]),
                "{schema}"
            );
            assert_eq!(serde_json::from_value::<Document>(saved).unwrap(), doc);
        }
    }
}

/// A blank or null title is none, and a value no title can hold stays a field
/// for validation to refuse.
#[test]
fn a_title_field_no_title_can_hold_stays_a_field() {
    let mut named = content(" ").to_value();
    named["blocks"][0]["id"] = "b7".into();
    for blank in [
        json!(""),
        json!(" "),
        json!(null),
        content("").to_value(),
        named,
    ] {
        let doc: Document = serde_json::from_value(stored(STORAGE_V0_154_0, &blank)).unwrap();
        assert_eq!(doc.document_card().title(), None);
        assert_eq!(doc.document_card().payload().get(TITLE_FIELD), None);
    }
    for other in [
        json!(2024),
        json!(["a"]),
        json!("one\n\ntwo"),
        json!("one\ntwo"),
    ] {
        let doc: Document = serde_json::from_value(stored(STORAGE_V0_154_0, &other)).unwrap();
        assert_eq!(doc.document_card().title(), None);
        assert_eq!(
            doc.document_card()
                .payload()
                .get(TITLE_FIELD)
                .unwrap()
                .as_json(),
            &other
        );
        let saved = serde_json::to_value(&doc).unwrap();
        assert_eq!(serde_json::from_value::<Document>(saved).unwrap(), doc);
    }
}

/// An older row's title string is its words, whatever markdown would make of
/// them. They stand through any number of saves and of trips to markdown, and
/// neither trip spells them otherwise the second time.
#[test]
fn an_older_rows_title_string_is_its_words() {
    for words in [
        "a *b* c",
        "Vec<T>",
        "$x$",
        "$$x$$",
        "1. One",
        "# one",
        "- x",
        "> q",
        "2 \\* 3 [x](y)",
        "![Orby](orby.png)",
        "&amp;",
        "a :: b",
        "\\::",
        "{-}",
        "One {#one}",
        "[^1]",
        "\ta\tb",
        "  led",
        "trailed  ",
        "\u{a0}held\u{a0}",
        "line\u{2028}apart",
        "Vec<T>\n",
        "a *b*\r\n\n",
    ] {
        let doc: Document =
            serde_json::from_value(stored(STORAGE_V0_154_0, &json!(words))).unwrap();
        let words = words.trim_end_matches(['\r', '\n']);
        let title = doc.document_card().title().unwrap();
        assert_eq!(title, quillmark_content::markdown::from_plaintext(words));
        assert!(title.is_plain(), "{words:?}");

        let saved = serde_json::to_string(&doc).unwrap();
        let loaded = Document::from_stored(&saved).unwrap();
        assert!(
            !loaded
                .warnings
                .iter()
                .any(|w| w.path.as_deref() == Some("document.title")),
            "{words:?}"
        );
        assert_eq!(loaded.document, doc);
        assert_eq!(loaded.document.hash(), doc.hash());
        assert_eq!(serde_json::to_string(&loaded.document).unwrap(), saved);

        let markdown = doc.to_markdown();
        let mut trip = Document::parse(&markdown).unwrap().document;
        for _ in 0..3 {
            assert_eq!(
                trip.document_card().title(),
                Some(title.clone()),
                "{markdown}"
            );
            assert_eq!(trip.to_markdown(), markdown);
            trip = Document::parse(&trip.to_markdown()).unwrap().document;
        }

        let mut revised = doc.clone();
        let _ = revised.revise(&markdown).unwrap();
        assert_eq!(revised.document_card().title(), Some(title));
    }
}

#[test]
fn a_stored_title_is_one_line_and_stands_alone() {
    let mut row = serde_json::to_value(parse("# Hi\n\n~~~yaml\n$quill: q\n~~~\n")).unwrap();
    assert_eq!(row["main"]["title"]["text"], "Hi");
    let load = |row: &Value| serde_json::from_value::<Document>(row.clone());
    assert!(load(&row).is_ok());

    let mut two = row.clone();
    two["main"]["title"] = content("a\n\nb").to_value();
    assert!(load(&two).unwrap_err().to_string().contains("one line"));

    row["main"]["payload"]["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "field", "key": "title", "value": 3}));
    assert!(load(&row).unwrap_err().to_string().contains("`title`"));
}

/// The title answers to its field name, so every verb that names a field
/// reaches it, and a text verb reaches it as [`Target::Title`].
#[test]
fn every_verb_reaches_the_title() {
    let mut doc = parse("~~~yaml\n$quill: q\n~~~\n");
    doc.unchecked()
        .store_field(None, TITLE_FIELD, json!("The *Long* Night"))
        .unwrap();
    assert_eq!(
        doc.document_card().title_markdown().as_deref(),
        Some("The *Long* Night")
    );
    assert!(doc.document_card().payload().items().iter().all(
        |item| !matches!(item, crate::document::PayloadItem::Field { key, .. } if key == "title")
    ));

    let write = |doc: &mut Document, text: &str| {
        doc.document_card_mut()
            .revise(Target::Title, text, None)
            .map(|_| ())
    };
    write(&mut doc, "The *Longest* Night").unwrap();
    assert_eq!(
        doc.document_card().title_markdown().as_deref(),
        Some("The *Longest* Night")
    );
    assert!(write(&mut doc, "one\n\ntwo").is_err());
    assert_eq!(
        doc.document_card().title_markdown().as_deref(),
        Some("The *Longest* Night")
    );

    let taken = doc.document_card_mut().remove_field(TITLE_FIELD).unwrap();
    assert_eq!(taken.unwrap().as_json()["text"], "The Longest Night");
    assert_eq!(doc.document_card().title(), None);
}

/// A write that names the title by its field name holds it to one line, and a
/// `title` field no title holds stays one a write may edit.
#[test]
fn a_write_by_name_keeps_the_title_one_line() {
    let two = quillmark_content::markdown::from_markdown("one\n\ntwo")
        .unwrap()
        .content;
    for source in [
        "# The *Long* Night\n\n~~~yaml\n$quill: q\n~~~\n",
        "~~~yaml\n$quill: q\n~~~\n",
    ] {
        let doc = parse(source);
        for text in ["one\n\ntwo", "one\ntwo", "- one", "## one"] {
            let mut written = doc.clone();
            let refused =
                written
                    .document_card_mut()
                    .revise(Target::Field(TITLE_FIELD), text, None);
            assert_eq!(
                refused.unwrap_err().code(),
                "edit::field_not_single_line",
                "{text:?}"
            );
            assert_eq!(written, doc);
        }
        let mut written = doc.clone();
        assert!(
            written
                .document_card_mut()
                .replace(Target::Field(TITLE_FIELD), &two, None)
                .is_err()
        );
        assert_eq!(written, doc);
    }

    let mut doc = parse("~~~yaml\n$quill: q\ntitle: |-\n  one\n\n  two\n~~~\n");
    let _ = doc
        .document_card_mut()
        .revise(Target::Field(TITLE_FIELD), "one\n\nthree", None)
        .unwrap();
    assert_eq!(doc.document_card().title(), None);
    let _ = doc
        .document_card_mut()
        .revise(Target::Field(TITLE_FIELD), "one", None)
        .unwrap();
    assert_eq!(doc.document_card().title_markdown().as_deref(), Some("one"));
}

/// A revise of a document's source keeps the anchors on a title's text that
/// survives.
#[test]
fn a_document_revise_keeps_a_titles_anchor() {
    let mut row =
        serde_json::to_value(parse("# The Long Night\n\n~~~yaml\n$quill: q\n~~~\n")).unwrap();
    row["main"]["title"] = content("The Long Night").to_value();
    row["main"]["title"]["anchors"] = json!([{"id": "c1", "start": 4, "end": 8}]);
    let mut doc: Document = serde_json::from_value(row).unwrap();
    let edited = doc.to_markdown().replace("Night", "Evening");
    let DocumentRevised {
        dropped_anchors, ..
    } = doc.revise(&edited).unwrap();
    assert!(dropped_anchors.is_empty());
    let title = doc.document_card().title().unwrap();
    assert_eq!(title.text, "The Long Evening");
    assert_eq!((title.anchors[0].start, title.anchors[0].end), (4, 8));
    assert_eq!(
        parse(&doc.to_markdown())
            .document_card()
            .title()
            .unwrap()
            .text,
        title.text
    );
}

/// A revise reads a title as one line, so what would open a block is its text.
#[test]
fn a_document_revise_reads_a_title_as_one_line() {
    for title in ["1. The Long Night", "# one", "- item", "> q"] {
        let mut row = serde_json::to_value(parse("~~~yaml\n$quill: q\n~~~\n")).unwrap();
        row["main"]["title"] = content("Chapter one").to_value();
        let mut doc: Document = serde_json::from_value(row).unwrap();
        let _ = doc
            .revise(&format!("# {title}\n\n~~~yaml\n$quill: q\n~~~\n"))
            .unwrap();
        assert_eq!(doc.document_card().title().unwrap().text, title);
    }
}

/// Clearing a title says which anchors went with it, and so does a stored
/// blank one that held any.
#[test]
fn a_blank_title_reports_what_it_held() {
    let mut anchored = content("The Long Night");
    anchored.anchors.push(quillmark_content::model::Anchor {
        id: "c1".into(),
        start: 4,
        end: 8,
    });
    let mut row = serde_json::to_value(parse("~~~yaml\n$quill: q\n~~~\n")).unwrap();
    row["main"]["title"] = anchored.to_value();
    let mut doc: Document = serde_json::from_value(row.clone()).unwrap();
    anchored.text = " ".into();
    (anchored.anchors[0].start, anchored.anchors[0].end) = (0, 1);
    let receipt = doc
        .document_card_mut()
        .replace(Target::Title, &anchored, None)
        .unwrap();
    assert_eq!(doc.document_card().title(), None);
    assert_eq!(receipt.dropped_anchors.len(), 1);
    assert!(receipt.moved_anchors.is_empty());

    row["main"]["title"] = anchored.to_value();
    let loaded = Document::from_stored(&row.to_string()).unwrap();
    assert_eq!(loaded.document.document_card().title(), None);
    assert_eq!(loaded.warnings[0].path.as_deref(), Some("document.title"));
}

/// A card crosses the wire with its title as content, and one built with a
/// string is given markdown.
#[test]
fn a_card_crosses_the_wire_with_its_title() {
    let mut doc = parse("~~~yaml\n$quill: q\n~~~\n\n# chapter ::\n");
    doc.unchecked()
        .store_field(Some(0), "title", serde_json::json!("The *Long* Night"))
        .unwrap();
    let card = &doc.cards()[0];
    let mut wire = serde_json::to_value(crate::document::CardWire::from(card)).unwrap();
    assert_eq!(wire["title"], content("The *Long* Night").to_value());
    let back = |wire: &Value| {
        Card::try_from(serde_json::from_value::<crate::document::CardWire>(wire.clone()).unwrap())
    };
    assert_eq!(&back(&wire).unwrap(), card);
    wire["title"] = "The *Long* Night".into();
    assert_eq!(&back(&wire).unwrap(), card);
    let mut plain = content("Vec");
    plain.codec = quillmark_content::model::Codec::Plain;
    wire["title"] = plain.to_value();
    assert_eq!(back(&wire).unwrap().title(), Some(content("Vec")));
    for refused in [json!(3), json!("one\n\ntwo"), json!("one\ntwo")] {
        wire["title"] = refused;
        assert!(back(&wire).is_err());
    }
}

/// A card's title is none of the fields its count holds, so a card at the
/// count with a title parses, saves, loads and crosses the wire.
#[test]
fn a_title_is_outside_the_field_count() {
    let max = crate::error::MAX_FIELD_COUNT;
    let fields: String = (0..max).map(|i| format!("f{i}: 1\n")).collect();
    let source = format!(
        "# T\n\n~~~yaml\n$quill: q\n{fields}~~~\n\n# chapter ::\n\n~~~yaml\ntitle: T\n{fields}~~~\n"
    );
    let mut doc = parse(&source);
    let row = serde_json::to_value(&doc).unwrap();
    assert_eq!(serde_json::from_value::<Document>(row).unwrap(), doc);
    assert_eq!(parse(&doc.to_markdown()), doc);
    let card = &doc.cards()[0];
    let wire = crate::document::CardWire::from(card);
    assert_eq!(&Card::try_from(wire).unwrap(), card);

    let mut document_card = doc.document_card_mut();
    let _ = document_card.remove_field(TITLE_FIELD).unwrap();
    let _ = document_card.revise(Target::Title, "Again", None).unwrap();
    assert!(
        document_card
            .revise(Target::from("late"), "x", None)
            .is_err()
    );
}

/// A row whose fields hold two titles is no document's.
#[test]
fn an_older_row_of_two_titles_does_not_load() {
    let mut row = stored(STORAGE_V0_154_0, &json!(""));
    let items = row["main"]["payload"]["items"].as_array_mut().unwrap();
    items.push(json!({"type": "field", "key": "title", "value": "B"}));
    assert!(serde_json::from_value::<Document>(row).is_err());
}

#[test]
fn the_title_is_an_address() {
    let path = DocPath::card(Some("chapter"), 0).title();
    assert_eq!(path.to_string(), "cards.chapter[0].title");
    assert_eq!(path.to_string().parse::<DocPath>().unwrap(), path);
    assert_eq!(path.segs().last(), Some(&DocSeg::Title));
}

/// A no-break space opening a title is text of it, past the `# ` its line
/// writes: dropped, `W ::` would open a card.
#[test]
fn a_title_keeps_the_no_break_space_it_opens_with() {
    for source in [
        "# \u{a0}W ::\n\n~~~yaml\n$quill: q\n~~~\n",
        "~~~yaml\n$quill: q\n~~~\n\n# note :: \u{a0}W ::\n",
    ] {
        let doc = parse(source);
        assert_eq!(parse(&doc.to_markdown()), doc);
    }
}

/// A write that leaves a title blank clears it: the hash is the one a reload
/// answers, and the change undoes to the title that stood.
#[test]
fn a_write_that_blanks_a_title_clears_it() {
    let mut doc = parse("# a \u{a0}\n\n~~~yaml\n$quill: q\n~~~\n");
    let mut anchored = doc.document_card().title().unwrap();
    anchored
        .anchors
        .push(quillmark_content::model::Anchor::new("c1", 1, 1));
    doc.document_card_mut()
        .replace(Target::Title, &anchored, None)
        .unwrap();
    let delete = Edit::Structural(StructuralEdit::DeleteRange { start: 0, end: 1 });
    for edit in [delete, Edit::Revise("\u{a0}")] {
        let mut cleared = doc.clone();
        let receipt = cleared
            .document_card_mut()
            .write(Target::Title, edit, None)
            .unwrap();
        assert_eq!(cleared.document_card().title(), None);
        let saved = serde_json::to_string(&cleared).unwrap();
        let loaded = Document::from_stored(&saved).unwrap().document;
        assert_eq!(
            loaded.document_card().hash_of(Target::Title),
            Ok(receipt.hash)
        );
        let undone = cleared
            .document_card_mut()
            .apply(Target::Title, &receipt.inverse, None)
            .unwrap();
        assert_eq!(cleared, doc);
        cleared
            .document_card_mut()
            .apply(Target::Title, &undone.inverse, None)
            .unwrap();
        assert_eq!(cleared.document_card().title(), None);
    }
}
