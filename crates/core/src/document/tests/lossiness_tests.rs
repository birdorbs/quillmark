use crate::document::{Document, Parsed};

/// Each warning's `(code, path)`.
fn anchors(out: &Parsed) -> Vec<(&str, Option<&str>)> {
    out.warnings
        .iter()
        .map(|w| (w.code.as_deref().unwrap_or(""), w.path.as_deref()))
        .collect()
}

/// Prescan must not record `#`-leading lines inside a literal block as YAML
/// comments: they are the scalar's own text.
#[test]
fn block_scalar_with_markdown_headings_round_trips() {
    let src = "~~~card-yaml\n$quill: q\n$kind: main\nbio: |-\n  ## About me\n\n  - first point\n  Plain line.\nsections:\n  - |-\n    ## First\n    body one\n  - |-\n    ## Second\n    body two\ntitle: Resume\n~~~\n";

    let doc = Document::parse(src).unwrap().document;
    let get = |k: &str| doc.main().payload().get(k).unwrap().as_json();
    assert_eq!(get("bio"), "## About me\n\n- first point\nPlain line.");
    assert_eq!(
        get("sections"),
        &serde_json::json!(["## First\nbody one", "## Second\nbody two"])
    );
    assert_eq!(get("title"), "Resume");

    let emitted = doc.to_markdown();
    let doc2 = Document::parse(&emitted).unwrap().document;
    assert_eq!(doc, doc2, "Got:\n{emitted}");
    assert_eq!(emitted, doc2.to_markdown(), "round-trip must be idempotent");
}

/// A tag keeps its value wherever it sits, and each on a block key warns at its
/// path, a card's rooted at the card's index among all cards.
#[test]
fn a_tag_keeps_its_value_and_warns_at_its_path() {
    let src = "~~~card-yaml\n$quill: q\n$kind: main\n\
               subject: !custom Example # string\n\
               recipient: !custom # array<string>\n  - Mr. John Doe\n\
               bare: !custom\n\
               addr:\n  street: !custom Main\n  city: Springfield\n\
               x: !custom {a: 1}\n\
               to:\n  - name: !custom Jane\n    rank: Capt\n~~~\n\n\
               ~~~card-yaml\n$kind: intro\n~~~\n\n\
               ~~~card-yaml\n$kind: note\nsubject: !custom Example\n~~~\n";
    let out = Document::parse(src).unwrap();
    let get = |k: &str| {
        out.document
            .main()
            .payload()
            .get(k)
            .unwrap()
            .as_json()
            .clone()
    };
    assert_eq!(get("subject"), "Example");
    assert_eq!(get("recipient"), serde_json::json!(["Mr. John Doe"]));
    assert_eq!(get("bare"), serde_json::Value::Null);
    assert_eq!(
        get("addr"),
        serde_json::json!({"street": "Main", "city": "Springfield"})
    );
    assert_eq!(get("x"), serde_json::json!({"a": 1}));
    assert_eq!(
        get("to"),
        serde_json::json!([{"name": "Jane", "rank": "Capt"}])
    );
    assert_eq!(
        out.document.cards()[1]
            .payload()
            .get("subject")
            .unwrap()
            .as_json(),
        "Example"
    );
    let tagged = [
        "main.subject",
        "main.recipient",
        "main.bare",
        "main.addr.street",
        "main.x",
        "main.to[0].name",
        "cards.note[1].subject",
    ];
    assert_eq!(
        anchors(&out),
        tagged.map(|path| ("parse::unsupported_yaml_tag", Some(path)))
    );

    let md = out.document.to_markdown();
    assert!(!md.contains("!custom"), "{md}");
    assert!(md.contains("subject: Example # string\n"), "{md}");
    let again = Document::parse(&md).unwrap();
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.document, out.document, "{md}");
}

/// What a body's import drops warns at that body's path, after its card's tag
/// warnings and in card order, one diagnostic per construct with its count.
#[test]
fn a_body_import_warns_per_dropped_construct_at_the_body() {
    let src = "~~~\n$quill: q\n$kind: main\nfrom: !t A\n~~~\n\n\
               <div align=\"center\">\n| a | b |\n|---|---|\n</div>\n\
               <span>one</span> <span>two</span>\n\n\
               ~~~\n$kind: note\nto: !t B\n~~~\n\ntext <kbd>K</kbd>\n";
    let out = Document::parse(src).unwrap();
    assert_eq!(
        anchors(&out),
        [
            ("parse::unsupported_yaml_tag", Some("main.from")),
            ("parse::dropped_construct", Some("main.body")),
            ("parse::dropped_construct", Some("main.body")),
            ("parse::unsupported_yaml_tag", Some("cards.note[0].to")),
            ("parse::dropped_construct", Some("cards.note[0].body")),
        ]
    );
    let args: Vec<_> = out
        .warnings
        .iter()
        .filter(|w| w.code.as_deref() == Some("parse::dropped_construct"))
        .map(|w| (w.args["construct"].clone(), w.args["count"].clone()))
        .collect();
    assert_eq!(
        args,
        [
            (serde_json::json!("div"), serde_json::json!(1)),
            (serde_json::json!("span"), serde_json::json!(2)),
            (serde_json::json!("kbd"), serde_json::json!(1)),
        ]
    );
    assert!(
        out.warnings
            .iter()
            .all(|w| w.severity == crate::error::Severity::Warning)
    );
}

