use crate::document::{Document, Parsed, Target};
use crate::error::Diagnostic;

const ROOT: &str = "~~~yaml\n$quill: q\n~~~\n";

fn parsed(markdown: &str) -> Parsed {
    Document::parse(markdown).unwrap_or_else(|e| panic!("{markdown}\n{e}"))
}

fn refused(markdown: &str) -> Diagnostic {
    let e = Document::parse(markdown).expect_err(markdown);
    e.to_diagnostic()
}

/// `doc` with no card holding the id its parse minted.
fn unnamed(mut doc: Document) -> Document {
    for card in doc.cards_vec_mut() {
        card.payload_mut().remove_id();
    }
    doc
}

/// Each warning's code and path.
fn warned(parsed: &Parsed) -> Vec<(&str, &str)> {
    let warnings = parsed.warnings.iter();
    warnings
        .map(|w| (w.code.as_deref().unwrap(), w.path.as_deref().unwrap_or("")))
        .collect()
}

#[test]
fn a_document_and_a_card_open_with_a_title_line_and_fields() {
    let markdown = "\
# document :: The *Printer* Chronicles

~~~yaml
$quill: book
author: Dwight Space
~~~

A paper jam.

# chapter :: The Long Night

~~~yaml
speaker: Orby
~~~

## A wider door

# note ::

Bare.

# chapter :: Dawn :: again
";
    let parsed = parsed(markdown);
    assert_eq!(warned(&parsed), []);
    let doc = parsed.document;
    let title = |i: usize| doc.cards()[i].title_markdown();
    assert_eq!(
        doc.document_card().title_markdown().as_deref(),
        Some("The *Printer* Chronicles")
    );
    assert_eq!(doc.document_card().kind(), Some("document"));
    assert_eq!(title(0).as_deref(), Some("The Long Night"));
    assert_eq!(title(1), None);
    assert_eq!(title(2).as_deref(), Some("Dawn :: again"));
    assert_eq!(
        doc.cards()[0].payload().get("speaker").unwrap().as_str(),
        Some("Orby")
    );
    assert_eq!(doc.cards()[0].body_markdown(), "## A wider door");
    assert_eq!(doc.cards()[1].body_markdown(), "Bare.");
    let written = doc.to_markdown();
    assert_eq!(Document::parse(&written).unwrap().document, doc);
    assert_eq!(
        unnamed(doc).to_markdown(),
        markdown.replace("Dawn :: again", r"Dawn \:: again")
    );
}

/// A bare `# title` and an underlined one read as the document card's line
/// does, and are written as it; an untitled document card writes no line.
#[test]
fn the_document_card_is_titled_by_its_line_or_a_bare_heading() {
    let canon = format!("# document :: Rust \\:: Paths\n\n{ROOT}");
    for line in [
        "# document :: Rust :: Paths",
        "# document :: Rust \\:: Paths",
        "# Rust \\:: Paths",
        "Rust \\:: Paths\n===",
    ] {
        let parsed = parsed(&format!("{line}\n\n{ROOT}"));
        assert_eq!(warned(&parsed), [], "{line}");
        assert_eq!(parsed.document.to_markdown(), canon, "{line}");
    }
    for line in ["", "#\n\n", "# document ::\n\n"] {
        let parsed = parsed(&format!("{line}{ROOT}"));
        assert_eq!(warned(&parsed), [], "{line}");
        assert_eq!(parsed.document.to_markdown(), ROOT, "{line}");
    }
}

