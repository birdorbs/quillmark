//! What a markdown import reads as structure, by the value's shape. A value
//! that holds no block reads the syntax that would open one as its
//! characters, so `1. 123 OG/CC` in an address is that text and no list.
//!
//! [`admitting`] rewrites the markdown ahead of the import, which reads one
//! grammar: the characters and line ends the import would replace are replaced,
//! each line that would open a block takes a backslash escape, a line inside a
//! code span joins the one before it, an indent drops, and a one-line value's
//! newlines are spaces.

use std::borrow::Cow;

use pulldown_cmark::{Event, Parser};

use super::import::options;
use super::normalize::{admitted, fence_opener};
use super::{carrier, html};

/// What a value admits beyond marked text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    /// One line: a newline is a space, and block syntax is text.
    Line,
    /// Lines and paragraphs: block syntax is text.
    Lines,
    /// Every block.
    Blocks,
}

/// `markdown` as the import reads it under `admit`.
pub fn admitting(markdown: &str, admit: Admit) -> Cow<'_, str> {
    if admit == Admit::Blocks {
        return Cow::Borrowed(markdown);
    }
    let mut lines: Vec<String> = Vec::new();
    let markdown = admitted(markdown);
    for line in markdown.split('\n') {
        let text = line.trim_start_matches([' ', '\t']);
        match lines.last_mut() {
            Some(last) if admit == Admit::Line && !text.is_empty() && joins(last) => {
                last.push(' ');
                last.push_str(text);
            }
            _ => lines.push(text.to_owned()),
        }
    }
    let mut out = String::with_capacity(markdown.len() + 8);
    let mut n = 0;
    while n < lines.len() {
        if n > 0 {
            out.push('\n');
        }
        let end = lines[n..]
            .iter()
            .position(String::is_empty)
            .map_or(lines.len(), |len| n + len);
        paragraph(&lines[n..end], &mut out);
        n = end.max(n + 1);
    }
    Cow::Owned(out)
}

/// Writes the paragraph `lines` with each line's block opener escaped. A line
/// that opens inside a code span, where a backslash is literal, joins the line
/// before it with a space, which is what the span reads its newline as.
fn paragraph(lines: &[String], out: &mut String) {
    let start = out.len();
    write(lines, &[], out);
    let spanned = spanned_lines(&out[start..]);
    if !spanned.is_empty() {
        out.truncate(start);
        write(lines, &spanned, out);
    }
    escape_definition(out, start);
}

fn write(lines: &[String], spanned: &[usize], out: &mut String) {
    for (n, line) in lines.iter().enumerate() {
        if spanned.binary_search(&n).is_ok() {
            out.push(' ');
            out.push_str(line);
            continue;
        }
        if n > 0 {
            out.push('\n');
        }
        literal(line, n > 0, out);
    }
}

/// The lines of `paragraph` past its first that open inside a code span.
fn spanned_lines(paragraph: &str) -> Vec<usize> {
    if !paragraph.contains('`') {
        return Vec::new();
    }
    let mut spans = Parser::new_ext(paragraph, options())
        .into_offset_iter()
        .filter_map(|(event, range)| matches!(event, Event::Code(_)).then_some(range))
        .peekable();
    paragraph
        .match_indices('\n')
        .enumerate()
        .filter(|(_, (at, _))| {
            while spans.next_if(|span| span.end <= *at).is_some() {}
            spans.peek().is_some_and(|span| span.start < *at)
        })
        .map(|(n, _)| n + 1)
        .collect()
}

/// Whether a one-line value's next line folds onto `line` with a space: it
/// holds text and ends in no hard break.
fn joins(line: &str) -> bool {
    !line.is_empty() && !line.ends_with('\\') && !line.ends_with("  ")
}

/// Escapes the bracket opening the paragraph at `start` when the paragraph
/// opens with a link reference definition, whose label and destination can
/// span lines.
fn escape_definition(out: &mut String, start: usize) {
    let paragraph = &out[start..];
    if paragraph.starts_with('[')
        && Parser::new_ext(paragraph, options())
            .reference_definitions()
            .iter()
            .next()
            .is_some()
    {
        out.insert(start, '\\');
    }
}

