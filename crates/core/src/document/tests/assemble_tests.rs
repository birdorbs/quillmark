use crate::document::Document;

use super::decompose;

#[test]
fn test_size_and_emptiness_refusals_carry_their_codes() {
    let oversized_yaml = format!(
        "~~~yaml\n$quill: test_quill\ndata: \"{}\"\n~~~\n\nBody",
        "x".repeat(crate::error::MAX_YAML_SIZE + 1)
    );
    for (input, code) in [
        ("".to_string(), "parse::empty_input"),
        ("   ".to_string(), "parse::empty_input"),
        ("\n\n\t\n".to_string(), "parse::empty_input"),
        (
            "a".repeat(crate::error::MAX_INPUT_SIZE + 1),
            "parse::input_too_large",
        ),
        (oversized_yaml, "parse::input_too_large"),
    ] {
        assert_eq!(
            decompose(&input).unwrap_err().code(),
            code,
            "{:.40?}",
            input
        );
    }
}

/// Each block parses once the one offending line is dropped.
#[test]
fn test_structural_violations_are_refused() {
    let root = "~~~yaml\n$quill: test_quill\n~~~\n\n";
    for (label, markdown) in [
        (
            "$title in a block",
            "~~~yaml\n$quill: q\n$title: x\n~~~".to_string(),
        ),
        ("empty $quill", "~~~yaml\n$quill:\n~~~".to_string()),
        (
            "$quill on a card",
            format!("{root}# note ::\n\n~~~yaml\n$quill: second\n~~~"),
        ),
        (
            "$seed on a card",
            format!("{root}# note ::\n\n~~~yaml\n$seed:\n  a:\n    from: X\n~~~"),
        ),
        (
            "unknown $ key on a card",
            format!("{root}# note ::\n\n~~~yaml\n$foo: bar\n~~~"),
        ),
        (
            "$id on the root",
            "~~~yaml\n$quill: q@0.1\n$id: x\n~~~\n".to_string(),
        ),
        (
            "scalar $ext",
            "~~~yaml\n$quill: q\n$ext: just-a-string\n~~~".to_string(),
        ),
        (
            "scalar $seed",
            "~~~yaml\n$quill: q\n$seed: just-a-string\n~~~".to_string(),
        ),
        (
            "non-ASCII field name",
            "~~~yaml\n$quill: q\nタイトル: x\n~~~".to_string(),
        ),
        (
            "field name NFC folds to ASCII",
            "~~~yaml\n$quill: q\n\u{212A}elvin: v\n~~~".to_string(),
        ),
        (
            "field name with a space",
            "~~~yaml\n$quill: q\nbad name: v\n~~~".to_string(),
        ),
    ] {
        let err = decompose(&markdown).expect_err(label);
        assert_eq!(err.code(), "parse::invalid_structure", "{label}: {err}");
    }
    for kind in ["ITEMS", "123items", "my-items", "document", "main"] {
        let markdown = format!("{root}# {kind} ::\n\nBody.");
        let err = decompose(&markdown).unwrap_err();
        assert_eq!(
            err.code(),
            "parse::invalid_structure",
            "kind {kind:?}: {err}"
        );
    }
}

/// `memo@2` is malformed too: a major alone selects no compatible series.
#[test]
fn test_malformed_quill_reference_carries_code_and_grammar_hint() {
    for reference in ["Resume@2.1.0", "memo@2"] {
        let err = decompose(&format!("~~~yaml\n$quill: {reference}\n~~~\n\nBody\n")).unwrap_err();
        let diag = err.to_diagnostic();
        assert_eq!(
            diag.code.as_deref(),
            Some("parse::invalid_quill_reference"),
            "{reference}"
        );
        assert_eq!(
            diag.hint.as_deref(),
            Some(crate::version::quill_ref_hint()),
            "the malformed-reference diagnostic must carry the canonical grammar hint"
        );
    }
}