/// The `yaml` fence of either character holds fields, a blank line above it or
/// none, and so does a bare `~~~`.
#[test]
fn every_fields_fence_reads_alike() {
    let doc = |open: &str, close: &str, gap: &str| {
        parsed(&format!(
            "# Hi\n{gap}{open}\n$quill: q\n{close}\n\nBody.\n# note :: N\n{gap}{open}\nname: Widget\n{close}\nCard body.\n"
        ))
        .document
    };
    let bare = doc("~~~yaml", "~~~", "\n");
    assert_eq!(bare.cards()[0].payload().len(), 2);
    for (open, close) in [
        ("~~~", "~~~"),
        ("~~~YAML", "~~~"),
        ("~~~ yml ", "~~~"),
        ("~~~~yaml", "~~~~~"),
        ("```yaml", "```"),
        ("````yaml", "````"),
    ] {
        for gap in ["", "\n", "\n\n"] {
            assert_eq!(doc(open, close, gap), bare, "{open:?} / {close:?}");
        }
    }
}

/// A title is its line's text: an underlined one, a closing run of `#`s, and
/// what would open a block elsewhere.
#[test]
fn a_title_line_reads_as_one_line_of_text() {
    for (line, title) in [
        ("The Long\nNight\n===", "The Long Night"),
        ("# 1. One #", "1. One"),
        ("# a \\#", "a #"),
        ("#   - item  ", "- item"),
        ("  # indented", "indented"),
        ("# Rust \\:: paths", "Rust :: paths"),
    ] {
        let doc = parsed(&format!("{line}\n\n{ROOT}")).document;
        assert_eq!(doc.document_card().title().unwrap().text, title, "{line:?}");
    }
    for blank in ["#", "# ##", ""] {
        assert_eq!(
            parsed(&format!("{blank}\n{ROOT}"))
                .document
                .document_card()
                .title(),
            None
        );
    }
}

#[test]
fn what_a_title_line_does_not_take_drops_and_warns() {
    let parsed = parsed(&format!(
        "# Hi {{#top}}\n\n{ROOT}\n# note :: N {{#n .unnumbered}}\n"
    ));
    assert_eq!(
        warned(&parsed),
        [
            ("parse::card_line_label", "document.title"),
            ("parse::card_line_label", "cards.note[0].title")
        ]
    );
    let doc = parsed.document;
    assert_eq!(doc.document_card().title().unwrap().text, "Hi");
    assert_eq!(doc.cards()[0].title().unwrap().text, "N");
    assert_eq!(doc.cards()[0].label(), Some("n"));
    assert_eq!(doc.document_card().label(), None);
}

/// A `title` in a block is read, and warned, and a `#` line's wins over it.
#[test]
fn a_title_in_a_block_yields_to_its_line() {
    let read = |line: &str, value: &str| {
        let parsed = parsed(&format!(
            "{ROOT}\n# note ::{line}\n\n~~~yaml\ntitle: {value}\n~~~\n"
        ));
        assert_eq!(
            warned(&parsed),
            [("parse::title_in_block", "cards.note[0].title")]
        );
        let card = &parsed.document.cards()[0];
        assert!(
            card.payload()
                .items()
                .iter()
                .all(|item| !matches!(item, crate::document::PayloadItem::Field { .. }))
        );
        (
            card.title().unwrap().text,
            parsed.warnings[0].hint.clone().unwrap(),
        )
    };
    let (title, hint) = read("", "Block");
    assert_eq!(title, "Block");
    assert!(hint.contains("`# note :: Block`"), "{hint}");
    for (value, title, line) in [
        ("a *b*", "a b", "a *b*"),
        ("'a :: b'", "a :: b", r"a \:: b"),
        ("2 * 3 * 4", "2 * 3 * 4", r"2 \* 3 \* 4"),
        ("|\n  a *b*", "a b", "a *b*"),
        ("'C #'", "C #", r"C \#"),
        ("'##'", "##", r"#\#"),
    ] {
        let (text, hint) = read("", value);
        assert_eq!(text, title);
        assert!(hint.contains(&format!("`# note :: {line}`")), "{hint}");
    }
    for value in ["Block", "[a, b]"] {
        let (title, hint) = read(" Line", value);
        assert_eq!(title, "Line");
        assert_eq!(hint, "Remove `title` from the block.");
    }
    let blank = parsed("~~~yaml\n$quill: q\ntitle:\n~~~\n");
    assert_eq!(
        warned(&blank),
        [("parse::title_in_block", "document.title")]
    );
    assert!(blank.warnings[0].message.contains("blank"));

    let kept = parsed(&format!(
        "{ROOT}\n# note ::\n\n~~~yaml\ntitle: [a, b]\n~~~\n"
    ));
    assert_eq!(
        warned(&kept),
        [("parse::title_in_block", "cards.note[0].title")]
    );
    let card = &kept.document.cards()[0];
    assert_eq!(card.title(), None);
    assert!(card.payload().get("title").is_some());
}