/// `line`, its indent gone, with the character that would open a block
/// escaped. `continues` is whether the line before it holds text.
fn literal(line: &str, continues: bool, out: &mut String) {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &line[digits..];
    if (1..=9).contains(&digits) && rest.starts_with(['.', ')']) && ends_marker(&rest[1..]) {
        out.push_str(&line[..digits]);
        out.push('\\');
        out.push_str(rest);
        return;
    }
    if opens_block(line) || opens_html(line, continues) {
        out.push('\\');
    }
    out.push_str(line);
}

/// Whether what follows a list or heading marker lets it be one.
fn ends_marker(after: &str) -> bool {
    after.is_empty() || after.starts_with([' ', '\t'])
}

fn opens_block(line: &str) -> bool {
    let only = |set: &[char]| !line.is_empty() && line.chars().all(|c| set.contains(&c));
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    line.starts_with('>')
        || ((1..=6).contains(&hashes) && ends_marker(&line[hashes..]))
        || (line.starts_with(['-', '+', '*']) && ends_marker(&line[1..]))
        || fence_opener(line).is_some()
        || line.starts_with("$$")
        // A thematic break or a setext underline.
        || only(&['*', ' ', '\t'])
        || only(&['_', ' ', '\t'])
        || only(&['=', ' ', '\t'])
        // A setext underline, a thematic break or a table's delimiter row.
        || (line.contains('-') && only(&['-', '|', ':', ' ', '\t']))
        // A link reference or footnote definition, which reads as no text.
        || label_end(line).is_some_and(|end| line[end..].starts_with("]:"))
}

/// The offset of the bracket closing the label `line` opens with, the first
/// no backslash escapes.
fn label_end(line: &str) -> Option<usize> {
    let mut escaped = false;
    line.strip_prefix('[')?;
    line.bytes().position(|b| {
        let closes = b == b']' && !escaped;
        escaped = b == b'\\' && !escaped;
        closes
    })
}

/// Whether `line` opens an HTML block: a table, or markup the import drops
/// with the text after it read as blocks. A carrier tag alone on its line
/// passes, unless it opens or closes a figure, and so does any other tag
/// alone on a line that continues a paragraph, which it cannot interrupt.
fn opens_html(line: &str, continues: bool) -> bool {
    match (html::block_start(line), html::tag_at(line, 0)) {
        (None, _) => false,
        (Some(html::BlockKind::Open), Some(tag)) if !html::is_block_name(tag.name) => {
            match carrier::element(tag.name) {
                Some(name) => name == carrier::FIGURE,
                None => !continues,
            }
        }
        (Some(_), _) => true,
    }
}

#[cfg(test)]
mod tests {
    mod properties;

    use super::*;
    use crate::markdown::{from_markdown, from_markdown_admitting};
    use crate::view::plaintext;

    fn lines(markdown: &str) -> crate::model::Content {
        from_markdown_admitting(markdown, Admit::Lines)
            .unwrap()
            .content
    }

    #[test]
    fn syntax_a_field_of_lines_does_not_admit_is_its_characters() {
        for typed in [
            "1. 123 OG/CC",
            "2) 123 MXG/CC",
            "- 123 MSG/CC",
            "+ one",
            "* one",
            "# 1 priority",
            "> quoted",
            "---",
            "***",
            "___",
            "```",
            "~~~",
            "$$",
            "$$ x",
            "    indented",
            "[OPR]: 123 CS/SCX",
            "<!-- c --> # one",
            "<div>",
        ] {
            let content = lines(typed);
            assert!(content.is_lines(), "{typed:?}");
            assert_eq!(plaintext(&content), typed.trim_start(), "{typed:?}");
        }
    }