/// Each way a root block goes missing draws a message naming what the author
/// wrote and the edit it needs, under the one code; plain Markdown draws the
/// generic shape.
#[test]
fn test_a_missing_root_block_names_the_mistake() {
    for (markdown, expected) in [
        (
            "```\n$quill: q\n```\n\nBody\n",
            &["Line 1 opens a code block", "`~~~yaml`"][..],
        ),
        (
            "# Memo\n\n  ~~~yaml\n  $quill: q\n  ~~~\n\nBody\n",
            &["line 3 is indented"],
        ),
        (
            "---\n$quill: sample_memo\n---\n\nBody\n",
            &["Line 1 opens `---` YAML front matter", "as `~~~yaml`"],
        ),
        (
            "# Memo\n\n---\n---\n\nBody\n",
            &["Line 3 opens `---` YAML front matter"],
        ),
        (
            "$quill: sample_memo\nauthor: Orby\n",
            &["outside a `~~~yaml` block"],
        ),
        (
            "# note :: N\n\n~~~yaml\n$quill: q\n~~~\n",
            &["Line 1 opens a card"],
        ),
        (
            "Intro.\n\n~~~yaml\n$quill: q\n~~~\n",
            &["Line 1 is text", "at line 4"],
        ),
        (
            "~~~yaml\nauthor: Orby\n~~~\n",
            &["must declare `$quill: <name>`"],
        ),
        (
            "# Hello World\n\nNo payload here.",
            &["A document opens with an optional `# document :: <title>` line"],
        ),
    ] {
        let err = decompose(markdown).unwrap_err();
        assert_eq!(err.code(), "parse::missing_quill", "{markdown:?}");
        let msg = err.to_string();
        for part in expected {
            assert!(msg.contains(part), "{markdown:?} got: {msg}");
        }
    }
}

#[test]
fn test_unclosed_root_fence_names_the_missing_closer_not_the_missing_block() {
    let markdown =
        "~~~yaml\n$quill: sample_memo@0.3.0\nsubject: Memo\nfont_size: 12\n\nThe body.\n";
    let err = decompose(markdown).unwrap_err();
    let msg = err.to_string();
    assert_eq!(
        err.to_diagnostic().code.as_deref(),
        Some("parse::missing_quill")
    );
    assert!(
        msg.contains("fields block opened at line 1 is never closed"),
        "got: {msg}"
    );
    assert!(
        msg.contains("after the last field (`font_size`)"),
        "got: {msg}"
    );
    assert!(
        !msg.contains("A document opens with"),
        "the generic advice restates what the author already wrote: {msg}"
    );
}

/// Every `---` below the root block is CommonMark's, whatever it encloses: a
/// would-be card stays in the body, and paired breaks around a `Word:`
/// paragraph are prose the parser neither claims nor refuses.
#[test]
fn test_dash_blocks_below_the_root_are_body_prose() {
    let as_card = "~~~yaml\n$quill: test_quill\n~~~\n\nBody.\n\n\
                   ---\n$kind: note\nlabel: a\n---\n\nNote body.";
    let doc = decompose(as_card).expect("a `---` below the root block is CommonMark's");
    assert!(doc.cards().is_empty(), "no card opens on `---`");
    assert!(
        doc.document_card().body_markdown().contains("$kind: note"),
        "the would-be card stays in the body: {:?}",
        doc.document_card().body_markdown()
    );

    let as_prose = "~~~yaml\n$quill: test_quill\n~~~\n\nBody.\n\n\
                    ---\n\nNote: the second break closes nothing.\n\n---\n\nMore body.";
    let doc = decompose(as_prose).expect("thematic breaks are CommonMark's");
    assert!(doc.cards().is_empty());
    assert!(
        doc.document_card()
            .body_markdown()
            .contains("Note: the second break")
    );
}

/// The card sequence: every block below the root becomes a card in source
/// order, keeping its kind and its body, whatever kinds interleave. What a
/// card's payload can hold is the named tests around this one.
#[test]
fn cards_parse_in_source_order_keeping_kind_and_body() {
    let markdown = "\
# Global

~~~yaml
$quill: test_quill
~~~

Global body.

# section ::

~~~yaml
heading: Introduction
~~~

Intro content.

# item ::

~~~yaml
name: Item 1
~~~

First item body.

# item ::

~~~yaml
name: Item 2
~~~

Second item body.

# section ::

~~~yaml
heading: Conclusion
~~~

Conclusion content.
";
    let doc = decompose(markdown).expect("parses");
    assert_eq!(doc.quill_reference().name, "test_quill");
    assert_eq!(doc.document_card().body_markdown(), "Global body.");

    let want = [
        ("section", "Introduction", "Intro content."),
        ("item", "Item 1", "First item body."),
        ("item", "Item 2", "Second item body."),
        ("section", "Conclusion", "Conclusion content."),
    ];
    assert_eq!(
        doc.cards().len(),
        want.len(),
        "one card per block below the root"
    );
    for (card, (kind, label, body)) in doc.cards().iter().zip(want) {
        let got_label = card
            .payload()
            .get("heading")
            .or_else(|| card.payload().get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("{kind} card carries its label field"));
        assert_eq!(
            (card.kind(), got_label, card.body_markdown().as_str()),
            (Some(kind), label, body)
        );
    }
}

