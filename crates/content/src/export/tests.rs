use super::*;
use crate::markdown::{from_markdown, to_markdown, to_markdown_annotated};
use crate::model::{
    Anchor, BlockKind, Content, HARD_BREAK, Island, IslandType, Mark, MarkKind, NOTE_SLOT,
};

fn content(md: &str) -> Content {
    from_markdown(md).unwrap().content
}

/// One paragraph of `text`, a `\n` in it a hard break, holding `marks` and
/// `islands` as an editor writes them.
fn paragraph(text: &str, marks: Vec<Mark>, islands: Vec<Island>) -> Content {
    let mut c = Content {
        text: text.replace('\n', &HARD_BREAK.to_string()),
        marks,
        islands,
        ..Content::empty()
    };
    c.normalize();
    assert_eq!(c.validate(), Ok(()), "hand-built content invalid");
    c
}

fn marked(text: &str, marks: Vec<Mark>) -> Content {
    paragraph(text, marks, Vec::new())
}

fn link(start: usize, end: usize) -> Mark {
    Mark::new(start, end, MarkKind::Link { url: "u".into() })
}

fn note(text: &str, id: &str) -> Island {
    Island::new(id, IslandType::Footnote)
        .with_slots([(NOTE_SLOT.to_string(), paragraph(text, vec![], vec![]))].into())
}

/// Markdown whose content exports to markdown that imports the same: each is
/// a spelling where the obvious export reads back as something else.
#[test]
fn a_corner_of_markdown_is_a_fixed_point() {
    for md in [
        // A `!` before a link is text, not the `!` of an image.
        "wow!![i](y)",
        // A `$` in a destination pairs with no `$` before it.
        "AA<A0:$>",
        "x \\$y [a](<b $>)",
        "![a\\$](b$)",
        // A mark or an image inside a link's text.
        "[a ![cat](cat.png) b](https://e.com)",
        "[the `code` <u>docs</u>](u)",
        "**[the code docs](u)**",
        // A bullet's marker and a rule can spell one token, and nested empty
        // bullets spell a rule themselves.
        "* ---",
        "- - ***",
        "1. ---",
        "- a\n- ***\n- c",
        "- a\n\n+ ***\n\n+ b",
        "> + + +",
        "+ + +\n    + a",
        // A task marker reads only before a paragraph's text or a space.
        "- [x] a\n\n- [ ]\n  # h",
        "- a\n\n  - [ ] ",
        // A code span's edge backtick or space needs its pad.
        "`` `a` ``",
        "`` ` ``",
        "`  a  `",
        "`  `",
        // Text spelling an entity or a closing `#` run.
        "copyright \\&copy; sign",
        "# heading \\#\\#",
        // Marks whose delimiters would merge with their neighbour's.
        "__a**__*b*",
        "౸~~*¡± ±*~~",
        "**a±**_b_**c**",
        "__*__*౸*__a**0__",
        // A family's own text, and nested pairs written flat.
        "<qm-span family=\"A\">a<qm-span family=\"B\">b</qm-span>c</qm-span>",
        "| <qm-span family=\"A&#x7C;B &quot;C&quot;\">a</qm-span> |\n| --- |",
        // A cell's breaks, and text spelling one.
        "| h |\n| --- |\n| <br>a<br><br>b<br> |",
        "| h |\n| --- |\n| \\<br> |",
    ] {
        let rt = content(md);
        let out = to_markdown(&rt);
        assert_eq!(content(&out), rt, "{md:?} wrote {out:?}");
    }
}

/// A reference abutting what would read it as a link or a definition
/// escapes that char; a note opening on what would open a block escapes
/// it, a line break in it written as `<br>`.
#[test]
fn a_footnote_reference_and_its_note_round_trip() {
    let rt = paragraph(
        "\u{FFFC}: a\u{FFFC}(b)",
        vec![],
        vec![note("# x\ny", "isl-0"), note("1. z", "isl-1")],
    );
    let md = to_markdown(&rt);
    assert_eq!(md, "[^1]\\: a[^2]\\(b)\n\n[^1]: \\# x<br>y\n\n[^2]: 1\\. z");
    assert_eq!(content(&md), rt);
}

/// Link text holds no footnote reference, so a link over one parts around
/// it: the text and the note come back, the link as two.
#[test]
fn a_link_over_a_footnote_reference_parts_around_it() {
    let rt = paragraph("a\u{FFFC}b", vec![link(0, 3)], vec![note("n", "isl-0")]);
    let md = to_markdown(&rt);
    assert_eq!(md, "[a](u)[^1]<!---->[b](u)\n\n[^1]: n");
    let back = content(&md);
    assert_eq!((&back.text, &back.islands), (&rt.text, &rt.islands));
    assert_eq!(back.marks.len(), 2);
}

