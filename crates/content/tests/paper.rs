//! The constructs of a paper: figures, captions, labels and
//! references, from markdown to the content and back.

use quillmark_content::markdown::{from_markdown, to_markdown, to_markdown_checked};
use quillmark_content::model::{Content, MarkKind};
use serde_json::{Value, json};

fn read(md: &str) -> Content {
    let read = from_markdown(md).unwrap();
    read.content.validate().unwrap();
    read.content.check_canonical().unwrap();
    read.content
}

/// Reads `md`, whose export reads back as it, and answers its outline: each
/// block's kind under its containers' kinds.
fn outline(md: &str) -> (Content, Vec<String>) {
    let c = read(md);
    let out = to_markdown_checked(&c);
    assert_eq!(out.losses, vec![], "{md}\n---\n{}", out.markdown);
    assert_eq!(read(&out.markdown), c, "{md}\n---\n{}", out.markdown);
    let blocks = c
        .blocks
        .iter()
        .map(|b| {
            let mut at: Vec<&str> = b
                .path
                .iter()
                .map(|id| c.container(id).unwrap().kind.tag())
                .collect();
            at.push(b.kind.tag());
            at.join("/")
        })
        .collect();
    (c, blocks)
}

fn attrs(c: &Content) -> Vec<Value> {
    c.containers
        .iter()
        .map(|k| quillmark_content::wire::container_attrs(&k.kind).unwrap_or(Value::Null))
        .collect()
}

#[test]
fn a_caption_line_makes_a_figure_of_the_lone_block_above_it() {
    for md in [
        "![s](sun.png)\n\n: The Sun. {#fig:sun}",
        "| a |\n| --- |\n| 1 |\n\n: Totals. {#tbl:t}",
        "```rs\nfn main() {}\n\nx\n```\n\n: A listing.",
        "<table>\n<tr><td>a</td></tr>\n</table>\n\n: An HTML table.",
        "![s](sun.png)\n\n<!-- -->\n\n: Past a comment.",
        "- x\n\n  ![s](sun.png)\n\n  : In an item.",
        "> ![s](sun.png)\n>\n> : In a quote.",
        "![s](sun.png)\n\n: {#fig:x}",
        "![s](sun.png)\n\n:",
    ] {
        let (c, blocks) = outline(md);
        assert!(
            blocks.last().unwrap().ends_with("figure/caption"),
            "{md}: {blocks:?}"
        );
        assert_eq!(
            c.containers
                .iter()
                .filter(|k| k.kind.tag() == "figure")
                .count(),
            1
        );
    }
    let (c, _) = outline("![s](a.png)\n\n: C {#fig:x placement=top span=page}");
    assert_eq!(
        attrs(&c),
        [json!({
            "label": "fig:x", "placement": "top", "span": "page",
        })]
    );
}

#[test]
fn a_colon_line_anywhere_else_is_its_text() {
    for md in [
        ": alone",
        "text\n\n: under text",
        "![s](a.png) and text\n\n: under it",
        "![s](a.png)\n\n: one\n\n: two",
        "- x\n\n: under a list",
        "![s](a.png)\n\n\\: escaped",
        "- ![s](a.png)\n\n: outside the item",
        "Term\n: description",
    ] {
        let (c, blocks) = outline(md);
        assert_eq!(blocks.last().unwrap(), "para", "{md}");
        assert!(c.text.contains(':'), "{md}");
    }
}

/// Content of `blocks`, each its kind, its text and its path, in the figures
/// `f0` and `f1` and the quote `q0`, every `\u{fffc}` an image.
fn stored(blocks: &[(&str, &str, &[&str])], attrs: Value) -> Content {
    let text: Vec<&str> = blocks.iter().map(|b| b.1).collect();
    let text = text.join("\n");
    let islands: Vec<Value> = (0..text.matches('\u{fffc}').count())
        .map(|i| json!({ "id": format!("isl-{i}"), "type": "image", "props": { "src": "a.png", "alt": "" } }))
        .collect();
    let held = |id: &str| blocks.iter().any(|b| b.2.contains(&id));
    let containers: Vec<Value> = [
        json!({ "id": "f0", "kind": "figure", "attrs": attrs }),
        json!({ "id": "f1", "kind": "figure" }),
        json!({ "id": "q0", "kind": "quote" }),
    ]
    .into_iter()
    .filter(|c| held(c["id"].as_str().unwrap()))
    .collect();
    let blocks: Vec<Value> = blocks
        .iter()
        .enumerate()
        .map(|(i, (kind, _, path))| json!({ "id": format!("b{i}"), "kind": kind, "path": path }))
        .collect();
    let c = Content::from_value(
        &json!({ "text": text, "blocks": blocks, "containers": containers, "islands": islands }),
    )
    .unwrap();
    c.validate().unwrap();
    c
}