    #[test]
    fn a_display_math_fence_is_its_characters() {
        let typed = "$$\nx\n$$";
        let content = lines(typed);
        assert!(content.is_lines(), "{content:?}");
        assert_eq!(plaintext(&content), typed);
    }

    #[test]
    fn a_line_under_another_is_no_heading_and_no_table() {
        for typed in [
            "JOHN B. SMITH\n---",
            "Title\n===",
            "a | b\n--- | ---\nc | d",
        ] {
            let content = lines(typed);
            assert!(content.is_lines(), "{typed:?}");
            assert_eq!(content.blocks.len(), 1, "{typed:?}");
            assert_eq!(
                plaintext(&content).lines().count(),
                typed.lines().count(),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn a_definition_spanning_lines_is_its_characters() {
        for typed in ["[\n[a]:0", "[a\nb]: 0", "[a]:\n0"] {
            for (admit, newline) in [(Admit::Line, " "), (Admit::Lines, "\n")] {
                let content = from_markdown_admitting(typed, admit).unwrap().content;
                assert_eq!(
                    plaintext(&content),
                    typed.replace('\n', newline),
                    "{typed:?} {admit:?}"
                );
            }
        }
    }

    #[test]
    fn a_code_span_across_lines_holds_its_lines_as_typed() {
        for typed in ["`code\n- b`", "``a\n# b\n1. c``", "x `a\n```\nb` y"] {
            for admit in [Admit::Line, Admit::Lines] {
                let content = from_markdown_admitting(typed, admit).unwrap().content;
                assert!(content.is_lines(), "{typed:?} {admit:?}");
                assert_eq!(
                    content,
                    from_markdown(&typed.replace('\n', " ")).unwrap().content,
                    "{typed:?} {admit:?}"
                );
            }
        }
    }

    #[test]
    fn a_figure_tag_is_its_characters() {
        for typed in [
            "<qm-figure>\na\n</qm-figure>",
            "a\n<qm-figure columns=\"2\">",
        ] {
            let content = lines(typed);
            assert!(content.is_lines(), "{typed:?}");
            assert_eq!(plaintext(&content), typed);
        }
    }

    #[test]
    fn a_reference_reads_on_one_line() {
        let content = from_markdown_admitting("See @fig:a and [@b]", Admit::Line)
            .unwrap()
            .content;
        assert!(content.is_inline());
        assert_eq!(content.islands.len(), 2);
    }

    #[test]
    fn marks_still_read() {
        let content = lines("*ACC*/A6\n**123 OG**/CC");
        assert_eq!(plaintext(&content), "ACC/A6\n123 OG/CC");
        assert_eq!(content.marks.len(), 2);
        for (typed, read) in [
            ("```make``` builds it", "make builds it"),
            ("[a](u)]: x", "a]: x"),
        ] {
            assert_eq!(plaintext(&lines(typed)), read, "{typed:?}");
        }
    }

    #[test]
    fn a_blank_line_is_a_paragraph_break_and_a_newline_a_line_break() {
        let content = lines("one\ntwo\n\nthree");
        assert_eq!(content.blocks.len(), 2);
        assert_eq!(
            content,
            from_markdown("one\\\ntwo\n\nthree").unwrap().content
        );
    }

    #[test]
    fn a_one_line_value_reads_a_newline_as_a_space() {
        let content = from_markdown_admitting("A long\nsubject\n", Admit::Line)
            .unwrap()
            .content;
        assert!(content.is_inline());
        assert_eq!(plaintext(&content), "A long subject");
        let listed = from_markdown_admitting("1. Introduction", Admit::Line)
            .unwrap()
            .content;
        assert!(listed.is_inline());
        assert_eq!(plaintext(&listed), "1. Introduction");
    }

    #[test]
    fn every_block_reads_where_blocks_are_admitted() {
        let content = from_markdown_admitting("- one\n- two", Admit::Blocks)
            .unwrap()
            .content;
        assert!(!content.is_lines());
        assert_eq!(admitting("- one", Admit::Blocks), "- one");
    }
}
