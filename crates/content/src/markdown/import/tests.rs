pub(crate) mod generate;
mod properties;

use super::*;
use crate::MAX_NESTING_DEPTH;
use crate::markdown::{Admit, Imported, from_markdown, from_plaintext, to_markdown};
use crate::model::{HARD_BREAK, Island, IslandType, Mark, MarkKind};
use crate::view::{Level, LineKind, View, cells};
use serde_json::json;

/// `md` imported: valid content, and a fixed point of export and import.
fn imp(md: &str) -> Imported {
    let imported = from_markdown(md).unwrap();
    assert_eq!(imported.content.validate(), Ok(()), "invariants for {md:?}");
    let back = from_markdown(&to_markdown(&imported.content)).unwrap();
    assert_eq!(
        back.content, imported.content,
        "{md:?} is not a fixed point"
    );
    imported
}

/// Each warning's construct as `parse::dropped_construct` names it.
fn dropped(imported: &Imported) -> Vec<(String, usize)> {
    imported
        .warnings
        .iter()
        .map(|w| (w.construct.to_string(), w.count))
        .collect()
}

/// `md` imports as `plain`, which drops nothing, does, reporting `warned`.
#[track_caller]
fn reads_as(md: &str, plain: &str, warned: &[(&str, usize)]) {
    let imported = imp(md);
    let want = imp(plain);
    assert_eq!(want.warnings, [], "{plain:?} drops something");
    assert_eq!(imported.content, want.content, "{md:?}");
    let warned: Vec<_> = warned.iter().map(|&(t, n)| (t.to_string(), n)).collect();
    assert_eq!(dropped(&imported), warned, "{md:?}");
}

/// The text with each hard break a `\n`.
fn text(imported: &Imported) -> String {
    View::of(&imported.content).text.clone()
}

/// The one island's cells as text, row by row.
fn cell_texts(imported: &Imported) -> Vec<String> {
    let [island] = imported.content.islands.as_slice() else {
        panic!("one island expected: {:?}", imported.content.islands);
    };
    cells(island).into_iter().map(|c| c.text).collect()
}

/// Dropping a stray `ISLAND_SLOT` moves what abuts a delimiter: `*a\u{FFFC}*`
/// is a literal pair around the slot, and `*a*` once it is gone. So the drop
/// comes ahead of the one markdown pass.
#[test]
fn a_stray_slot_drops_at_every_text_ingress() {
    let plain = from_plaintext("a\u{FFFC}b\r\nc");
    assert_eq!(plain.validate(), Ok(()));
    assert_eq!(crate::view::plaintext(&plain), "ab\nc");
    reads_as("x\u{FFFC}y\n\u{FFFC}", "xy", &[]);
    reads_as("*a\u{FFFC}*", "*a*", &[]);
    reads_as("```\na\u{FFFC}b\nc\rd\n```", "```\nab\nc\nd\n```", &[]);
}

#[test]
fn line_separators_are_spaced_at_every_text_ingress() {
    for sep in ['\u{000B}', '\u{000C}', '\u{0085}', '\u{2028}', '\u{2029}'] {
        let src = format!("intro{sep}- item");
        assert_eq!(from_plaintext(&src).text, "intro - item", "{sep:?}");
        assert_eq!(imp(&src).content.text, "intro - item", "{sep:?}");
    }
}

#[test]
fn basic_blocks_import_as_text_line_kinds_and_containers() {
    let quote = || vec![Level::Quote { instance: 0 }];
    let item = |ordered, start, ordinal| {
        vec![Level::ListItem {
            ordered,
            start,
            ordinal,
            checked: None,
            instance: 0,
        }]
    };
    let para = |containers| (LineKind::Para, containers);
    let code = || LineKind::Code {
        lang: Some("rust".into()),
    };
    type Lines = Vec<(LineKind, Vec<Level>)>;
    let cases: Vec<(&str, &str, Lines)> = vec![
        ("one\n\ntwo", "one\ntwo", vec![para(vec![]), para(vec![])]),
        ("## Title", "Title", vec![(LineKind::heading(1), vec![])]),
        ("> quoted", "quoted", vec![para(quote())]),
        ("", "", vec![para(vec![])]),
        ("---", "", vec![(LineKind::Rule, vec![])]),
        (
            "```rust\na\nb\n```",
            "a\nb",
            vec![(code(), vec![]), (code(), vec![])],
        ),
        // The block is the slot's markup; the line holding it is prose.
        ("| a |\n|---|\n| 1 |", "\u{FFFC}", vec![para(vec![])]),
        (
            "3. a\n4. b",
            "a\nb",
            vec![para(item(true, 3, 0)), para(item(true, 3, 1))],
        ),
        (
            "- first\n\n  second\n-",
            "first\nsecond\n",
            vec![
                para(item(false, 1, 0)),
                para(item(false, 1, 0)),
                para(item(false, 1, 1)),
            ],
        ),
    ];
    for (md, want, lines) in cases {
        let imported = imp(md);
        assert_eq!(text(&imported), want, "{md:?}");
        assert!(imported.content.marks.is_empty(), "{md:?}");
        let got: Vec<_> = View::of(&imported.content)
            .lines
            .iter()
            .map(|l| (l.kind.clone(), l.containers.clone()))
            .collect();
        assert_eq!(got, lines, "{md:?}");
    }
}