/// A `title` in a block reads as it would on its `#` line: the same content, the
/// same warnings for what one line cannot hold, and written back on that line.
#[test]
fn a_title_in_a_block_reads_as_on_its_line() {
    for title in [
        "a *b*",
        "1. One",
        "x {#y}",
        r"Vec\<T>",
        "![Orby](orby.png) *at* work",
        "Why $$E = mc^2$$ holds",
        "&amp; R&D",
        r"C \#",
    ] {
        let line = parsed(&format!(
            "{ROOT}\n# note :: {title}\n\n~~~yaml\nx: 1\n~~~\n"
        ));
        let block = parsed(&format!(
            "{ROOT}\n# note ::\n\n~~~yaml\ntitle: '{title}'\nx: 1\n~~~\n"
        ));
        let mut warnings = warned(&block);
        assert_eq!(
            warnings.pop(),
            Some(("parse::title_in_block", "cards.note[0].title")),
            "{title}"
        );
        assert_eq!(warnings, warned(&line), "{title}");
        let (line, block) = (unnamed(line.document), unnamed(block.document));
        assert_eq!(line, block, "{title}");
        assert_eq!(line.to_markdown(), block.to_markdown());
    }

    let source = "~~~yaml\n# which\n$quill: q # pinned\ntitle: T\n# why\nx: 1\n~~~\n";
    assert_eq!(
        parsed(source).document.to_markdown(),
        "# document :: T\n\n~~~yaml\n# which\n$quill: q # pinned\n# why\nx: 1\n~~~\n"
    );
}

/// What one line cannot hold stays in a title as words, and warns.
#[test]
fn a_title_line_keeps_an_image_and_an_equation_as_words() {
    for (line, title, construct) in [
        ("![Orby](orby.png) *at* work", "Orby at work", "image"),
        ("Why $$E = mc^2$$ holds", "Why $$E = mc^2$$ holds", "math"),
        ("![Orby](orby.png)", "Orby", "image"),
        ("$$x$$", "$$x$$", "math"),
        ("$$x$$ tail", "$$x$$ tail", "math"),
    ] {
        let parsed = parsed(&format!(
            "# {line}\n\n~~~yaml\n$quill: q\ntitle: Block\n~~~\n\n# note :: {line}\n"
        ));
        let dropped = "parse::dropped_construct";
        assert_eq!(
            warned(&parsed),
            [
                (dropped, "document.title"),
                ("parse::title_in_block", "document.title"),
                (dropped, "cards.note[0].title"),
            ]
        );
        assert_eq!(parsed.warnings[0].args["construct"], construct);
        let doc = parsed.document;
        assert_eq!(doc.document_card().title().unwrap().text, title);
        assert_eq!(doc.cards()[0].title().unwrap().text, title);
        let again = Document::parse(&doc.to_markdown()).unwrap();
        assert_eq!(warned(&again), [], "{}", doc.to_markdown());
        assert_eq!(again.document.to_markdown(), doc.to_markdown());
    }

    let marked = parsed(&format!(
        "# [![Orby](o.png)](https://birdorbs.example/) **![Sun](s.png)** ![](t.png)$x$\n\n{ROOT}"
    ));
    assert_eq!(
        marked.document.document_card().title_markdown().unwrap(),
        "[Orby](https://birdorbs.example/) **Sun** $x$"
    );

    let blank = parsed("# ![](orby.png)\n\n~~~yaml\n$quill: q\ntitle: Block\n~~~\n");
    assert_eq!(
        blank.document.document_card().title().unwrap().text,
        "Block"
    );
}

