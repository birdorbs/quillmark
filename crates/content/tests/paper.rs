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
        "<qm-figure>\n\n- x\n\n</qm-figure>\n\n: A list. {.algorithm}",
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
    let (c, _) = outline("![s](a.png)\n\n: C {#fig:x .algorithm placement=top span=page}");
    assert_eq!(
        attrs(&c),
        [json!({
            "label": "fig:x", "kind": "algorithm",
            "placement": "top", "span": "page",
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
        "<qm-figure>\n\nx\n\n</qm-figure>\n\n: one\n\n: two",
        "<qm-figure>\n\nx\n\n: in a pair, under a paragraph\n\n</qm-figure>\n\ny\n\n: z",
        "![s](a.png)\n\n\\: escaped",
        "- ![s](a.png)\n\n: outside the item",
        "Term\n: description",
    ] {
        let (c, blocks) = outline(md);
        assert_eq!(blocks.last().unwrap(), "para", "{md}");
        assert!(c.text.contains(':'), "{md}");
    }
}

#[test]
fn a_caption_is_of_the_block_right_above_it_a_closed_pair_included() {
    let two = "<qm-figure columns=\"2\">\n\n![](dawn.png)\n\n: Dawn. {#fig:dawn}\n\n![](dusk.png)\n\n</qm-figure>\n\n: The Sun twice. {#fig:two}";
    let (c, blocks) = outline(two);
    assert_eq!(
        blocks,
        [
            "figure/figure/para",
            "figure/figure/caption",
            "figure/para",
            "figure/caption",
        ]
    );
    assert_eq!(
        attrs(&c),
        [
            json!({ "label": "fig:two", "columns": 2 }),
            json!({ "label": "fig:dawn" })
        ]
    );
    assert_eq!(to_markdown(&c), two);
    // The one `: ` line of a pair is its block's, columns or none.
    for open in ["<qm-figure>", "<qm-figure columns=\"2\">"] {
        let (_, blocks) = outline(&format!(
            "{open}\n![](a.png)\n\n![](b.png)\n\n: B.\n</qm-figure>\nafter"
        ));
        assert_eq!(
            blocks,
            [
                "figure/para",
                "figure/figure/para",
                "figure/figure/caption",
                "para"
            ]
        );
    }
}

#[test]
fn a_figure_markdown_cannot_place_as_stored_keeps_what_it_says() {
    let figure = |attrs: Value, kinds: &[&str]| {
        let blocks: Vec<Value> = kinds
            .iter()
            .enumerate()
            .map(|(i, k)| json!({ "id": format!("b{i}"), "kind": k, "path": ["f0"] }))
            .collect();
        let text = vec!["x"; kinds.len()].join("\n");
        let value = json!({
            "text": text, "blocks": blocks,
            "containers": [{ "id": "f0", "kind": "figure", "attrs": attrs }],
        });
        to_markdown(&Content::from_value(&value).unwrap())
    };
    assert_eq!(
        figure(json!({}), &["caption", "code"]),
        "```\nx\n```\n\n: x"
    );
    assert_eq!(
        figure(json!({ "label": "a" }), &["code"]),
        "```\nx\n```\n\n: {#a}"
    );
}

#[test]
fn a_tag_no_other_closes_is_absent_and_reported() {
    let read = from_markdown(
        "<qm-figure columns=\"2\">\n\n![](a.png)\n\n: A.\n\n- <qm-figure width=\"9\">\n\n  y",
    )
    .unwrap();
    assert_eq!(read.content.containers.len(), 3);
    let names: Vec<String> = read
        .warnings
        .iter()
        .map(|w| format!("{} {}", w.construct, w.count))
        .collect();
    assert_eq!(names, ["qm-figure 2", "qm-figure[width] 1"]);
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
        ("![](a.png)\n\n: C {columns=2}", "\u{fffc}\nC {columns=2}"),
        ("![](a.png){width=0%}", "\u{fffc}{width=0%}"),
    ] {
        assert_eq!(outline(md).0.text, text, "{md}");
    }
}

#[test]
fn a_reference_is_an_island_wherever_an_equation_is() {
    let (c, _) = outline(
        "As @fig:sun, [see @a, p. 7; @b_c] and @{d} [ch. 2] say.[^1]\n\n| [@x] |\n| --- |\n| @tbl:y |\n\n[^1]: Note [-@z].",
    );
    let refs: Vec<&str> = c.islands.iter().map(|i| i.island_type.as_str()).collect();
    assert_eq!(refs, ["ref", "ref", "ref", "footnote", "table"]);
    assert_eq!(
        c.islands[1].props,
        json!({ "items": [
            { "key": "a", "prefix": "see", "suffix": "p. 7" }, { "key": "b_c" },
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
    outline("[a \\; b\\] \\@ @k, c\\; d \\*e\\*]");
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