/// A `</u>` or `</qm-span>` closes the innermost open tag of its name
/// wherever it sits among the marks, so a pair crosses one freely. An inner
/// family overrides the outer over its own text, and an attribute the tag
/// cannot read drops alone while the pair keeps the family.
#[test]
fn an_inline_span_imports_as_its_mark() {
    use MarkKind::{Code, Emph, Strong, Underline};
    let mark = Mark::new;
    let family = |name: &str| MarkKind::FontFamily { name: name.into() };
    let cases: Vec<(&str, &str, Vec<Mark>, &[(&str, usize)])> = vec![
        (
            "a😀**b** _c_ `d e`",
            "a😀b c d e",
            vec![mark(2, 3, Strong), mark(4, 5, Emph), mark(6, 9, Code)],
            &[],
        ),
        (
            "***a b***",
            "a b",
            vec![mark(0, 3, Emph), mark(0, 3, Strong)],
            &[],
        ),
        // CommonMark's rule of three leaves a literal star.
        ("***a**", "*a", vec![mark(1, 2, Strong)], &[]),
        ("a***b**", "a*b", vec![mark(2, 3, Strong)], &[]),
        (
            "<u>a **b</u> c**",
            "a b c",
            vec![mark(0, 3, Underline), mark(2, 5, Strong)],
            &[],
        ),
        (
            "<u>a <u class=\"x\">b</u> c</u>",
            "a b c",
            vec![mark(0, 5, Underline)],
            &[("u", 1)],
        ),
        ("**a </u> b**", "a  b", vec![mark(0, 4, Strong)], &[]),
        ("x <ul>y</ul>", "x y", vec![], &[("ul", 1)]),
        (
            "<qm-span family=\"A\">a <qm-span family=\"B\">b</qm-span> c</qm-span>",
            "a b c",
            vec![
                mark(0, 2, family("A")),
                mark(2, 3, family("B")),
                mark(3, 5, family("A")),
            ],
            &[],
        ),
        (
            "<qm-span color=\"red\" family=\"A\">a **b</qm-span> c**",
            "a b c",
            vec![mark(0, 3, family("A")), mark(2, 5, Strong)],
            &[("qm-span[color]", 1)],
        ),
        (
            "<qm-span family=\" A\">a</qm-span> <qm-span>b</qm-span>",
            "a b",
            vec![],
            &[("qm-span[family]", 1), ("qm-span", 2)],
        ),
    ];
    for (md, want, marks, warned) in cases {
        let imported = imp(md);
        assert_eq!(text(&imported), want, "{md:?}");
        assert_eq!(imported.content.marks, marks, "{md:?}");
        let warned: Vec<_> = warned.iter().map(|&(t, n)| (t.to_string(), n)).collect();
        assert_eq!(dropped(&imported), warned, "{md:?}");
    }
}

/// A `<u>` still open where its paragraph or cell ends drops there,
/// reported; however many are open, the import does not fail.
#[test]
fn an_unclosed_u_drops_where_its_run_ends() {
    reads_as("<u>a\n\nb **c**", "a\n\nb **c**", &[("u", 1)]);
    reads_as(
        "| <u>d | e |\n|---|---|",
        "| d | e |\n|---|---|",
        &[("u", 1)],
    );
    reads_as(
        &format!("{}x</u>", "<u>".repeat(MAX_NESTING_DEPTH + 1)),
        "<u>x</u>",
        &[("u", MAX_NESTING_DEPTH)],
    );
}

/// CommonMark's spec examples 5 and 7, whose indent takes part of a tab.
#[test]
fn a_code_line_keeps_the_spaces_left_of_a_split_tab() {
    reads_as("- foo\n\n\t\tbar", "- foo\n\n  ```\n    bar\n  ```", &[]);
    reads_as(
        "-\t\tfoo\n\n\t\tbar",
        "- ```\n    foo\n\n    bar\n  ```",
        &[],
    );
}

#[test]
fn an_image_is_an_inline_island_and_ids_are_positional() {
    let imported = imp("see ![a cat](cat.png) here\n\n| h |\n|---|");
    assert_eq!(imported.content.text, "see \u{FFFC} here\n\u{FFFC}");
    let [image, table] = imported.content.islands.as_slice() else {
        panic!("two islands");
    };
    assert_eq!((image.id.as_str(), table.id.as_str()), ("isl-0", "isl-1"));
    assert_eq!(image.island_type, IslandType::Image);
    assert_eq!(image.props, json!({"src": "cat.png", "alt": "a cat"}));

    // Where no island sits, the alt text stays.
    reads_as(
        "| h |\n|---|\n| ![a cat](cat.png) |",
        "| h |\n|---|\n| a cat |",
        &[("image", 1)],
    );
    reads_as(
        "x[^n]\n\n[^n]: ![a](b)",
        "x[^n]\n\n[^n]: a",
        &[("image", 1)],
    );
}

/// A task marker is its item's own: a list mixes tasks and plain items,
/// `[X]` reads as done, and every line of an item carries its marker.
#[test]
fn a_task_marker_is_its_items_checked() {
    let imported = imp("- [ ] a\n- [X] b\n- c\n\n  more\n  - [x]\n    # d\n\n    e");
    assert_eq!(text(&imported), "a\nb\nc\nmore\nd\ne");
    let checked: Vec<_> = View::of(&imported.content)
        .lines
        .iter()
        .map(|l| match l.containers.last() {
            Some(Level::ListItem { checked, .. }) => *checked,
            other => panic!("a list item: {other:?}"),
        })
        .collect();
    assert_eq!(
        checked,
        [Some(false), Some(true), None, None, Some(true), Some(true)]
    );
}

/// Each footnote reference is an inline island holding a copy of the note
/// its label names, however the label is cased and wherever the
/// definition sits; a note keeps the text of the blocks it holds, a line
/// each, a table's rows and a code line among them.
#[test]
fn a_footnote_reference_is_an_island_holding_its_note() {
    let imported = imp("[^n]: **bold** note\n\nOne[^1] two[^N].\n\n# Head[^1]\n\n\
         [^1]: first<br>second\n\n    para\n    - item\n\n    <table><tr><td>x</td><td>y</td></tr></table>\n\n\t\tcode");
    let rt = &imported.content;
    assert_eq!(rt.text, "One\u{FFFC} two\u{FFFC}.\nHead\u{FFFC}");
    assert!(
        rt.islands
            .iter()
            .all(|i| i.island_type == IslandType::Footnote)
    );
    let note = |i: usize| cells(&rt.islands[i]).remove(0);
    assert_eq!(note(0).text, "first\nsecond\npara\nitem\nx y\ncode");
    assert_eq!(note(2).text, note(0).text);
    assert_eq!(note(1).text, "bold note");
    assert_eq!(note(1).marks, [Mark::new(0, 4, MarkKind::Strong)]);
    let kinds: Vec<_> = dropped(&imported).into_iter().map(|(t, _)| t).collect();
    assert!(kinds.contains(&"footnote[list]".to_string()), "{kinds:?}");
    assert!(kinds.contains(&"footnote[table]".to_string()), "{kinds:?}");
}