/// A heading that is no title and no card is text, and warns where it is
/// written like a card.
#[test]
fn a_misplaced_heading_stays_text_and_warns() {
    let first = |text: &str| {
        let parsed = parsed(&format!("{ROOT}\n{text}\n"));
        assert_eq!(parsed.document.cards().len(), 0, "{text:?}");
        let hints = parsed.warnings.iter().map(|w| w.hint.clone().unwrap());
        let codes = warned(&parsed)
            .into_iter()
            .map(|(code, _)| code.to_string());
        codes.zip(hints).next()
    };
    for text in [
        "## finding :: X",
        " # finding :: X",
        "- # finding :: X",
        "finding :: X\n===",
        "finding :: X\n---",
    ] {
        let (code, hint) = first(text).unwrap_or_else(|| panic!("{text:?}"));
        assert_eq!(code, "parse::card_line_too_deep", "{text:?}");
        assert!(hint.contains("`# finding :: X`"), "{hint}");
    }
    for text in [
        "# Findings",
        "Findings\n===",
        "> # Findings",
        "- # Findings",
        "## Findings",
        "## Rust :: paths",
        "## finding \\:: X",
        "#hash",
        "```\n# x\n```",
    ] {
        assert_eq!(first(text), None, "{text:?}");
    }

    let after = parsed(&format!("# T\n\n{ROOT}\n# note ::\n\n# Findings\n"));
    assert_eq!(warned(&after), []);
    assert_eq!(after.document.cards().len(), 1);
}

#[test]
fn a_card_line_of_no_possible_kind_is_refused_with_its_escape() {
    for (line, escape) in [
        ("# Rust :: Paths", "`# document :: Rust :: Paths`"),
        ("# main :: X", "`# document :: X`"),
    ] {
        let diag = refused(&format!("{line}\n\n{ROOT}"));
        assert_eq!(diag.code.as_deref(), Some("parse::invalid_structure"));
        assert_eq!(diag.location.unwrap().line, 1);
        let hint = diag.hint.unwrap();
        assert!(hint.contains(escape), "{hint}");
    }
    for (line, escape) in [
        ("# Chapter :: X", "`# Chapter \\:: X`"),
        ("# main ::", "`# main \\::`"),
        ("# document :: X", "`# document \\:: X`"),
        ("# 2nd :: X", "`# 2nd \\:: X`"),
    ] {
        let diag = refused(&format!("{ROOT}\n{line}\n"));
        assert_eq!(diag.code.as_deref(), Some("parse::invalid_structure"));
        assert_eq!(diag.location.unwrap().line, 5);
        let hint = diag.hint.unwrap();
        assert!(hint.contains(escape), "{hint}");
    }

    let diag = refused(&format!("# note :: X\n\n{ROOT}"));
    assert!(
        diag.message.contains("`# document :: note :: X`"),
        "{}",
        diag.message
    );
}