/// A comment trailing a line that continues a flow collection or a quoted
/// scalar is the trailer of the key or item the value belongs to, or, when a
/// comment already sits on that line or inside the value, a comment on its own
/// line after the value.
#[test]
fn a_comment_on_a_continuation_line_stays_with_its_value() {
    let cases = [
        (
            "recipient:\n  addr: {street: Main St,\n    city: Anytown}  # verified\n  name: Jo\n",
            "  addr: # verified\n",
        ),
        ("rows:\n  - {a: 1,\n     b: 2}  # c\n", "  - a: 1 # c\n"),
        (
            "$ext:\n  og: {title: T,\n    url: http://x}  # c\n",
            "  og: # c\n",
        ),
        (
            "memo:\n  note: \"Reply by Friday,\n    see: attached\"  # from Jo\n",
            "  note: \"Reply by Friday, see: attached\" # from Jo\n",
        ),
        ("x: [1,\n  2]  # c\n", "x: # c\n"),
        (
            "m:\n  x: {a: 1, # first\n    b: 2} # second\n  y: 4\n",
            "  x: # first\n    a: 1\n    b: 2\n  # second\n",
        ),
        (
            "rows:\n  - k0: [1, # a\n      2] # b\n    k1: x\n  - k2: z\n",
            "  - k0: # a\n      - 1\n      - 2\n    # b\n    k1: x\n",
        ),
        (
            "m:\n  x: [1,\n    # mid\n    2] # c\n  y: 4\n",
            "  x:\n    - 1\n    - 2\n  # mid\n  # c\n",
        ),
    ];
    for (fields, emitted) in cases {
        let src = format!("~~~card-yaml\n$quill: q\n$kind: main\n{fields}~~~\n");
        let doc = Document::parse(&src).unwrap().document;
        let md = doc.to_markdown();
        assert!(md.contains(emitted), "Source:\n{src}\nGot:\n{md}");
        assert_eq!(Document::parse(&md).unwrap().document, doc, "{md}");
    }
}

/// A plain scalar on the lines below its key holds no comment: one under it,
/// or between the key and it, sits after the key's value.
#[test]
fn a_comment_under_a_scalar_below_its_key_follows_the_value() {
    let cases = [
        "k:\n  some text\n  # c\nn: 1\n",
        "k: !t\n  some text\n  # c\nn: 1\n",
        "rows:\n  -\n    some text\n    # c\n  - b\n",
        "k:\n  [1, # c\n  2]\nn: 1\n",
        "rows:\n  - k:\n      some text # c\n  - b\n",
    ];
    for fields in cases {
        let src = format!("~~~card-yaml\n$quill: q\n$kind: main\n{fields}~~~\n");
        let doc = Document::parse(&src).unwrap().document;
        let md = doc.to_markdown();
        assert!(md.contains("# c\n"), "Source:\n{src}\nGot:\n{md}");
        assert_eq!(Document::parse(&md).unwrap().document, doc, "{md}");
    }
}

/// An alias key is its anchored scalar's text, so the comments and tags under
/// it keep their paths, and at the top level its field keeps its place and its
/// trailer.
#[test]
fn an_alias_key_holds_its_comments_and_tags() {
    let src = "~~~card-yaml\n$quill: q\n$kind: main\n\
               a: &x foo\n\
               o:\n  *x :\n    # c\n    s: !t 1\n\
               *x : 1 # t\n\
               b: 2\n~~~\n";
    let out = Document::parse(src).unwrap();
    assert_eq!(
        anchors(&out),
        [("parse::unsupported_yaml_tag", Some("main.o.foo.s"))]
    );
    let md = out.document.to_markdown();
    assert!(
        md.contains("o:\n  foo:\n    # c\n    s: 1\nfoo: 1 # t\nb: 2\n"),
        "{md}"
    );
    assert_eq!(Document::parse(&md).unwrap().document, out.document, "{md}");
}