/// A definition nothing reads and one repeating a label drop, and so does
/// a reference where no note can sit; a reference to no definition is
/// text.
#[test]
fn a_footnote_with_no_place_drops() {
    for (md, plain, count) in [
        ("a[^1]\n\n[^1]: x\n\n[^2]: y", "a[^1]\n\n[^1]: x", 1),
        ("a[^1]\n\n[^1]: x\n\n[^1]: y", "a[^1]\n\n[^1]: x", 1),
        (
            "| h[^1] |\n| --- |\n| c |\n\n[^1]: x",
            "| h |\n| --- |\n| c |",
            2,
        ),
        ("a[^1]\n\n[^1]: x[^2]\n\n[^2]: y", "a[^1]\n\n[^1]: x", 2),
    ] {
        reads_as(md, plain, &[("footnote", count)]);
    }
    assert_eq!(imp("a[^9]").content.text, "a[^9]");
    let nested = imp("a[^2] b[^1] c\n\n[^1]: x\n\n    > [^2]: y");
    assert_eq!(nested.content.text, "a[^2] b\u{FFFC} c");
    assert_eq!(cell_texts(&nested), ["x\ny"]);
}

/// A note's first reference copies it free; later copies spend one
/// budget the document's notes share, and a reference past it stays as
/// its text, reported. A markdown past the size bound refuses whole.
#[test]
fn note_copies_past_the_budget_stay_as_text() {
    let note = "w".repeat(crate::MAX_NOTE_COPIES / 2);
    let imported = imp(&format!(
        "a[^1] b[^1] c[^1] d[^1] e[^2]\n\n[^1]: {note}\n\n[^2]: {note}"
    ));
    assert_eq!(
        imported.content.text,
        "a\u{FFFC} b\u{FFFC} c\u{FFFC} d[^1] e\u{FFFC}"
    );
    assert_eq!(dropped(&imported), [("footnote:size".to_string(), 1)]);

    let big = "a".repeat(crate::MAX_MARKDOWN_SIZE + 1);
    assert!(matches!(
        from_markdown(&big),
        Err(ImportError::TooLarge { .. })
    ));
}

/// `$…$` is an inline equation and `$$…$$` a display one, each an island
/// holding its TeX; where no island can sit, the source stays as text.
#[test]
fn math_is_an_island_holding_its_tex() {
    let imported = imp("Let $x^2$ and $$\\frac{a}{b}$$ cost $5 and $10.");
    assert_eq!(
        imported.content.text,
        "Let \u{FFFC} and \u{FFFC} cost $5 and $10."
    );
    let props: Vec<_> = imported.content.islands.iter().map(|i| &i.props).collect();
    assert_eq!(
        props,
        [
            &json!({"tex": "x^2"}),
            &json!({"tex": "\\frac{a}{b}", "display": true}),
        ]
    );
    assert_eq!(imported.warnings, []);

    // A pipe cell spells `|` as `\|`, in its TeX too.
    for (md, tex) in [
        ("| $\\|a\\|$ |\n| --- |\n| c |", "|a|"),
        (
            "<table align=\"left\"><tr><td>$a|b$</td></tr></table>",
            "a|b",
        ),
        ("n[^1]\n\n[^1]: $a$", "a"),
    ] {
        let cell = cells(&imp(md).content.islands[0]).remove(0);
        assert_eq!(cell.text, "\u{FFFC}", "{md:?}");
        assert_eq!(cell.islands[0].props, json!({ "tex": tex }));
    }
    reads_as("![$a$ b](u)", "![\\$a\\$ b](u)", &[("math", 1)]);
    // A blank equation stays as its text, as does one whose TeX holds a table
    // tag, which an HTML table's scan closes the cell at.
    reads_as("a $\u{2000}$ b", "a \\$\u{2000}\\$ b", &[("math", 1)]);
    let imported = imp("<table><td>$<!--<table>$<!---->");
    assert_eq!(cell_texts(&imported), ["$<!--<table>$"]);
}

/// Two dollar amounts are text in every place an equation can stand, the marks
/// around them kept, and an equation still reads beside them, one straight
/// before a digit too.
#[test]
fn two_dollar_amounts_are_no_equation() {
    // Each round of the repair undoes one brace level, past which the
    // equation it leaves reads as its source.
    let nested = (0..12).fold("$1$5".to_string(), |md, _| format!("$1{{{md}}}$5"));
    for (md, want) in [
        ("$20k-$30k and $5x$", "$20k-$30k and \u{FFFC}"),
        ("a \"$5\" or \"$10\" fee", "a \"$5\" or \"$10\" fee"),
        ("$5, $6, $7, $8 or $13-$14", "$5, $6, $7, $8 or $13-$14"),
        ("$1-$2x$ y-$3", "$1-\u{FFFC} y-$3"),
        ("$$2x$$5", "\u{FFFC}5"),
        ("$5, see `echo a$1`", "$5, see echo a$1"),
        ("$5 at <http://x/$1>", "$5 at http://x/$1"),
        (&nested, &nested),
    ] {
        assert_eq!(imp(md).content.text, want, "{md:?}");
    }
    for md in [
        "| $5-$10 |\n| --- |",
        "<table align=\"left\"><tr><td>$5-$10</td></tr></table>",
        "n[^1]\n\n[^1]: $5-$10",
    ] {
        assert_eq!(cell_texts(&imp(md)), ["$5-$10"], "{md:?}");
    }
    let bold = vec!["**$1,000**"; 24].join("<br>");
    assert_eq!(imp(&bold).content.marks.len(), 24);
}