/// An equation writes between its delimiters, and a `$` of the text
/// escapes only where another `$` or an equation could pair with it.
#[test]
fn math_and_the_dollars_beside_it_round_trip() {
    for md in [
        "a$x^2$ costs \\$5",
        "\\$5 or \\$6",
        "$5",
        "$$\\frac{a}{b}$$",
        "p$\\{a\\} \\$$q",
        "| \\$a\\$ |\n| --- |",
    ] {
        assert_eq!(to_markdown(&content(md)), md);
    }
}

/// TeX reads back between its delimiters only where it opens and closes
/// on no space, holds no bare `$`, and balances its braces.
#[test]
fn tex_is_writable_where_its_delimiters_read_it_back() {
    for (tex, display, writable) in [
        ("x", false, true),
        ("a \\$ b", false, true),
        ("\\{", false, true),
        ("", false, false),
        ("", true, true),
        ("a$b", false, false),
        ("{a", false, false),
        ("a}", true, false),
    ] {
        assert_eq!(tex_is_writable(tex, display), writable, "{tex:?} {display}");
    }
}

/// Markdown spells an empty paragraph, and an empty line between hard
/// breaks, with nothing: beside other content each writes nothing, where a
/// list item's would push what follows out of the list. A container's only
/// line keeps it.
#[test]
fn an_empty_line_beside_other_content_writes_nothing() {
    let emptied = |md: &str| {
        let mut c = content(md);
        c.text = c.text.replace('a', "");
        c.normalize();
        c
    };
    for (rt, md) in [
        (marked("x\n\nb", vec![]), "x\nb"),
        (emptied("a\n\nb"), "b"),
        (emptied("- [x] a\n\n  b"), "- [x] b"),
        (emptied("- [x] a\n  - b"), "- [x]\n  - b"),
        (emptied("> a\n>\n> b"), "> b"),
        (emptied("- [ ] a"), "- [ ] "),
    ] {
        assert_eq!(to_markdown(&rt), md);
        assert_eq!(to_markdown(&content(md)), md);
    }
}

/// A heading whose text would open a card keeps it as text, `::` escaped, and
/// one that would not is written plainly.
#[test]
fn a_heading_never_spells_a_card_line() {
    for (text, want) in [
        ("Rust :: paths", r"## Rust \:: paths"),
        ("chapter ::", r"## chapter \::"),
        ("A::b", "## A::b"),
        ("two words :: x", "## two words :: x"),
    ] {
        let mut rt = marked(text, vec![]);
        rt.blocks[0].kind = BlockKind::heading(1);
        let md = to_markdown(&rt);
        assert_eq!(md, want);
        assert_eq!(content(&md), rt);
        assert_eq!(crate::markdown::card_line(&md[3..]), None);
    }
}

/// Markdown strips space and tab from a line's edges, behind a prefix too,
/// and a trailing space keeps a heading's `#` out of its closing sequence.
#[test]
fn a_headings_edge_whitespace_survives_export() {
    for text in [" foo", "foo   ", "   ", "  # not a heading", "a # "] {
        let mut rt = marked(text, vec![]);
        rt.blocks[0].kind = BlockKind::heading(2);
        let md = to_markdown(&rt);
        assert_eq!(content(&md), rt, "{text:?} wrote {md:?}");
    }
}

/// The verify-and-drop net wraps its probe in `,…,`, so it cannot see the
/// indented code block an unescaped edge run opens: the escape is the only
/// thing holding this line.
#[test]
fn a_marked_line_with_edge_whitespace_keeps_its_delimiters_out_of_the_text() {
    let rt = marked("    foo", vec![Mark::new(4, 7, MarkKind::Strong)]);
    assert_eq!(content(&to_markdown(&rt)), rt);
}

/// The island writes its line whole, so a mark reaching over its slot
/// projects as nothing: `[<pipe table>](u)` would re-import as prose with the
/// table gone.
#[test]
fn a_mark_reaching_over_a_block_islands_slot_does_not_wrap_its_markup() {
    let mut rt = content("a\n\n| h |\n| --- |\n| c |\n\nbc");
    rt.marks = vec![link(0, 6)];
    rt.normalize();
    assert_eq!(
        to_markdown(&rt),
        "[a](u)\n\n| h |\n| --- |\n| c |\n\n[bc](u)"
    );
}