/// Blank lines between a fence and its neighbours are separators, not body.
#[test]
fn test_bodies_shed_their_blank_separators() {
    let root = "~~~yaml\n$quill: q\n~~~";
    for (label, markdown, want) in [
        ("payload at EOF", format!("{root}"), vec![""]),
        (
            "leading newlines",
            format!("{root}\n\n\n\nBody."),
            vec!["Body."],
        ),
        (
            "trailing newlines",
            format!("{root}\n\nBody.\n\n\n"),
            vec!["Body."],
        ),
        (
            "body before a card",
            format!("{root}\n\nbody\n\n# x ::\n"),
            vec!["body", ""],
        ),
        (
            "card bodies",
            format!("{root}\n\n# a ::\n\nfirst\n\n# b ::\n\nsecond\n"),
            vec!["", "first", "second"],
        ),
        (
            "a code block's own newlines",
            format!("{root}\n\n```\ncode\n```\n\n\n# x ::\n"),
            vec!["```\ncode\n```", ""],
        ),
    ] {
        let doc = decompose(&markdown).unwrap();
        let got: Vec<String> = std::iter::once(doc.document_card())
            .chain(doc.cards())
            .map(|c| c.body_markdown())
            .collect();
        assert_eq!(got, want, "{label}");
    }
}

#[test]
fn the_document_cards_kind_is_its_position() {
    let markdown = "# document :: Test

~~~yaml
$quill: test_quill
~~~

Body content.";

    let doc = decompose(markdown).expect("parses");
    assert_eq!(doc.document_card().kind(), Some("document"));
    assert_eq!(
        doc.document_card().quill().unwrap().name.as_str(),
        "test_quill"
    );

    let emitted = doc.to_markdown();
    assert_eq!(emitted.trim_end(), markdown);

    let reparsed = decompose(&emitted).expect("emitted form re-parses");
    assert_eq!(doc, reparsed);
}

#[test]
fn test_over_nested_body_surfaces_body_import_error_at_its_body() {
    let deep = ">".repeat(crate::error::MAX_NESTING_DEPTH + 1);
    let markdown = format!(
        "~~~yaml\n$quill: test_quill\n~~~\n\n{deep} too deep\n\n\
         # note ::\n\n{deep} too deep\n"
    );
    let diag = decompose(&markdown).unwrap_err().to_diagnostic();
    assert_eq!(diag.code.as_deref(), Some("parse::body_import"));
    assert_eq!(diag.path.as_deref(), Some("document.body"));

    let at_card = markdown.replacen(&deep, &deep[1..], 1);
    let diag = decompose(&at_card).unwrap_err().to_diagnostic();
    assert_eq!(diag.path.as_deref(), Some("cards.note[0].body"));
}

#[test]
fn test_canonical_root_with_kind_round_trips_byte_equal() {
    let canonical = "# document :: Test\n\n~~~yaml\n$quill: test_quill\n~~~\n\nBody.\n\n# note ::\n\n~~~yaml\n$id: widget\nname: Widget\n~~~\n";
    let doc = decompose(canonical).unwrap();
    assert_eq!(doc.to_markdown(), canonical);
}

#[test]
fn test_to_plate_json_with_cards() {
    let markdown = "# Test

~~~yaml
$quill: sample_memo
~~~

Global body.

# indorsement ::

~~~yaml
for: ORG
~~~

Card body here.
";
    let doc = Document::parse(markdown).unwrap().document;
    let json = doc.to_plate_json_gated(true, None);

    let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
    assert_eq!(keys[0], "$quill");
    assert_eq!(json["$quill"], "sample_memo");
    assert_eq!(json["title"]["text"], "Test");
    assert_eq!(json["$body"]["text"], "Global body.");

    let cards = json["$cards"].as_array().unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0]["$kind"], "indorsement");
    assert_eq!(cards[0]["for"], "ORG");
    assert_eq!(cards[0]["$body"]["text"], "Card body here.");
    assert!(doc.cards()[0].id().is_some());
    assert!(
        cards[0].get("$id").is_none(),
        "a card id never reaches the plate"
    );
}