/// A paragraph or line all it would hold dropped from leaves no line,
/// markdown having no syntax to write one back; an empty heading or
/// container keeps the line `# `, `- ` and `>` can write.
#[test]
fn a_line_emptied_by_what_dropped_drops() {
    for (md, plain, warned) in [
        ("a\n\n<span></span>\n\nb", "a\n\nb", Some("span")),
        ("- a\n\n  <span></span>", "- a", Some("span")),
        ("## <span></span>", "##", Some("span")),
        ("> <span></span>", ">", Some("span")),
        ("a\n\n[](u)", "a", None),
        ("a\\\n[](u)", "a", None),
        ("a<br><u></u>", "a", None),
        ("- [x] [](u)\n\n  b", "- [x] b", None),
        ("- [](u)\n  - b", "- - b", None),
        ("- [x] [](u)", "- [x] ", None),
    ] {
        let warned: Vec<_> = warned.iter().map(|&t| (t, 1)).collect();
        reads_as(md, plain, &warned);
    }
}

#[test]
fn an_inline_br_is_a_hard_break_where_text_precedes_it() {
    let imported = imp("line1<br>line2");
    assert_eq!(imported.content.text, format!("line1{HARD_BREAK}line2"));
    for (md, plain) in [
        // A heading holds no break.
        ("## <br>a<br>b", "## a b"),
        ("a\n\n<br>b", "a\n\nb"),
        ("**<br>a**", "**a**"),
        // A soft break beside a hard one is nothing.
        ("one<br>\n<br>two", "one\\\ntwo"),
        ("one\n\\\ntwo", "one\\\ntwo"),
        ("a\n**<br>b**", "a\\\n**b**"),
    ] {
        reads_as(md, plain, &[]);
    }
}

#[test]
fn a_reference_imports_as_text_admits_it_in_a_destination_and_an_alt() {
    let rt = imp("[x](u&#x202E;&#10;v) ![a&#13;&#10;b](u&#x2028;v) n&#0;\0").content;
    assert_eq!(rt.marks[0].kind, MarkKind::Link { url: "uv".into() });
    assert_eq!(rt.islands[0].props, json!({"alt": "a b", "src": "u v"}));
    assert!(rt.text.ends_with("n\u{FFFD}\u{FFFD}"), "{:?}", rt.text);
}

/// A tight item's text arrives with no `Paragraph` start, so text after a
/// block nested in the item opens a line of its own rather than joining
/// that block's last line.
#[test]
fn text_after_a_block_nested_in_a_tight_item_opens_its_own_line() {
    reads_as(
        "- item\n  ```\n  code\n  ```\n  after",
        "- item\n\n  ```\n  code\n  ```\n\n  after",
        &[],
    );
    reads_as(
        "- item\n  > ## h\n  after",
        "- item\n\n  > ## h\n\n  after",
        &[],
    );
}

/// An HTML block drops whole, as CommonMark reads it, whatever its tag: a
/// tag line tight against markdown takes the markdown with it, and blank
/// lines set the markdown apart. A raw text block drops through its close
/// tag, blank lines included.
#[test]
fn an_html_block_drops_whole_and_reports_its_tag() {
    for (md, plain, tag) in [
        (
            "<div align=\"center\">\n| a |\n|---|\n| 1 |\n</div>",
            "",
            "div",
        ),
        ("<center>\n**Signed**\n</center>", "", "center"),
        ("<u>\ntext\n</u>", "", "u"),
        ("<div>\n\n**a**\n\n</div>", "**a**", "div"),
        ("a\n\n<br>\n\nb", "a\n\nb", "br"),
        (
            "a\n\n<script>\nlet a = 1;\n\nlet b = 2;\n</script>\n\nb",
            "a\n\nb",
            "script",
        ),
        (
            "a\n\n<textarea>\n**not**\n\n<qm-keep>\n</textarea> tail\n\nb",
            "a\n\nb",
            "textarea",
        ),
    ] {
        reads_as(md, plain, &[(tag, 1)]);
    }
}

/// A line holding only carrier tags reads as tag lines wherever it
/// stands, in the containers CommonMark puts it in, lazy continuation
/// included, and its tags drop. The text under one in a paragraph reads as
/// the paragraph read it, a line opening a block in a fresh one included.
#[test]
fn a_line_of_carrier_tags_drops_from_among_its_blocks() {
    let cases: &[(&str, &str, &[(&str, usize)])] = &[
        (
            "<qm-keep>\n| a |\n|---|\n| 1 |\n</qm-keep>",
            "| a |\n|---|\n| 1 |",
            &[("qm-keep", 1)],
        ),
        (
            "A\n    <qm-keep>\nB\nC\n</qm-keep>\nD",
            "A\n\nB\nC\n\nD",
            &[("qm-keep", 1)],
        ),
        ("A\\\n</qm-keep>\nB", "A\n\nB", &[]),
        (
            "- a\n  <qm-keep>\n  b\n  </qm-keep>",
            "- a\n\n  b",
            &[("qm-keep", 1)],
        ),
        (
            "> A\n<qm-keep>\n> B\n> </qm-keep>",
            "> A\n>\n> B",
            &[("qm-keep", 1)],
        ),
        ("<qm-sig></qm-sig>", "", &[("qm-sig", 1)]),
        (
            "- [ ] <qm-sig></qm-sig>\n- [x] b",
            "- [ ] \n- [x] b",
            &[("qm-sig", 1)],
        ),
        (
            "| a |\n|---|\n<qm-sig></qm-sig>\nB",
            "| a |\n|---|\n\nB",
            &[("qm-sig", 1)],
        ),
        (
            "A\n<qm-keep>\n[x]: /url\n</qm-keep>",
            "A\n\n\\[x]: /url",
            &[("qm-keep", 1)],
        ),
        (
            "A\n<qm-sig></qm-sig>\n    code",
            "A\n\ncode",
            &[("qm-sig", 1)],
        ),
        (
            "A\n<qm-sig></qm-sig>\n2. b",
            "A\n\n2\\. b",
            &[("qm-sig", 1)],
        ),
        (
            "- a\n  <qm-sig></qm-sig>\nb",
            "- a\n\n  b",
            &[("qm-sig", 1)],
        ),
        // The element's own indentation places the blocks up to its close.
        (
            "- a\n\n<qm-keep>\n\n- b\n\n</qm-keep>",
            "- a\n\n+ b",
            &[("qm-keep", 1)],
        ),
        (
            "- <qm-keep>\n\n  a\n\n  </qm-keep>\n- b",
            "- a\n- b",
            &[("qm-keep", 1)],
        ),
        // One left open, one with nothing to close, one among raw tags.
        (
            "> <qm-keep>\n>\n> a\n\n</qm-keep>",
            "> a",
            &[("qm-keep", 1)],
        ),
        ("</qm-keep>\n\na", "a", &[]),
        (
            "<div><qm-keep>\n\na\n\n</qm-keep></div>\n\nb",
            "a\n\nb",
            &[("div", 1), ("qm-keep", 1)],
        ),
    ];
    for (md, plain, warned) in cases {
        reads_as(md, plain, warned);
    }
}