/// A code span is emitted verbatim, so it splits around an island's slot and
/// at a link's edge, and a formatting mark clips to the text outside it.
#[test]
fn a_code_span_parts_where_it_cannot_reach() {
    let code = |start, end| Mark::new(start, end, MarkKind::Code);
    for (marks, want) in [
        (vec![code(2, 6), link(0, 4)], "[ab`cd`](u)`ef`"),
        (vec![code(0, 6), link(2, 4)], "`ab`[`cd`](u)`ef`"),
        (
            vec![code(2, 6), Mark::new(0, 4, MarkKind::Strong)],
            "**ab**`cdef`",
        ),
    ] {
        assert_eq!(to_markdown(&marked("abcdef", marks)), want);
        assert_eq!(content(want).text, "abcdef");
    }
    let mut rt = content("a ![x](y.png) b");
    rt.marks.push(code(0, 5));
    rt.normalize();
    assert_eq!(to_markdown(&rt), "`a `![x](y.png)` b`");
}

/// A row splits its cells at a `|` inside a code span or a link
/// destination too, so export writes it `\|` there as in text.
#[test]
fn a_pipe_in_a_cells_code_span_or_link_url_stays_in_its_cell() {
    for (body, text) in [
        ("a \\| b", "a | b"),
        ("`a\\\\|b`", "a\\|b"),
        ("[x](<https://e.com/a\\\\\\|b c>)", "x"),
    ] {
        let md = format!("| h |\n| --- |\n| {body} |");
        let rt = content(&md);
        assert_eq!(crate::view::cells(&rt.islands[0])[1].text, text, "{md:?}");
        assert_eq!(to_markdown(&rt), md);
    }
}

/// An HTML cell's text writes so no `<` reads as a tag and no `&` as an
/// entity, a link destination holding a table tag included, and a `|`
/// needs no escape there. A code span never holds a table tag, so a code
/// mark over one writes it as escaped text between the spans either side.
#[test]
fn an_html_cell_writes_what_would_read_as_markup() {
    let mut rt = content("<table><tr><td>x</td></tr></table>");
    let url = "td x</tr>".to_string();
    let cell = marked(
        "a | </td> &amp; <tr> x",
        vec![
            Mark::new(2, 9, MarkKind::Code),
            Mark::new(16, 20, MarkKind::Link { url }),
        ],
    );
    *rt.islands[0].slots.values_mut().next().unwrap() = cell;
    let md = to_markdown(&rt);
    assert_eq!(
        md,
        "<table>\n<tbody>\n<tr><td>a `| `\\</td> \\&amp; [\\<tr>](<td x\\</tr\\>>) x</td></tr>\n</tbody>\n</table>"
    );
    let back = from_markdown(&md).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(to_markdown(&back.content), md);
}

/// A line ending in a `url` has no destination spelling at all, so the
/// writer percent-encodes it, and the link or image survives.
#[test]
fn a_url_carrying_a_line_ending_is_percent_encoded() {
    let image = Island::new("isl-0", IslandType::Image)
        .with_props(serde_json::json!({"alt": "a", "src": "u\rv"}));
    let url = "a\nb".to_string();
    let rt = paragraph(
        "t \u{FFFC}",
        vec![Mark::new(0, 1, MarkKind::Link { url })],
        vec![image],
    );
    assert_eq!(to_markdown(&rt), "[t](a%0Ab) ![a](u%0Dv)");
}

#[test]
fn an_ordered_marker_saturates_past_u64() {
    let mut rt = content("1. x\n2. y");
    rt.containers[0].kind = crate::model::ContainerKind::List {
        ordered: true,
        start: u64::MAX,
    };
    assert_eq!(rt.validate(), Ok(()));
    let marker = format!("{}. ", u64::MAX);
    assert_eq!(to_markdown(&rt).matches(&marker).count(), 2);
}

/// [`marked`] holding `anchors`, each an id and its range.
fn anchored(text: &str, marks: Vec<Mark>, anchors: &[(&str, usize, usize)]) -> Content {
    let mut c = marked(text, marks);
    c.anchors = anchors
        .iter()
        .map(|&(id, start, end)| Anchor::new(id, start, end))
        .collect();
    c.normalize();
    c
}

fn tag(id: &str) -> String {
    format!("<qm-anchor ref=\"{id}\"></qm-anchor>")
}