/// The 1-indexed document line carrying `needle`.
fn line_of(markdown: &str, needle: &str) -> u32 {
    markdown
        .lines()
        .position(|l| l.contains(needle))
        .map(|i| i as u32 + 1)
        .unwrap_or_else(|| panic!("`{needle}` is not in the fixture"))
}

/// Whatever sits above the block, and blank lines the fence's trim drops, count
/// toward the line.
#[test]
fn test_yaml_error_location_is_document_absolute() {
    for markdown in [
        "\n\n# Briefing\n\n~~~yaml\n$quill: sample_memo\n\n\nunit: 88th Communications Squadron: Wright-Patterson AFB\n~~~\n\nBody\n",
        "# Briefing\n\n~~~yaml\n\n# leading comment\n\n$quill: sample_memo\n\nunit: 88th Communications Squadron: Wright-Patterson AFB\n~~~\n\nBody\n",
    ] {
        let diag = decompose(markdown).unwrap_err().to_diagnostic();

        assert_eq!(
            diag.code.as_deref(),
            Some("parse::yaml_error_with_location")
        );
        let loc = diag.location.expect("the diagnostic carries a location");
        assert_eq!(loc.file, "input.md");
        assert_eq!(loc.line, line_of(markdown, "88th Communications"));
        assert_eq!(loc.column, 35);
        for position in [
            format!("line {} column {}", loc.line, loc.column),
            format!(":{}:{}", loc.line, loc.column),
        ] {
            assert!(
                diag.message.contains(&position),
                "the message numbers lines as `location` does, `{position}`: {}",
                diag.message
            );
        }
    }
}

#[test]
fn test_yaml_error_in_composable_card_names_the_block() {
    let markdown = "~~~yaml\n$quill: sample_memo\n~~~\n\nBody\n\n# note ::\n\n~~~yaml\n# a comment\nunit: a: b\n~~~\n";
    let diag = decompose(markdown).unwrap_err().to_diagnostic();

    assert!(
        diag.message
            .starts_with("YAML error in the fields block of card 1: "),
        "got: {}",
        diag.message
    );
    assert_eq!(diag.args["blockIndex"], serde_json::json!(1));
    let loc = diag.location.expect("the diagnostic carries a location");
    assert_eq!(loc.line, line_of(markdown, "unit: a: b"));
}

/// The value parse reads a block's root node alone, so text past one that
/// closes on its own line refuses at that text, where it dropped; comments and
/// a `...` may follow it.
#[test]
fn text_past_a_closed_root_value_refuses_at_its_line() {
    for (block, past) in [
        ("{c: note, a: 1}\nb: 2", "b: 2"),
        ("[a]\n# c\n- b", "- b"),
        ("\"note\"\nb: 2", "b: 2"),
        ("{c: note}\n...\n[", "["),
    ] {
        let md = format!("~~~yaml\n$quill: q\n~~~\n\n# note ::\n\n~~~yaml\n{block}\n~~~\n");
        let diag = decompose(&md).unwrap_err().to_diagnostic();
        assert_eq!(
            diag.code.as_deref(),
            Some("parse::yaml_error_with_location"),
            "{block}"
        );
        let loc = diag.location.expect("the refusal carries a location");
        assert_eq!((loc.line, loc.column), (line_of(&md, past), 1), "{block}");
    }

    let md = "~~~yaml\n$quill: q\n~~~\n\n# note ::\n\n~~~yaml\n{b: note, a: 1} # c\n# d\n...\n# e\n~~~\n";
    let doc = decompose(md).expect("comments and an end marker may follow the root");
    assert_eq!(
        doc.cards()[0]
            .payload()
            .get("a")
            .map(|v| v.as_json().clone()),
        Some(serde_json::json!(1))
    );
}

/// `1` and `"1"` are two YAML keys and one field, so a mapping holding both
/// refuses at the second, as a repeated key does.
#[test]
fn two_keys_of_one_text_refuse_at_the_second() {
    for (block, second) in [
        ("1: a\n\"1\": b", "\"1\": b"),
        ("o:\n  2: a\n  '2': b\n  z: 1", "'2': b"),
    ] {
        let md = format!("~~~yaml\n$quill: q\n{block}\n~~~\n");
        let diag = decompose(&md).unwrap_err().to_diagnostic();
        assert_eq!(
            diag.code.as_deref(),
            Some("parse::yaml_error_with_location"),
            "{block}"
        );
        let loc = diag.location.expect("the refusal carries a location");
        assert_eq!(loc.line, line_of(&md, second), "{block}");
    }
}