/// A `~~~` block that declares `$kind` is refused wherever it stands, with the
/// line to write; a backtick sample of one is code.
#[test]
fn a_block_naming_its_kind_is_refused_with_the_line_to_write() {
    for (markdown, line, write) in [
        (
            "~~~\n$quill: q\n$kind: main\ntitle: Hi\n~~~\n".to_string(),
            1,
            "`# document :: Hi`",
        ),
        (
            format!("{ROOT}\n~~~card-yaml\n$kind: finding\ntitle: \"SQL injection\"\n~~~\n"),
            5,
            "`# finding :: SQL injection`",
        ),
        (
            format!("{ROOT}\nText.\n~~~\n$kind: finding\n~~~\n"),
            6,
            "`# finding ::`",
        ),
        (
            format!("{ROOT}\n# note :: N\n\n```yaml\n$kind: finding\n```\n"),
            7,
            "`# finding ::`",
        ),
        (
            format!("{ROOT}\n# note :: N\n\n~~~yaml\n\"$kind\": finding\n~~~\n"),
            7,
            "`# finding ::`",
        ),
    ] {
        let diag = refused(&markdown);
        assert_eq!(diag.code.as_deref(), Some("parse::kind_in_block"));
        assert_eq!(diag.location.unwrap().line, line, "{markdown}");
        let hint = diag.hint.unwrap();
        assert!(hint.contains(write) && hint.contains("```yaml"), "{hint}");
    }
    let sample = parsed(&format!("{ROOT}\nText.\n\n```yaml\n$kind: finding\n```\n"));
    assert_eq!(warned(&sample), []);
    let below = parsed(&format!(
        "{ROOT}\n~~~\ncode\n ~~~\n\n```\n$kind: finding\n```\n"
    ));
    assert_eq!(warned(&below), []);

    let diag = refused("~~~yaml\n$quill: q\n$title: T\n~~~\n");
    assert_eq!(diag.code.as_deref(), Some("parse::invalid_structure"));
    assert_eq!(diag.location.unwrap().line, 1);
}

/// A `~~~` block under no card's line is code, and warns where it could hold
/// fields.
#[test]
fn an_unattached_block_is_code() {
    let body = |block: &str| {
        let parsed = parsed(&format!("{ROOT}\n## Findings\n\n{block}\n"));
        let codes: Vec<_> = warned(&parsed).iter().map(|(c, _)| c.to_string()).collect();
        assert!(parsed.document.cards().is_empty());
        (parsed.document.document_card().body_markdown(), codes)
    };
    let unattached = ["parse::unattached_block".to_string()];
    for block in ["~~~\nseverity: high\n~~~", "~~~yaml\n- a\n~~~"] {
        let (text, codes) = body(block);
        assert!(text.contains("```"), "{text}");
        assert_eq!(codes, unattached);
    }
    for block in [
        "~~~python\nprint()\n~~~",
        "```yaml\na: 1\n```",
        "- x\n\n  ~~~\n  a\n  ~~~",
        "~~~\na < b\n~~~",
        "~~~\n~~~",
    ] {
        assert_eq!(body(block).1, [""; 0], "{block:?}");
    }
    assert_eq!(body("~~~yaml\nstray").1, ["parse::unclosed_code_block"]);
}

/// A stored body may hold a level-one heading, and none it writes as a plain `#`
/// reads back as a title, a card or a card's fields.
#[test]
fn a_level_one_heading_in_a_body_reads_back_as_text() {
    use quillmark_content::model::{BlockKind, Content};
    let bodies = [
        "# rich \\:: T",
        "# rich \\::",
        "# Rich \\:: T",
        "# two words :: T",
        "# Findings",
        "# rich \\:: T\n\n```yaml\nstate: x\n```",
        "# Findings\n\n```yaml\n$quill: q\n```",
        "# Findings\n\n## Two\n\n###### Six",
        "#",
        "# ends \\#",
        "# ends ::",
        "# {#sec:x}",
        "> # rich \\:: T\n>\n> - # Findings",
    ];
    for body in bodies {
        let content = quillmark_content::markdown::from_markdown(body);
        let content: Content = content.unwrap().content;
        let level = BlockKind::heading(1);
        assert!(body.contains('{') || content.blocks.iter().any(|b| b.kind == level));
        for root in ["", "# T\n\n"] {
            let source = format!("{root}{ROOT}\n# note ::\n");
            let mut doc = unnamed(parsed(&source).document);
            let _ = doc
                .document_card_mut()
                .replace(Target::Body, &content, None)
                .unwrap();
            doc.cards_vec_mut()[0].set_body(content.clone());
            let written = doc.to_markdown();
            let read = unnamed(parsed(&written).document);
            assert_eq!(read, doc, "{written}");
            assert_eq!(read.to_markdown(), written);
        }
    }
}