/// A carrier tag inside a line, a line whose tags are not all carrier ones or
/// one inside a mark drops as any inline tag does and splits nothing.
#[test]
fn an_inline_carrier_tag_drops_from_its_line() {
    let cases: &[(&str, &str, &[(&str, usize)])] = &[
        (
            "a <qm-hl tone=\"warm\">**b**</qm-hl> c",
            "a **b** c",
            &[("qm-hl", 1)],
        ),
        ("a <qm-hl>b", "a b", &[("qm-hl", 1)]),
        (
            "| <qm-hl>x</qm-hl> y |\n|---|",
            "| x y |\n|---|",
            &[("qm-hl", 1)],
        ),
        (
            "A\n<span><qm-keep>\nB",
            "A\nB",
            &[("span", 1), ("qm-keep", 1)],
        ),
        ("*a\n<qm-keep>\nb*", "*a\nb*", &[("qm-keep", 1)]),
        (
            "<u>a\n<qm-sig></qm-sig>\nb</u>",
            "<u>a\nb</u>",
            &[("qm-sig", 1)],
        ),
        ("A\n<qm-sig/>\nB", "A\nB", &[("qm-sig", 1)]),
        ("A\n<qm-anchor ref=\"x\"></qm-anchor>\nB", "A\nB", &[]),
    ];
    for (md, plain, warned) in cases {
        reads_as(md, plain, warned);
    }
}

/// A roster: a title row across the table, a header cell across
/// two columns and a body cell down two rows, every covered cell an empty
/// placeholder. It is the export's own spelling.
#[test]
fn an_html_table_resolves_its_spans_into_the_grid() {
    let md = "<table widths=\"1 2 2\" aligns=\"left left right\" align=\"center\">\n<thead>\n\
              <tr><th colspan=\"3\">FLIGHT X PERSONNEL</th></tr>\n\
              <tr><th>Date</th><th colspan=\"2\">POC</th></tr>\n</thead>\n<tbody>\n\
              <tr><td rowspan=\"2\" valign=\"middle\">12 Nov</td><td>SSgt Doe</td><td>555-0101</td></tr>\n\
              <tr><td>SrA Roe</td><td>555-0102</td></tr>\n</tbody>\n</table>";
    let imported = imp(md);
    assert_eq!(imported.warnings, []);
    assert_eq!(to_markdown(&imported.content), md);
    let island: &Island = &imported.content.islands[0];
    assert_eq!(island.props["head"], 2);
    let texts = cell_texts(&imported);
    assert_eq!(
        texts,
        [
            "FLIGHT X PERSONNEL",
            "",
            "",
            "Date",
            "POC",
            "",
            "12 Nov",
            "SSgt Doe",
            "555-0101",
            "",
            "SrA Roe",
            "555-0102"
        ]
    );
}

/// The subset reads as HTML reads it where a writer leaves things out: an
/// unquoted value, a row outside any group, an end tag left out, a `tfoot`
/// after the body, and the `th` rows opening a table with no `thead`, which
/// head it, one a span reaches past among them.
#[test]
fn an_html_table_reads_as_html_reads_it() {
    let pipes = "| a | b |\n| --- | --- |\n| 1 | 2 |";
    for (html, plain) in [
        ("<table><tr><th>a<th>b<tr><td>1<td>2</table>", pipes),
        (
            "<TABLE><THEAD><TR><TH>a</TH><TH>b</TH></TR></THEAD><TR><TD>1</TD><TD>2</TD></TR></TABLE>",
            pipes,
        ),
        (
            "<table aligns='Left Right'>\n<thead><tr><th>a</th><th>b</th></tr></thead>\n</table>",
            "| a | b |\n| :--- | ---: |",
        ),
        (
            "<table>\n<tr><th>a</th><th>b</th></tr>\n<tfoot><tr><td>1</td><td>2</td></tr></tfoot>\n<tr><td>3</td><td>4</td></tr>\n</table>",
            "| a | b |\n| --- | --- |\n| 3 | 4 |\n| 1 | 2 |",
        ),
        (
            "<table>\n<tr><th>a</th><th>b</th></tr>\n<!-- </table> -->\n<tr><td>1</td><td>2</td></tr>\n</table>",
            pipes,
        ),
    ] {
        reads_as(html, plain, &[]);
    }
    for (md, head) in [
        ("<table><tr><td>a</td></tr></table>", 0),
        (
            "<table><tr><th rowspan=2>a<th>b<tr><th>c<tr><td>1<td>2</table>",
            2,
        ),
        ("<table><tr><th rowspan=2>a<th>b<tr><td>1</table>", 0),
    ] {
        assert_eq!(imp(md).content.islands[0].props["head"], head, "{md:?}");
    }
}