#[test]
fn a_figure_writes_its_caption_last_and_its_attributes_with_no_caption() {
    let f: &[&str] = &["f0"];
    let c = stored(&[("caption", "x", f), ("code", "y", f)], json!({}));
    assert_eq!(to_markdown(&c), "```\ny\n```\n\n: x");
    let c = stored(&[("code", "y", f)], json!({ "label": "a" }));
    assert_eq!(to_markdown(&c), "```\ny\n```\n\n: {#a}");
}

#[test]
fn a_figure_around_anything_but_one_object_is_kept_and_reads_as_its_blocks() {
    let f: &[&str] = &["f0"];
    let img = "\u{fffc}";
    for (blocks, md) in [
        (vec![("caption", "x", f)], "x"),
        (vec![("para", "", f), ("caption", "x", f)], "x"),
        (
            vec![("para", "\u{fffc} y", f), ("caption", "x", f)],
            "![](a.png) y\n\nx",
        ),
        (
            vec![("para", img, f), ("code", "y", f), ("caption", "x", f)],
            "![](a.png)\n\n```\ny\n```\n\nx",
        ),
        (
            vec![("para", img, f), ("caption", "x", f), ("caption", "z", f)],
            "![](a.png)\n\nx\n\nz",
        ),
        (
            vec![("para", img, &["f0", "q0"]), ("caption", "x", f)],
            "> ![](a.png)\n\nx",
        ),
        (
            vec![
                ("para", img, &["f0", "f1"]),
                ("caption", "x", &["f0", "f1"]),
                ("caption", "z", f),
            ],
            "![](a.png)\n\n: x\n\nz",
        ),
    ] {
        let c = stored(&blocks, json!({ "label": "a" }));
        assert!(!c.figures().contains("f0"), "{blocks:?}");
        assert_eq!(to_markdown(&c), md, "{blocks:?}");
    }
    let bare = stored(&[("para", img, f)], json!({}));
    assert!(
        bare.figures().is_empty(),
        "neither a caption nor an attribute"
    );
}

#[test]
fn a_cut_attribute_is_refused() {
    for (key, value) in [("kind", json!("table")), ("columns", json!(2))] {
        let value = json!({
            "text": "x", "blocks": [{ "id": "b0", "kind": "code", "path": ["f0"] }],
            "containers": [{ "id": "f0", "kind": "figure", "attrs": { key: value } }],
        });
        assert!(Content::from_value(&value).is_err(), "{key}");
    }
}

#[test]
fn an_attribute_block_reads_where_its_position_takes_it() {
    let (c, _) = outline(
        "## Methods {#sec:methods}\n\n## Data {.unnumbered}\n\n## Thanks {#thanks .unnumbered}\n\n# {#sec:x}",
    );
    let heads: Vec<Value> = c
        .blocks
        .iter()
        .map(|b| quillmark_content::wire::block_attrs(&b.kind).unwrap())
        .collect();
    assert_eq!(heads[0], json!({ "level": 2, "label": "sec:methods" }));
    assert_eq!(heads[1], json!({ "level": 2, "numbered": false }));
    assert_eq!(
        heads[2],
        json!({ "level": 2, "label": "thanks", "numbered": false })
    );
    assert_eq!(heads[3], json!({ "level": 1, "label": "sec:x" }));
    let (c, _) =
        outline("$$a + b$$ {#eq:sum}\n\n$$c$$ {#eq:c} where\n\n![x](a.png){width=60%} beside");
    let props: Vec<&Value> = c.islands.iter().map(|i| &i.props).collect();
    assert_eq!(
        props[0],
        &json!({ "tex": "a + b", "display": true, "label": "eq:sum" })
    );
    assert_eq!(props[1]["label"], "eq:c");
    let (c, _) = outline("$$a$$ {.unnumbered}");
    assert_eq!(
        c.islands[0].props,
        json!({ "tex": "a", "display": true, "numbered": false })
    );
    assert_eq!(props[2]["width"], 60);
    for (md, text) in [
        ("## Set {1, 2}", "Set {1, 2}"),
        ("## Wide {.wide}", "Wide {.wide}"),
        ("## A \\{#sec:x}", "A {#sec:x}"),
        ("## A{#sec:x}", "A{#sec:x}"),
        ("x {#sec:x}", "x {#sec:x}"),
        ("$x$ {#eq:x}", "\u{fffc} {#eq:x}"),
        (
            "![](a.png)\n\n: C {.unnumbered}",
            "\u{fffc}\nC {.unnumbered}",
        ),
        ("![](a.png)\n\n: C {.table}", "\u{fffc}\nC {.table}"),
        ("![](a.png)\n\n: C {columns=2}", "\u{fffc}\nC {columns=2}"),
        ("![](a.png){width=0%}", "\u{fffc}{width=0%}"),
    ] {
        assert_eq!(outline(md).0.text, text, "{md}");
    }
}