/// A tag sits after the delimiters closing at its position and before those
/// opening there, so it parts no delimiter run from its text. A range anchor
/// reads as its start, and two anchors at one position spell in id order.
#[test]
fn a_tag_sits_between_the_marks_closing_and_opening_at_its_start() {
    let rt = anchored(
        "abcd ef",
        vec![
            Mark::new(0, 2, MarkKind::Strong),
            Mark::new(2, 4, MarkKind::Strike),
        ],
        &[("range", 2, 7), ("close", 4, 4), ("also", 4, 4)],
    );
    let read = to_markdown_annotated(&rt);
    assert_eq!(
        read.markdown,
        format!(
            "**ab**{}~~cd~~{}{} ef",
            tag("range"),
            tag("also"),
            tag("close")
        )
    );
    assert!(read.anchors.iter().all(|a| a.line == "abcd ef"));
}

/// A code span or link has no position inside it a tag could take without
/// becoming its text, so the tag moves to the span's start, marked
/// `at="span"` so a revise pins nothing by it.
#[test]
fn a_tag_inside_a_code_span_or_link_moves_to_its_start() {
    let rt = anchored(
        "run code at site",
        vec![Mark::new(4, 8, MarkKind::Code), link(12, 16)],
        &[("c", 6, 6), ("l", 14, 15)],
    );
    assert_eq!(
        to_markdown_annotated(&rt).markdown,
        "run <qm-anchor at=\"span\" ref=\"c\"></qm-anchor>`code` at \
         <qm-anchor at=\"span\" ref=\"l\"></qm-anchor>[site](u)"
    );
}

/// A code-block line, a block island's line and an empty line have no
/// inline slot that keeps their structure, so they hold no tag; their
/// anchors are still listed, and so is a table cell's, after the table's
/// own and with its cell's text.
#[test]
fn a_line_with_no_inline_slot_holds_no_tag() {
    let mut rt = content("```\nfn a() {}\n```\n\n| h |\n| --- |\n| c |\n\n- a\n-\n- b");
    assert_eq!(rt.text, format!("fn a() {{}}\n{ISLAND_SLOT}\na\n\nb"));
    rt.anchors.extend([
        Anchor::new("code", 3, 3),
        Anchor::new("table", 10, 10),
        Anchor::new("empty", 14, 14),
    ]);
    let cell = rt.islands[0]
        .slots
        .values_mut()
        .find(|slot| slot.text == "c");
    cell.unwrap().anchors.push(Anchor::new("cell", 0, 1));
    rt.normalize();
    assert_eq!(rt.validate(), Ok(()));

    let read = to_markdown_annotated(&rt);
    assert_eq!(read.markdown, to_markdown(&rt));
    let lines: Vec<(&str, &str)> = read
        .anchors
        .iter()
        .map(|a| (a.id.as_str(), a.line.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("code", "fn a() {}"),
            ("table", ""),
            ("cell", "c"),
            ("empty", "")
        ]
    );
}

/// Every tag on a line moves to its end where a tag in place would change
/// what the line imports to, marked `at="line"`, and none is written where
/// the end changes it too. The lines and points here are hand-made, so
/// each case is met.
#[test]
fn a_line_its_tags_would_change_holds_them_at_its_end_or_not_at_all() {
    // `!` and `[x](u)` parted by a tag are text and a link, not an image.
    assert_eq!(
        annotate("![x](u) y".into(), &[0, 1], &[(1, "t")]),
        "![x](u) y<qm-anchor at=\"line\" ref=\"t\"></qm-anchor>"
    );
    // A trailing `\` escapes the `<` that would open the tag.
    assert_eq!(annotate("a\\".into(), &[0, 1, 2], &[(2, "t")]), "a\\");
}

/// The marks an editor can lay over a line, however they cross, stack or meet
/// punctuation. The line holds no whitespace, which a delimiter cannot stand
/// against.
#[test]
fn every_formatting_mark_reads_back() {
    use proptest::prelude::*;
    let kind = prop::sample::select(vec![
        MarkKind::Strong,
        MarkKind::Emph,
        MarkKind::Strike,
        MarkKind::Underline,
        MarkKind::Link { url: "u".into() },
        MarkKind::FontFamily { name: "A".into() },
        MarkKind::FontFamily { name: "B".into() },
    ]);
    let text = prop::collection::vec(
        prop::sample::select("ab1で「」。.:%*_~👍".chars().collect::<Vec<_>>()),
        1..10,
    );
    let marks = prop::collection::vec((0..10usize, 1..10usize, kind), 1..7);
    proptest!(|(text in text, marks in marks)| {
        let marks = marks
            .into_iter()
            .map(|(at, len, kind)| {
                let start = at % text.len();
                Mark::new(start, (start + len).min(text.len()), kind)
            })
            .collect();
        let rt = marked(&text.iter().collect::<String>(), marks);
        let md = to_markdown(&rt);
        prop_assert_eq!(&from_markdown(&md).unwrap().content, &rt, "{}", md);
    });
}