/// What the grid cannot hold as written drops alone, reported: an
/// attribute the subset does not read or a value outside its spelling, a
/// tag outside the subset and text outside every cell, and a row too short
/// for the grid, which is as wide as its widest row. A span past its row
/// group or over a slot an earlier span covers stops there silently, and an
/// attribute that only styles the table drops silently.
#[test]
fn what_an_html_table_cannot_hold_drops_alone() {
    let cases: &[(&str, &str, &[(&str, usize)])] = &[
        (
            "<table border=1 bgcolor=red widths=\"0 1\"><tr><td class=x style=\"color: red\" colspan=0>a</td><td rowspan=two align=justify>b</td></tr></table>",
            "<table><tr><td>a</td><td>b</td></tr></table>",
            &[
                ("table[bgcolor]", 1),
                ("table[widths]", 1),
                ("td[align]", 1),
                ("td[colspan]", 1),
                ("td[rowspan]", 1),
            ],
        ),
        (
            "<table><caption>Roster</caption><tr><td>a</td>stray<td>b</td></tr></table>",
            "<table><tr><td>a</td><td>b</td></tr></table>",
            &[("caption", 1), ("table:text", 2)],
        ),
        (
            "<table><tr><td>a</td></tr><tr><td>1</td><td>2</td></tr></table>",
            "<table><tr><td>a</td><td></td></tr><tr><td>1</td><td>2</td></tr></table>",
            &[("table:row", 1)],
        ),
        (
            "<table><tr><td>a</td><td rowspan=2>b</td><td>c</td></tr><tr><td colspan=3>d</td></tr></table>",
            "<table><tr><td>a</td><td rowspan=2>b</td><td>c</td></tr><tr><td>d</td><td></td></tr></table>",
            &[],
        ),
        (
            "<table><thead><tr><th rowspan=5>h</th></tr></thead><tr><td>1</td></tr></table>",
            "| h |\n| --- |\n| 1 |",
            &[],
        ),
    ];
    for (md, plain, warned) in cases {
        let imported = imp(md);
        let want = imp(plain);
        assert_eq!(imported.content, want.content, "{md:?}");
        let mut got = dropped(&imported);
        got.sort();
        let warned: Vec<_> = warned.iter().map(|&(t, n)| (t.to_string(), n)).collect();
        assert_eq!(got, warned, "{md:?}");
    }
}

/// A table is one HTML block: a blank line inside it ends the table there,
/// in a quote as at the top level, and another `<table>` ends one too.
/// Markdown after its `</table>` reads as markdown, and one that holds no
/// cell imports nothing.
#[test]
fn an_html_table_ends_with_its_block() {
    let a = "<table><tr><td>a</td></tr></table>";
    let rest = [("table", 1), ("tr", 1), ("td", 1)];
    reads_as(
        "<table>\n<tr><td>a</td></tr>\n\n<tr><td>b</td></tr>\n</table>",
        a,
        &rest,
    );
    reads_as(
        "> <table>\n> <tr><td>a</td></tr>\n>\n> <tr><td>b</td></tr>\n> </table>",
        &format!("> {a}"),
        &rest,
    );
    reads_as(
        &format!("<table><tr><td>a{a}\n{a}"),
        &format!("{a}\n\n{a}\n\n{a}"),
        &[("table", 1)],
    );
    reads_as(
        &format!("{a}\nSome **prose**.\n- item"),
        &format!("{a}\n\nSome **prose**.\n\n- item"),
        &[],
    );
    reads_as(
        &format!("<qm-keep>\n\n{a}\n</qm-keep>\n\nafter"),
        &format!("{a}\n\nafter"),
        &[("qm-keep", 1)],
    );
    reads_as("para\n\n<table>\n<tr></tr>\n</table>", "para", &[]);
}

/// A type-7 tag cannot interrupt a pipe table, so the parser reads
/// `</qm-keep>` after the rows as one more row; the repair ends the
/// table there instead. A type-6 tag (`</div>`) interrupts it on its own,
/// and its block drops with the text it holds.
#[test]
fn a_row_of_tags_ends_its_table() {
    let table = "| a |\n|---|\n| 1 |";
    reads_as(
        &format!("{table}\n</qm-sig></qm-keep>\nnext"),
        &format!("{table}\n\nnext"),
        &[],
    );
    reads_as(&format!("{table}\n</div>\nnext"), table, &[("div", 1)]);
    reads_as(
        "> | a |\n> |---|\n> | 1 |\n> </qm-keep>\n> next",
        "> | a |\n> |---|\n> | 1 |\n>\n> next",
        &[],
    );
}

/// An unclosed comment or code span in a table's block, and `<th>` rows
/// each reaching past the next, read in time linear in their length.
#[test]
fn unclosed_comments_and_code_spans_read_in_linear_time() {
    for md in [
        format!("<table>{}", "<!--".repeat(100_000)),
        format!(
            "<table><tr><td>{}</td></tr></table>",
            (1..1_500).map(|n| "`".repeat(n) + "x").collect::<String>()
        ),
        format!("<table><tr><th>a{}", "<tr><th rowspan=2>a".repeat(30_000)),
    ] {
        assert_eq!(from_markdown(&md).unwrap().content.validate(), Ok(()));
    }
}