#[test]
fn a_reference_is_an_island_wherever_an_equation_is() {
    let (c, _) = outline(
        "As @fig:sun, [@a, p. 7; @b_c] and @{d} [ch. 2] say.[^1]\n\n| [@x] |\n| --- |\n| @tbl:y |\n\n[^1]: Note [@z].",
    );
    let refs: Vec<&str> = c.islands.iter().map(|i| i.island_type.as_str()).collect();
    assert_eq!(refs, ["ref", "ref", "ref", "footnote", "table"]);
    assert_eq!(
        c.islands[1].props,
        json!({ "items": [
            { "key": "a", "suffix": "p. 7" }, { "key": "b_c" },
        ] })
    );
    assert_eq!(
        c.islands[4]
            .slots
            .values()
            .map(|s| s.islands.len())
            .sum::<usize>(),
        2
    );
    let (c, _) = outline("<table>\n<tr><td>@fig:x</td><td>a\\* @fig:y b</td></tr>\n</table>");
    let held: usize = c.islands[0].slots.values().map(|s| s.islands.len()).sum();
    assert_eq!(held, 2, "a bare reference in an HTML cell");
    for text in [
        "`[@a]`",
        "[@a](https://x.y)",
        "![@fig:x](a.png)",
        "\\[@a]",
        "[see @a]",
        "[-@a]",
        "\\@fig:x",
        "&#64;fig:x",
        "mail a@b.org",
        "@nibs",
        "```\n@fig:x\n```",
    ] {
        let (c, _) = outline(text);
        assert!(
            c.islands.iter().all(|i| i.island_type.as_str() != "ref"),
            "{text}"
        );
    }
    outline("[@a]: not a definition");
    outline("x![@a](b)");
    outline("**@fig:x**-y _[@a]_ @fig:x-y");
    outline("[@a~b; @c~d] [@a<b>c] [@a$b] $x$ [@_a_b; @c:_d]");
    outline("[@k, c\\; d\\] \\@ \\*e\\*]");
}

#[test]
fn a_superscript_and_a_subscript_pair_as_an_underline_does() {
    let (c, _) = outline("H<sub>2</sub>O x<sup>**2** a</sup> <u>a<sup>b</u>c</sup>");
    let kinds = |k: MarkKind| c.marks.iter().filter(|m| m.kind == k).count();
    assert_eq!(
        (kinds(MarkKind::Subscript), kinds(MarkKind::Superscript)),
        (1, 2)
    );
    let open = from_markdown("x<sup>2").unwrap();
    assert_eq!(open.warnings[0].construct.to_string(), "sup");
}

/// `[^1][…]` reads as a reference link, so a bracketed reference after a
/// footnote reference parts from it.
#[test]
fn a_bracketed_reference_after_a_footnote_reference_round_trips() {
    for md in [
        "Claim[^1]<!-- -->[@lee, p. 3].\n\n[^1]: A note.",
        "[@a][@b]",
        "[^1][^2]\n\n[^1]: A.\n\n[^2]: B.",
        "@{a} [p. 1][@b]",
    ] {
        let (c, _) = outline(md);
        assert!(c.text.chars().all(|ch| ch != '['), "{md}: {:?}", c.text);
    }
}

/// White space the source spells as text, an entity or a line break, stays
/// at the end of a heading or caption before its label.
#[test]
fn a_label_after_spelled_white_space_keeps_it() {
    for md in ["# A<br> {#sec:x}", "# A&#32; {#sec:x}"] {
        let (c, _) = outline(md);
        assert!(c.text.starts_with("A "), "{md}: {:?}", c.text);
    }
}