/// A line holding only white space before the closing fence is no value, so
/// it ends the block as a blank line does, a no-break space included.
#[test]
fn a_last_line_of_only_white_space_ends_the_block() {
    let doc = Document::parse(
        "~~~\n$quill: q\ntitle: Hi\n\u{a0}\n~~~\n\n~~~\n$kind: note\nname: a\u{a0}\n\u{a0} \n\u{3000}\n~~~\n",
    )
    .unwrap()
    .document;
    assert_eq!(
        doc.main().payload().get("title").unwrap().as_str(),
        Some("Hi")
    );
    assert_eq!(
        doc.cards()[0].payload().get("name").unwrap().as_str(),
        Some("a\u{a0}")
    );
}

/// Each comment keeps the container and slot the YAML gives it, whatever the
/// spelling's indentation: a sequence at its key's column, a comment indented
/// less than its block, a compact nested sequence, a continuation line.
#[test]
fn a_comment_keeps_its_slot_under_any_indentation() {
    let cases = [
        (
            "to:\n# lead\n- name: a # c1\n  # inner\n  rank: 1\n- name: b\n",
            "to:\n  # lead\n  - name: a # c1\n    # inner\n    rank: 1\n  - name: b\n",
        ),
        (
            "o:\n  k:\n  - a # c\n  - b\n  j: 1\n",
            "o:\n  k:\n    - a # c\n    - b\n  j: 1\n",
        ),
        (
            "classification:\n  value: CUI\n# note\n  controlled_by: SAF/AA # tail\n  other: 1\n",
            "classification:\n  value: CUI\n  # note\n  controlled_by: SAF/AA # tail\n  other: 1\n",
        ),
        (
            "l:\n  - - x # c1\n    - w # c2\n  - - z # c3\n",
            "l:\n  -\n    - x # c1\n    - w # c2\n  -\n    - z # c3\n",
        ),
        (
            "note: first\n  key:value # z\n",
            "note: first key:value # z\n",
        ),
        (
            "to:\n- a\n- b\n# about next\nnext: 1\n",
            "to:\n  - a\n  - b\n# about next\nnext: 1\n",
        ),
    ];
    for (fields, emitted) in cases {
        let src = format!("~~~card-yaml\n$quill: q\n$kind: main\n{fields}~~~\n");
        let doc = Document::parse(&src)
            .unwrap_or_else(|e| panic!("{src}\n{e}"))
            .document;
        let md = doc.to_markdown();
        assert!(md.contains(emitted), "Source:\n{src}\nGot:\n{md}");
        assert_eq!(Document::parse(&md).unwrap().document, doc, "{md}");
    }
}

/// Comments under key paths past the prescan's budget refuse the block.
#[test]
fn comments_past_the_path_budget_refuse_the_block() {
    let long = "k".repeat(1000);
    let mut fields = String::new();
    for depth in 0..8 {
        fields.push_str(&format!("{}{long}{depth}:\n", " ".repeat(depth * 2)));
    }
    fields.push_str(&format!("{}x: 1\n", " ".repeat(16)));
    fields.push_str(&format!("{}#\n", " ".repeat(16)).repeat(2000));
    let src = format!("~~~card-yaml\n$quill: q\n$kind: main\n{fields}~~~\n");
    let err = Document::parse(&src).expect_err("over the budget");
    assert_eq!(err.code(), "parse::invalid_structure");
}

#[test]
fn crlf_input_parses_as_its_lf_twin() {
    let lf = "~~~card-yaml\n$quill: q\n$kind: main\n# note\nx: # trailing\ny: keep\n~~~\n\nBody.\n";
    let lf_out = Document::parse(lf).unwrap();

    for crlf in [lf.replace('\n', "\r\n"), lf.replacen('\n', "\r\n", 3)] {
        let crlf_out = Document::parse(&crlf).unwrap();
        assert!(
            crlf_out.warnings.is_empty(),
            "CRLF input must parse without warnings; got: {:?}",
            crlf_out.warnings
        );
        assert_eq!(
            crlf_out.document, lf_out.document,
            "CRLF and LF input must parse to the same document"
        );
    }
}

/// The field grammar admits `null` in any letter case, and `null`, `Null` and
/// `NULL` are keys YAML reads as no key unless quoted.
#[test]
fn a_field_named_null_round_trips() {
    let src = "~~~card-yaml\n$quill: q\n$kind: main\n\"null\": x\n\"NULL\": y\n~~~\n";
    let emitted = Document::parse(src).unwrap().document.to_markdown();
    let back = Document::parse(&emitted)
        .unwrap_or_else(|e| panic!("{e:?}\n{emitted}"))
        .document;
    for (key, value) in [("null", "x"), ("NULL", "y")] {
        assert_eq!(
            back.main().payload().get(key).and_then(|v| v.as_str()),
            Some(value)
        );
    }
}