/// The tables of a document, HTML or pipe, share one bound of
/// [`MAX_TABLE_CELLS`](crate::MAX_TABLE_CELLS) slots, however few bytes their
/// spans or short rows spend: the rows past it drop, reported, and a table
/// whose first row alone is wider drops whole.
#[test]
fn a_documents_tables_stop_together_at_the_cell_bound() {
    let slots = |imported: &Imported| -> usize {
        let islands = imported.content.islands.iter();
        islands.map(|i| cells(i).len()).sum()
    };
    let sized = |imported: &Imported| {
        let mut warnings = imported.warnings.iter();
        warnings.any(|w| w.construct == DroppedConstruct::TableSize)
    };
    let html = format!("<table>{}</table>\n\n", "<tr><td colspan=1000>".repeat(100));
    let pipe = format!(
        "{}|\n{}|\n{}\n",
        "|a".repeat(1000),
        "|-".repeat(1000),
        "|x|\n".repeat(59)
    );
    for md in [
        html.repeat(5),
        pipe.repeat(3),
        format!("{html}{pipe}{html}"),
    ] {
        let imported = from_markdown(&md).unwrap();
        assert_eq!(slots(&imported), crate::MAX_TABLE_CELLS);
        assert!(sized(&imported));
    }
    let small = imp(&"<table><td>x</table>\n\n|a|\n|-|\n|x|\n\n".repeat(1_000));
    assert_eq!((slots(&small), small.warnings.len()), (3_000, 0));
    let wide = "<td colspan=1000></td>".repeat(20_000);
    let wide = imp(&format!("<table><tr>{wide}</tr></table>"));
    assert!(sized(&wide) && wide.content.islands.is_empty());
}

/// A code span in a cell never reaches past one of the subset's tags, so a
/// stray backtick is its text and splits no cell, row or table.
#[test]
fn a_stray_backtick_in_a_cell_is_its_text() {
    let imported = imp("<table><tr><td>`a</td><td>b`</td></tr></table> after `x`");
    assert_eq!(cell_texts(&imported), ["`a", "b`"]);
    assert_eq!(imported.content.marks.len(), 1);
    let imported = imp("<table><tr><td>`a <!-- <td> --> b`</td></tr></table>");
    assert_eq!(cell_texts(&imported), ["a <!-- <td> --> b"]);
}

/// A cell's content is one line of inline markdown, a line break in the
/// source a space, plus the formatting tags HTML spells its marks with: `b`,
/// `strong`, `i`, `em`, `s`, `del` and `code` bare, `a` with an `href`
/// alone. A `code` pair holds its source verbatim, and a mark's edge
/// whitespace falls outside it. A tag with another attribute, one crossing a
/// markdown mark and an `a` inside a link drop as tags do; prose reads none
/// of them. A reference link resolves against the document's definitions.
#[test]
fn an_html_cell_holds_inline_markdown_and_formatting_tags() {
    let cases: &[(&str, &str, &[(&str, usize)])] = &[
        ("**Total**\n  and *more*", "**Total** and *more*", &[]),
        ("`a` \\<td> [l](<td x>)", "`a` \\<td> [l](<td x>)", &[]),
        ("a \\<p>", "a \\<p>", &[]),
        ("a<br><u>b</u> &amp;", "a<br><u>b</u> &amp;", &[]),
        ("[see][afi  36] [none]", "[see](https://x.test) [none]", &[]),
        ("<b>a</b> <STRONG>b</STRONG>", "**a** **b**", &[]),
        ("<i>c</i> <em>d</em>", "*c* *d*", &[]),
        ("<s>e</s> <del>f</del>", "~~e~~ ~~f~~", &[]),
        ("<code>*g* <b>h</b></code>", "`*g* <b>h</b>`", &[]),
        (
            "<a href=\"https://x.test/?a&amp;b\"><b>i</b></a>",
            "[**i**](https://x.test/?a&b)",
            &[],
        ),
        ("q<b> r </b>s<em> </em>t", "q **r** s t", &[]),
        ("<b class=k>j</b>", "j", &[("b", 1)]),
        ("<b>k <i>l</b></i>", "**k l**", &[("i", 1)]),
        ("*<b>m*</b>", "*m*", &[("b", 1)]),
        ("[n <a href=y>o</a>](z)", "[n o](z)", &[("a", 1)]),
    ];
    let html = |cell: &str| {
        format!("<table><tr><td>{cell}</td></tr></table>\n\n[AFI 36]: https://x.test \"Dress\"")
    };
    for (cell, plain, warned) in cases {
        let imported = imp(&html(cell));
        let pipe = imp(&format!("| {plain} |\n| --- |"));
        let (got, want) = (
            cells(&imported.content.islands[0]),
            cells(&pipe.content.islands[0]),
        );
        assert_eq!(
            (&got[0].text, &got[0].marks),
            (&want[0].text, &want[0].marks),
            "{cell:?}"
        );
        let warned: Vec<_> = warned.iter().map(|&(t, n)| (t.to_string(), n)).collect();
        assert_eq!(dropped(&imported), warned, "{cell:?}");
    }
    reads_as("\\\n<b>p</b>", "\\\np", &[("b", 1)]);
    // A footnote reference in an HTML cell is its text.
    let noted = imp("<table><tr><td>y[^1]</td></tr></table>\n\n[^1]: n");
    assert_eq!(cell_texts(&noted), ["y[^1]"]);
}

/// Text after a comment's `-->` on its last line moves to a line of its
/// own, in the container the comment sits in; one opening another HTML block
/// opens it there. Mid-line, a comment is inline HTML and splits nothing.
#[test]
fn text_after_a_comment_imports() {
    for (md, plain) in [
        ("<!--\nmultiline\n-->Trailing", "Trailing"),
        ("<!-- a -->Text\n\n<!-- b -->More", "Text\n\nMore"),
        ("<!--- comment --->Trailing", "Trailing"),
        ("a <!-- c -->b", "a b"),
        ("<!-- a -->Title\n===", "Title\n\n==="),
        ("<!-- a --><!-- b\nmore\n-->", "more\n-->"),
        ("> <!-- a -->text\noutside", "> text\n\noutside"),
        ("- a\n\n  <!-- c -->b", "- a\n\n  b"),
    ] {
        reads_as(md, plain, &[]);
    }
}