/// What stands where a card's fields would, and opens as no fields do, is text
/// and warns with the edit.
#[test]
fn a_near_fields_block_under_a_card_line_warns() {
    let under = |block: &str| {
        let parsed = parsed(&format!("{ROOT}\n# note :: N\n\n{block}\n"));
        assert!(parsed.document.cards()[0].payload().get("a").is_none());
        let warnings = parsed.warnings.into_iter();
        let warnings = warnings.filter(|w| w.code.as_deref() == Some("parse::unattached_block"));
        warnings.map(|w| w.hint.unwrap()).collect::<Vec<_>>()
    };
    for (block, edit) in [
        ("~~~card-yaml\na: 1\n~~~", "`~~~yaml`"),
        ("~~~yaml title=x\na: 1\n~~~", "`~~~yaml`"),
        (" ~~~yaml\na: 1\n~~~", "`~~~yaml`"),
        ("---\na: 1\n---", "`~~~yaml`"),
        ("~~~yaml\na: 1\n ~~~", "closing `~~~`"),
    ] {
        let hints = under(block);
        assert_eq!(hints.len(), 1, "{block:?} {hints:?}");
        assert!(hints[0].contains(edit), "{hints:?}");
    }
    for block in [
        "~~~python\na: 1\n~~~",
        "---\n\na: 1\n\n---",
        "---\nwords\n---",
        "Text.\n\n---\na: 1\n---",
    ] {
        assert_eq!(under(block), [""; 0], "{block:?}");
    }
}

/// A heading that nearly opens a card says what a card's line looks like.
#[test]
fn a_near_card_line_warns_with_its_form() {
    for line in ["# two words :: T", "# :: T", "# **note** :: T"] {
        let parsed = parsed(&format!("{ROOT}\n{line}\n"));
        assert_eq!(warned(&parsed), [("parse::stray_heading", "document.body")]);
        let hint = parsed.warnings[0].hint.as_deref().unwrap();
        assert!(hint.contains("`# <kind> :: <title>`"), "{hint}");
    }
}

/// A `#` line in an HTML block is HTML, as CommonMark reads it, but for one
/// under a `qm-*` tag, whose contents are markdown.
#[test]
fn html_shields_a_card_line() {
    for (html, cards) in [
        ("<!--\n\n# note :: N\n\n-->", 0),
        ("<!--\n# note :: N -->", 0),
        ("<!-- todo\n\n# note :: N\n\n# note :: M", 0),
        ("<div>\n# note :: N\n</div>", 0),
        ("<div>\n# note :: N", 0),
        ("<main> x\n# note :: N", 0),
        ("<document> x\n# note :: N", 1),
        ("- <!--\n  x\n# note :: N", 1),
        ("<div>\n\n# note :: N\n\n</div>", 1),
        ("<!-- x -->\n# note :: N", 1),
        ("<qm-columns>\n# note :: N", 1),
        ("<QM-KEEP>\n# note :: N", 1),
        ("<qm-x/>\n# note :: N", 0),
        ("\u{a0}\n# note :: N", 1),
    ] {
        let parsed = parsed(&format!("{ROOT}\n{html}\n"));
        assert_eq!(parsed.document.cards().len(), cards, "{html}");
        let hides = |w: &&Diagnostic| w.code.as_deref() == Some("parse::card_in_html");
        let hidden = parsed.warnings.iter().filter(hides).count();
        assert_eq!(hidden, 1 - cards, "{html} {:?}", parsed.warnings);
    }
}