/// One count per open or self-closing tag, by lowercase name, in order of
/// first occurrence: closing tags, comments, a `<pre>` block's content, the
/// inline allowlist, `qm-anchor` and a block element count nothing. A
/// tag of the allowlist inside an HTML block drops with it and counts. An
/// element inside a line, or one that drops unclosed, counts under
/// `qm-<name>`, and a `qm-*` name outside the grammar under its full
/// name. A block holding no other opening tag counts its first where it
/// drops text with it.
#[test]
fn dropped_tags_count_once_per_opening() {
    let md = "<div>\n<span>a</span> <SPAN>b</SPAN><br> <u>c</u> <img src=x/>\n</div>\n\n\
              <!-- <em>not markup</em> -->\n\n<pre><b>x</b></pre>\n\n\
              x <span>y</span> <u>z</u><br>w\n\n\
              <qm-anchor id=\"x\">t</qm-anchor> <qm-keep>k</qm-keep>\n\
              <QM-ANCHOR ref=\"y\"></QM-ANCHOR>\n<Qm-Keep>\n\n\
              | <span>cell</span> |\n|---|\n| <hr/> <qm-a--b>z</qm-a--b> |\n\n\
              </Center>\ndropped";
    let counts = [
        ("div", 1),
        ("span", 4),
        ("br", 1),
        ("u", 1),
        ("img", 1),
        ("pre", 1),
        ("qm-keep", 2),
        ("hr", 1),
        ("qm-a--b", 1),
        ("center", 1),
    ];
    assert_eq!(
        dropped(&imp(md)),
        counts.map(|(tag, n)| (tag.to_string(), n))
    );
    for md in [
        "plain **text**, `<code>`, \\<escaped>",
        "</div>\n\npara",
        "para\n</qm-keep>",
    ] {
        assert_eq!(imp(md).warnings, [], "{md:?}");
    }
}

/// A block that drops markdown reports under its first tag where no
/// opening tag in it counts: a stray close tag, `qm-anchor`, and a close
/// whose element then drops unclosed, reported once. A close meeting its
/// open answers it, so a later one that drops markdown reports for itself.
#[test]
fn a_block_dropping_markdown_reports_under_its_first_tag() {
    for (md, plain, report) in [
        ("a\n\n</qm-keep>\n</span>\ntext", "a", ("qm-keep", 1)),
        ("a\n\n</qm-anchor>\ntext", "a", ("qm-anchor", 1)),
        (
            "<qm-keep>\n\nx\n\n</qm-keep>\n</span>\ntext\n\n</qm-keep>",
            "x",
            ("qm-keep", 1),
        ),
        (
            "<qm-keep>\n\nA\n\n</qm-keep>\n\n</qm-keep>\n</div>\nC",
            "A",
            ("qm-keep", 2),
        ),
    ] {
        reads_as(md, plain, &[report]);
    }
}

#[test]
fn a_bidi_control_drops_with_a_report() {
    reads_as(
        "Price \u{200F}123\u{200E} shekel \u{2067}abc\u{2069}",
        "Price 123 shekel abc",
        &[("bidi", 4)],
    );
}

/// CRLF line endings import as LF ones do, through every block the
/// carrier, a table cell's break and a fence hold.
#[test]
fn crlf_imports_as_lf() {
    let lf = "<qm-keep note=\"a\">\n\n| A | B |\n|---|---|\n| <u>x</u> | y<br>z |\n\n</qm-keep>\n\n\
              - item\n  more\n\n> quote\n\n```\ncode\n```\n\n<span>x</span>\n";
    let (crlf, lf) = (imp(&lf.replace('\n', "\r\n")), imp(lf));
    assert_eq!((crlf.content, crlf.warnings), (lf.content, lf.warnings));
}

#[test]
fn a_sixth_level_heading_imports_as_strong_text_and_reports() {
    let from_one = |md| crate::markdown::from_markdown_from_one(md, Admit::Blocks).unwrap();
    let imported = from_one("# a\n\n###### b *c*\n\nd");
    let plain = from_one("# a\n\n**b *c***\n\nd");
    assert_eq!(imported.content, plain.content);
    assert_eq!(
        imported.warnings,
        [ImportWarning {
            construct: DroppedConstruct::HeadingLevel,
            count: 1
        }]
    );
    let blank = from_one("# a\n\n######");
    assert_eq!(
        View::of(&blank.content).lines[1].kind,
        LineKind::heading(crate::MAX_HEADING_LEVEL)
    );
}

/// A heading's level is one less than its `#`s, whatever else the text holds. A
/// plain one, in a container or underlined too, reads as `##` and is counted.
#[test]
fn a_headings_level_is_one_less_than_its_marks() {
    let levels = |md: &str| {
        let read = imp(md);
        let kinds = read.content.blocks.into_iter().map(|b| b.kind);
        let levels: Vec<u8> = kinds
            .filter_map(|kind| match kind {
                BlockKind::Heading { level, .. } => Some(level),
                _ => None,
            })
            .collect();
        let plain = |w: &ImportWarning| w.construct == DroppedConstruct::PlainHeading;
        let count = read.warnings.iter().find(|w| plain(w)).map(|w| w.count);
        assert_eq!(read.warnings.len(), usize::from(count.is_some()));
        (levels, count.unwrap_or_default())
    };
    assert_eq!(levels("## a\n\n### b\n\n###### c"), (vec![1, 2, 5], 0));
    assert_eq!(levels("### a"), (vec![2], 0));
    assert_eq!(levels("a\n---"), (vec![1], 0));
    assert_eq!(levels("# a\n\n## b\n\n### c"), (vec![1, 1, 2], 1));
    assert_eq!(levels("a\n===\n\n### b\n\n> # c"), (vec![1, 2, 1], 2));
    let md = "## a\n\n### b\n\n###### c";
    assert_eq!(crate::markdown::to_markdown(&imp(md).content), md);
}