/// A line that shows nothing parts no `#` line from its fields.
#[test]
fn a_no_break_space_line_parts_no_fields_from_their_line() {
    let doc = parsed("\u{a0}\n# T\n\u{a0}\n~~~yaml\n$quill: q\n~~~\n").document;
    assert_eq!(doc.document_card().title().unwrap().text, "T");
    assert_eq!(warned(&parsed(&format!("\u{a0}\n{ROOT}"))), []);
}

/// The seconds `run` takes, at its best of three.
fn seconds(run: impl Fn()) -> f64 {
    let once = || {
        let start = std::time::Instant::now();
        run();
        start.elapsed().as_secs_f64()
    };
    (0..3).map(|_| once()).fold(f64::MAX, f64::min)
}

/// Every block costs the scan its own length, closed or not.
#[test]
fn blocks_scan_in_linear_time() {
    for block in [
        "# note ::\n~~~yaml\na: 1\n~~~\n",
        "# note ::\n~~~yaml\na\n ~~~\n",
        "~~~\na\n ~~~\n",
        "# note ::\n---\na: 1\n",
        "# note ::\n~~~yaml\na: 1\n",
        "<!--\n# note ::\n",
    ] {
        let time = |n: usize| {
            let markdown = format!("{ROOT}{}", block.repeat(n));
            seconds(|| drop(super::super::fences::scan_sections(&markdown)))
        };
        let (small, large) = (time(200), time(3200));
        assert!(large < small * 64.0, "{block:?}: {small} {large}");
    }
}

/// So does everything a title's line holds.
#[test]
fn a_title_line_reads_in_linear_time() {
    for unit in ["[![a](b.png)](c) ", "![a](b.png) ", "$$a$$ y "] {
        let time = |n: usize| {
            let markdown = format!("{ROOT}\n# note :: {}\n", unit.repeat(n));
            seconds(|| drop(Document::parse(&markdown)))
        };
        let (small, large) = (time(100), time(1600));
        assert!(large < small * 64.0, "{unit:?}: {small} {large}");
    }
}

/// Text that opens with code its card would read as fields follows an empty
/// block, and a field holding a fence sits in a longer one.
#[test]
fn the_writer_keeps_code_and_fields_apart() {
    let source = format!("{ROOT}\n# note ::\n\n~~~yaml\n~~~\n\n```yaml\na: 1\n```\n");
    let doc = unnamed(parsed(&source).document);
    assert!(doc.cards()[0].payload().is_empty());
    assert_eq!(doc.to_markdown(), source);

    let source = "~~~~yaml\n$quill: q\nnote: |-\n  ~~~\n  code\n  ~~~\n~~~~\n";
    let doc = parsed(source).document;
    assert_eq!(doc.to_markdown(), source);
}

/// Every title reads back from the line it is written on.
#[test]
fn a_titles_line_reads_back() {
    for text in [
        "note :: X",
        "a *b* `c` <d> $e$",
        "1. one",
        "# one #",
        "- x",
        "ends in a backslash \\",
        "{#label}",
        "~~~",
        "a | b & c",
    ] {
        let mut doc = parsed(&format!("{ROOT}\n# note ::\n")).document;
        let title = quillmark_content::markdown::from_plaintext(text);
        for card in 0..2 {
            let replace = |mut card: crate::document::CardMut<'_>| {
                card.replace(crate::document::Target::Title, &title, None)
                    .unwrap();
            };
            match card {
                0 => replace(doc.document_card_mut()),
                _ => replace(doc.card_mut(0).unwrap()),
            }
        }
        let written = doc.to_markdown();
        let read = parsed(&written);
        assert_eq!(warned(&read), [], "{written}");
        assert_eq!(
            read.document.document_card().title().unwrap().text,
            text,
            "{written}"
        );
        assert_eq!(read.document.cards()[0].title().unwrap().text, text);
        assert_eq!(read.document.to_markdown(), written);
    }
}
