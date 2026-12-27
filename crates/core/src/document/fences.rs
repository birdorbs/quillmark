//! Line-oriented scanner splitting a file into its root and its cards.
//!
//! A `# word ::` line at column zero opens a card, and a `yaml` fence on the
//! next line that is not blank holds its fields; a file opens the same way,
//! its `# document ::` line optional, or a bare `# title` in its place. Everything else is text, where either is
//! literal inside a CommonMark fenced code block.
//!
//! Ordinary fences are read inside CommonMark containers, list items and block
//! quotes: a fence in a container closes where the container does, so a
//! column-zero line, which ends every container, is never shielded by one.

use std::borrow::Cow;

use crate::error::{Diagnostic, ParseError, Severity, diag_args};
use crate::path::DocPath;
use quillmark_content::markdown::normalize::fence_opener;
use quillmark_content::markdown::{CardLine, HtmlBlock, card_line};

use super::assemble::MetadataBlock;

pub(super) struct Lines<'a> {
    pub(super) source: &'a str,
    pub(super) starts: Vec<usize>, // byte offset of each line's first character
}

impl<'a> Lines<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        let mut starts = Vec::new();
        starts.push(0);
        for (i, b) in source.bytes().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        Self { source, starts }
    }
    pub(super) fn len(&self) -> usize {
        self.starts.len()
    }
    pub(super) fn line_start(&self, k: usize) -> usize {
        self.starts[k]
    }
    /// Byte position after line k's trailing `\n`, or end-of-source.
    pub(super) fn line_end_inclusive(&self, k: usize) -> usize {
        if k + 1 < self.starts.len() {
            self.starts[k + 1]
        } else {
            self.source.len()
        }
    }
    pub(super) fn line_text(&self, k: usize) -> &'a str {
        let start = self.starts[k];
        let mut end = self.line_end_inclusive(k);
        if end > start && self.source.as_bytes()[end - 1] == b'\n' {
            end -= 1;
        }
        if end > start && self.source.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        &self.source[start..end]
    }
    pub(super) fn is_blank(&self, k: usize) -> bool {
        is_blank(self.line_text(k))
    }
}

/// Whether nothing on line `k` shows, a no-break space included: such a line
/// parts no `#` line from its fields.
fn shows_nothing(lines: &Lines<'_>, k: usize) -> bool {
    lines.line_text(k).trim().is_empty()
}

/// CommonMark's blank line: spaces and tabs alone.
fn is_blank(text: &str) -> bool {
    text.bytes().all(|b| b == b' ' || b == b'\t')
}

/// `Some((char, run_len, is_closing))` when `line` opens a CommonMark fenced
/// code block, or closes the one named by `open_fence`.
pub(super) fn code_fence_on_line(
    line: &str,
    open_fence: Option<(u8, usize)>,
) -> Option<(u8, usize, bool)> {
    let (c, n, info) = fence_opener(line)?;
    match open_fence {
        Some((open_char, open_len)) => {
            (c == open_char && n >= open_len && info.trim_matches([' ', '\t']).is_empty())
                .then_some((c, n, true))
        }
        None => Some((c, n, false)),
    }
}

/// `text` with each tab widened to the next multiple-of-four column, the tab
/// stop CommonMark measures indentation by.
fn expand_tabs(text: &str) -> Cow<'_, str> {
    if !text.contains('\t') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut col = 0;
    for c in text.chars() {
        if c == '\t' {
            let width = 4 - col % 4;
            out.extend(std::iter::repeat_n(' ', width));
            col += width;
        } else {
            out.push(c);
            col += 1;
        }
    }
    Cow::Owned(out)
}

fn leading_spaces(text: &str) -> usize {
    text.bytes().take_while(|&b| b == b' ').count()
}

/// A list item opening `rest`.
struct ListMarker {
    /// The offset of its content column.
    width: usize,
    /// Whether it may interrupt a paragraph its line continues (CommonMark
    /// §5.2: not empty, and a bullet or an ordered item starting at 1).
    interrupts: bool,
    /// Whether nothing follows the marker on its line.
    empty: bool,
}

fn list_marker(rest: &str) -> Option<ListMarker> {
    let bytes = rest.as_bytes();
    let at = leading_spaces(rest);
    if at > 3 {
        return None;
    }
    let (end, starts_at_one) = match bytes.get(at)? {
        b'-' | b'+' | b'*' => (at + 1, true),
        b'0'..=b'9' => {
            let digits = bytes[at..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let end = at + digits;
            if digits > 9 || !matches!(bytes.get(end), Some(b'.' | b')')) {
                return None;
            }
            (end + 1, rest[at..end].trim_start_matches('0') == "1")
        }
        _ => return None,
    };
    let gap = bytes[end..].iter().take_while(|&&b| b == b' ').count();
    if end + gap == bytes.len() {
        return Some(ListMarker {
            width: end + 1,
            interrupts: false,
            empty: true,
        });
    }
    if gap == 0 {
        return None;
    }
    let width = if gap > 4 { end + 1 } else { end + gap };
    Some(ListMarker {
        width,
        interrupts: starts_at_one,
        empty: false,
    })
}

fn is_thematic_break(rest: &str) -> bool {
    let t = rest.trim_start_matches(' ');
    let Some(c) = t.bytes().next().filter(|c| matches!(c, b'-' | b'*' | b'_')) else {
        return false;
    };
    leading_spaces(rest) <= 3
        && t.bytes().all(|b| b == c || b == b' ' || b == b'\t')
        && t.bytes().filter(|&b| b == c).count() >= 3
}

/// A `=` or `-` run, which closes the paragraph above it as a setext heading.
fn is_setext_underline(rest: &str) -> bool {
    let t = rest.trim_matches(' ');
    leading_spaces(rest) <= 3
        && t.bytes()
            .next()
            .is_some_and(|c| (c == b'=' || c == b'-') && t.bytes().all(|b| b == c))
}

fn is_atx_heading(rest: &str) -> bool {
    let t = rest.trim_start_matches(' ');
    let hashes = t.bytes().take_while(|&b| b == b'#').count();
    leading_spaces(rest) <= 3
        && (1..=6).contains(&hashes)
        && matches!(t.as_bytes().get(hashes), None | Some(b' ' | b'\t'))
}

/// A CommonMark container block: a list item, by its content width and
/// whether it holds no content yet, or a block quote.
enum Container {
    Item { width: usize, empty: bool },
    Quote,
}

/// The content of a block-quote line `rest`, past its `>` and one space.
fn quote_content(rest: &str) -> Option<&str> {
    let at = leading_spaces(rest);
    let after = rest.get(at..).filter(|_| at <= 3)?.strip_prefix('>')?;
    Some(after.strip_prefix(' ').unwrap_or(after))
}

/// How many of the open `containers` `line` continues, outermost first, and
/// the line past them. A blank line ends a quote, and a list item that holds no
/// content yet: an item starts with at most one blank line (CommonMark §5.2).
fn continued<'a>(containers: &[Container], line: &'a str) -> (usize, &'a str) {
    let mut rest = line;
    for (depth, container) in containers.iter().enumerate() {
        rest = match container {
            Container::Item { empty: true, .. } if is_blank(rest) => return (depth, rest),
            Container::Item { .. } if is_blank(rest) => "",
            Container::Item { width, .. } if leading_spaces(rest) >= *width => &rest[*width..],
            Container::Quote => match quote_content(rest) {
                Some(quoted) => quoted,
                None => return (depth, rest),
            },
            Container::Item { .. } => return (depth, rest),
        };
    }
    (containers.len(), rest)
}

/// Whether `rest`, a line short of its containers, opens a block, so it ends
/// them instead of continuing their paragraph lazily. Any list item does: the
/// §5.2 restriction binds only a line that continues the paragraph's containers.
fn opens_block(rest: &str) -> bool {
    fence_opener(rest).is_some()
        || is_thematic_break(rest)
        || is_atx_heading(rest)
        || HtmlBlock::opening(rest, true).is_some()
        || quote_content(rest).is_some()
        || list_marker(rest).is_some()
}

/// A root fields block that nothing closes. Carried out of the scan so the
/// `MissingQuill` message names the malformation instead of describing the
/// shape the author already wrote.
pub(super) struct UnclosedRoot {
    pub(super) opener_line: usize,
    /// The first all-tilde line below the opener: a run too short to close it,
    /// or an indented one.
    pub(super) near_closer: Option<(usize, String)>,
    /// The last top-level key of the payload the author wrote.
    pub(super) last_field: Option<String>,
}

pub(super) struct FenceScan {
    /// The root and each card, or none where the file opens with no root.
    pub(super) sections: Vec<Section>,
    pub(super) warnings: Vec<Diagnostic>,
    pub(super) unclosed_root: Option<UnclosedRoot>,
}

/// The payload lines of a would-be block at `opener_k`: down to the first blank
/// or card line, which is where an author who forgot the closer stopped writing
/// YAML.
fn payload_lines<'a>(lines: &'a Lines<'a>, opener_k: usize) -> impl Iterator<Item = usize> + 'a {
    ((opener_k + 1)..lines.len())
        .take_while(|&j| !lines.is_blank(j) && card_line_at(lines.line_text(j)).is_none())
}

fn last_field_key(lines: &Lines<'_>, opener_k: usize) -> Option<String> {
    payload_lines(lines, opener_k)
        .map(|j| lines.line_text(j))
        .filter(|text| !text.starts_with(' '))
        .filter_map(|text| key_end(text).map(|end| text[..end].to_string()))
        .last()
}

/// Byte index of the `:` closing `line`'s leading key, or `None` when `line`
/// does not open with one. A key is `[a-zA-Z_][a-zA-Z0-9_]*`, optionally
/// `$`-prefixed for system keys.
fn key_end(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut i;
    if bytes[0] == b'$' {
        if bytes.len() < 2 || !(bytes[1].is_ascii_alphabetic() || bytes[1] == b'_') {
            return None;
        }
        i = 2;
    } else if bytes[0].is_ascii_alphabetic() || bytes[0] == b'_' {
        i = 1;
    } else {
        return None;
    }
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    (i < bytes.len() && bytes[i] == b':').then_some(i)
}

fn near_closer_below(lines: &Lines<'_>, opener_k: usize) -> Option<(usize, String)> {
    ((opener_k + 1)..lines.len()).find_map(|j| {
        let trimmed = lines.line_text(j).trim();
        (!trimmed.is_empty() && trimmed.bytes().all(|b| b == b'~'))
            .then(|| (j, trimmed.to_string()))
    })
}

/// One card as the scan found it, the root first.
pub(super) struct Section {
    /// `None` for the root.
    pub(super) kind: Option<String>,
    /// The title as its line writes it, past the `#` or the `::`.
    pub(super) title: Option<String>,
    pub(super) block: Option<MetadataBlock>,
    /// The bytes its text spans, the blank line above the next card included.
    pub(super) body: std::ops::Range<usize>,
}

/// The level and text of an ATX heading line, its closing `#`s dropped.
fn atx_heading(line: &str) -> Option<(usize, &str)> {
    if !is_atx_heading(line) {
        return None;
    }
    let text = line.trim_start_matches(' ');
    let level = text.bytes().take_while(|&b| b == b'#').count();
    let text = text[level..].trim_matches([' ', '\t']);
    let unclosed = text.trim_end_matches('#');
    let closed = unclosed.is_empty() || unclosed.ends_with([' ', '\t']);
    let text = if closed { unclosed.trim_end() } else { text };
    Some((level, text))
}

/// The card line at column zero, `# word :: title`, that opens a card.
pub(super) fn card_line_at(line: &str) -> Option<CardLine<'_>> {
    match atx_heading(line)? {
        (1, text) if line.starts_with('#') => card_line(text),
        _ => None,
    }
}

/// The char and run length of a column-zero fence that holds fields where a
/// `#` line stands above it: `~~~yaml`, a bare `~~~`, or a backtick `yaml`.
fn fields_opener(line: &str) -> Option<(u8, usize)> {
    if line.starts_with(' ') {
        return None;
    }
    let (c, run, info) = fence_opener(line)?;
    let info = info.trim();
    let yaml = info.eq_ignore_ascii_case("yaml") || info.eq_ignore_ascii_case("yml");
    (yaml || (c == b'~' && info.is_empty())).then_some((c, run))
}

/// Whether `text` opens with a line that would hold fields under a `#` line.
pub(super) fn opens_fields(text: &str) -> bool {
    text.lines()
        .next()
        .is_some_and(|l| fields_opener(l).is_some())
}

/// The lines that close the fences of one file. A search that finds none is not
/// run again below it, so every search together reads the file about once.
#[derive(Default)]
struct Closers {
    /// Each fence character and closing rule a search failed for, with its
    /// opener's run: a run as long or longer closes nowhere below either.
    unclosed: Vec<(Fence, Closing)>,
}

type Fence = (u8, usize);

/// What closes a fence.
#[derive(Clone, Copy, PartialEq)]
enum Closing {
    /// A line at column zero, for a payload of YAML, where an indented fence
    /// inside a block scalar is payload.
    Fields,
    /// CommonMark's: a line indented three spaces at most.
    Code,
}

impl Closers {
    fn below(
        &mut self,
        lines: &Lines<'_>,
        opener_k: usize,
        fence: Fence,
        closing: Closing,
    ) -> Option<usize> {
        let fails = |&((c, run), failed): &(Fence, Closing)| {
            c == fence.0 && run <= fence.1 && failed == closing
        };
        if self.unclosed.iter().any(fails) {
            return None;
        }
        let closer = ((opener_k + 1)..lines.len()).find(|&j| {
            let line = lines.line_text(j);
            (closing == Closing::Code || !line.starts_with(' '))
                && matches!(code_fence_on_line(line, Some(fence)), Some((_, _, true)))
        });
        if closer.is_none() {
            self.unclosed.push((fence, closing));
        }
        closer
    }
}

/// The refusal of a `$kind` line in the block at `opener_k`, whose lines run to
/// `closer_k`, or to the first blank one where nothing closes it.
fn refuse_kind(
    lines: &Lines<'_>,
    opener_k: usize,
    closer_k: Option<usize>,
) -> Result<(), ParseError> {
    let end = closer_k.unwrap_or_else(|| {
        payload_lines(lines, opener_k)
            .last()
            .map_or(opener_k, |last| last + 1)
    });
    let value = |key: &str| {
        ((opener_k + 1)..end).find_map(|j| {
            let value = lines.line_text(j).strip_prefix(key)?.strip_prefix(':')?;
            Some(crate::value::parse_yaml::<serde_json::Value>(value).unwrap_or_default())
        })
    };
    let Some(kind) = value("$kind") else {
        return Ok(());
    };
    let spelled = |value: serde_json::Value| value.as_str().map(str::to_string);
    Err(ParseError::KindInBlock {
        line: opener_k + 1,
        kind: spelled(kind),
        title: value("title").and_then(spelled),
    })
}

/// The fields block on the first line at or below `k` that is not blank.
enum Fields {
    Block(Box<MetadataBlock>),
    Unclosed(usize),
    None,
}

/// The fields block under a `#` line, or at the top of the file, and the line
/// below it, `k` where there is none.
fn fields_below(
    markdown: &str,
    lines: &Lines<'_>,
    closers: &mut Closers,
    k: usize,
    card: usize,
) -> Result<(Fields, usize), ParseError> {
    let Some((opener_k, fence)) = (k..lines.len())
        .find(|&j| !shows_nothing(lines, j))
        .and_then(|j| Some((j, fields_opener(lines.line_text(j))?)))
    else {
        return Ok((Fields::None, k));
    };
    let closer_k = closers.below(lines, opener_k, fence, Closing::Fields);
    refuse_kind(lines, opener_k, closer_k)?;
    let Some(closer_k) = closer_k else {
        return Ok((Fields::Unclosed(opener_k), k));
    };
    let block = super::assemble::build_block(
        markdown,
        opener_k + 1,
        lines.line_start(opener_k),
        lines.line_end_inclusive(opener_k),
        lines.line_start(closer_k),
        card,
    )?;
    Ok((Fields::Block(Box::new(block)), closer_k + 1))
}

/// Whether the `~~~` block from `opener_k` to `closer_k` could hold fields: its
/// opener says so, or says nothing over a YAML mapping.
fn reads_as_fields(markdown: &str, lines: &Lines<'_>, opener_k: usize, closer_k: usize) -> bool {
    let bare = lines
        .line_text(opener_k)
        .trim_matches(['~', ' ', '\t'])
        .is_empty();
    fields_opener(lines.line_text(opener_k)).is_some()
        && (!bare || is_mapping(markdown, lines, opener_k + 1, closer_k))
}

/// Whether the lines from `k` to `end` read as a YAML mapping that holds a key.
fn is_mapping(markdown: &str, lines: &Lines<'_>, k: usize, end: usize) -> bool {
    let yaml = &markdown[byte_at(lines, k)..byte_at(lines, end)];
    yaml.len() <= crate::error::MAX_YAML_SIZE
        && crate::value::parse_yaml::<serde_json::Value>(yaml)
            .is_ok_and(|value| value.as_object().is_some_and(|fields| !fields.is_empty()))
}

fn unattached_block(sections: &[Section], line: usize, message: String, hint: &str) -> Diagnostic {
    Diagnostic::new(Severity::Warning, message)
        .with_code("parse::unattached_block".to_string())
        .with_args(diag_args! { "line" => line })
        .with_path(text_path(sections).to_string())
        .with_hint(hint.to_string())
}

/// The warning the first line at or below `k`, under the last of `sections`'
/// card line, owes where it was likely meant to open the card's fields.
fn near_fields(
    markdown: &str,
    lines: &Lines<'_>,
    k: usize,
    sections: &[Section],
) -> Option<Diagnostic> {
    let opener_k = (k..lines.len()).find(|&j| !shows_nothing(lines, j))?;
    let (line, text) = (opener_k + 1, lines.line_text(opener_k));
    let meant = |info: &str| info.trim().is_empty() || info.to_ascii_lowercase().contains("yaml");
    if fields_opener(text).is_none()
        && let Some((b'~', _, info)) = fence_opener(text)
        && meant(info)
    {
        return Some(unattached_block(
            sections,
            line,
            format!(
                "the `{}` block at line {line} opens as no fields block does, so it is code in the text",
                text.trim()
            ),
            "To give the card these fields, open the block with `~~~yaml` at the start of its line. To show code, fence it with backticks.",
        ));
    }
    let closer_k = (text.trim_end() == "---")
        .then(|| payload_lines(lines, opener_k).find(|&j| lines.line_text(j).trim_end() == "---"))
        .flatten()?;
    is_mapping(markdown, lines, opener_k + 1, closer_k).then(|| {
        unattached_block(
            sections,
            line,
            format!("the `---` block at line {line} is no fields block, so it is text"),
            "To give the card these fields, write the opening `---` as `~~~yaml` and the closing one as `~~~`.",
        )
    })
}

/// The document's title at the top of the file, a plain `#` line or a line
/// underlined with `=`, and the line below it.
fn document_title(lines: &Lines<'_>, k: usize) -> Option<(String, usize)> {
    let first = lines.line_text(k);
    if let Some((level, text)) = atx_heading(first) {
        return (level == 1).then(|| (text.to_string(), k + 1));
    }
    if leading_spaces(&expand_tabs(first)) > 3 || opens_block(first) {
        return None;
    }
    let underline = ((k + 1)..lines.len())
        .take_while(|&j| !lines.is_blank(j))
        .find(|&j| is_setext_underline(lines.line_text(j)) || opens_block(lines.line_text(j)))?;
    let title: Vec<&str> = (k..underline).map(|j| lines.line_text(j).trim()).collect();
    let underlined = lines.line_text(underline).trim_start().starts_with('=');
    underlined.then(|| (title.join(" "), underline + 1))
}

/// The address a warning on the text of the last of `sections` takes.
fn text_path(sections: &[Section]) -> DocPath {
    let index = sections.len().saturating_sub(1);
    match sections.last().and_then(|s| s.kind.as_deref()) {
        Some(kind) => DocPath::card(Some(kind), index - 1).body(),
        None => DocPath::document_body(),
    }
}

/// The warning a heading in the text of the last of `sections` owes where it
/// was likely meant for a card. `level` counts its `#`s.
fn heading_warning(
    sections: &[Section],
    line: usize,
    level: usize,
    text: &str,
) -> Option<Diagnostic> {
    let warning = |code: &str, message: String, hint: String| {
        Diagnostic::new(Severity::Warning, message)
            .with_code(code.to_string())
            .with_args(diag_args! { "line" => line })
            .with_path(text_path(sections).to_string())
            .with_hint(hint)
    };
    if let Some(CardLine { word, title, .. }) = card_line(text)
        && super::meta::validate_composable_kind(word).is_ok()
    {
        let title = Some(title).filter(|title| !title.is_empty());
        return Some(warning(
            "parse::card_line_too_deep",
            format!(
                "the heading at line {line} is written as a card is, and stays text: a card opens on a single `#` at the start of its line"
            ),
            format!(
                "To open a card, write `{}`. To keep the text, write `\\::`.",
                card_line_for(word, title)
            ),
        ));
    }
    if level != 1 || !format!(" {text} ").contains(" :: ") {
        return None;
    }
    Some(warning(
        "parse::stray_heading",
        format!("the `#` line at line {line} opens no card, so it is a heading in the text"),
        "To open a card, write `# <kind> :: <title>`, its kind one word of lowercase letters, digits and `_`. To keep the heading, write `\\::`.".to_string(),
    ))
}

/// The kind the document card's line names.
pub(super) const DOCUMENT_KIND: &str = "document";

/// The line opening a card of `kind` titled `title`, a title's markdown.
pub(crate) fn card_line_for(kind: &str, title: Option<&str>) -> String {
    match title {
        Some(title) => format!("# {kind} :: {title}"),
        None => format!("# {kind} ::"),
    }
}

/// Split `markdown` into the document's root and its cards (spec §4).
pub(super) fn scan_sections(markdown: &str) -> Result<FenceScan, ParseError> {
    let lines = Lines::new(markdown);
    let mut sections: Vec<Section> = Vec::new();
    let mut warnings: Vec<Diagnostic> = Vec::new();

    let mut k = (0..lines.len())
        .find(|&j| !shows_nothing(&lines, j))
        .unwrap_or(0);
    let mut closers = Closers::default();
    let mut title = None;
    if let Some(card) = card_line_at(lines.line_text(k)) {
        if card.word != DOCUMENT_KIND {
            check_kind(card, k + 1, true)?;
        } else {
            title = Some(card.title.to_string()).filter(|title| !title.is_empty());
            k += 1;
        }
    } else if let Some((text, below)) = document_title(&lines, k) {
        title = Some(text).filter(|text| !text.is_empty());
        k = below;
    }
    let (fields, below) = fields_below(markdown, &lines, &mut closers, k, 0)?;
    let unclosed_root = match fields {
        Fields::Block(block) => {
            let start = byte_at(&lines, below);
            sections.push(Section {
                kind: None,
                title,
                block: Some(*block),
                body: start..markdown.len(),
            });
            None
        }
        Fields::Unclosed(opener_line) => Some(UnclosedRoot {
            opener_line,
            near_closer: near_closer_below(&lines, opener_line),
            last_field: last_field_key(&lines, opener_line),
        }),
        Fields::None => None,
    };
    if sections.is_empty() {
        return Ok(FenceScan {
            sections,
            warnings,
            unclosed_root,
        });
    }
    k = below;

    // (char, run_len, container_depth, opener_line_index) of an open ordinary
    // code fence.
    let mut open_code_fence: Option<(u8, usize, usize, usize)> = None;
    let mut containers: Vec<Container> = Vec::new();
    let mut in_paragraph = false;
    let mut open_html: Option<OpenHtml> = None;
    // The line of a card's own fields opener that no fence closes.
    let mut unclosed_fields: Option<usize> = None;
    // The line and text the open paragraph starts with.
    let mut paragraph = (0, String::new());

    while k < lines.len() {
        let text = lines.line_text(k);
        let columns = expand_tabs(text);
        let (matched, rest) = continued(&containers, &columns);
        if !is_blank(rest) {
            for container in &mut containers[..matched] {
                if let Container::Item { empty, .. } = container {
                    *empty = false;
                }
            }
        }

        // Inside an ordinary code block: openers are literal content.
        if let Some((ch, min, depth, _opener)) = open_code_fence {
            if matched == depth {
                if let Some((_, _, true)) = code_fence_on_line(rest, Some((ch, min))) {
                    open_code_fence = None;
                }
                k += 1;
                continue;
            }
            open_code_fence = None;
        }

        let blank = is_blank(rest);
        if let Some(open) = &mut open_html {
            let ended = matched < open.depth || (blank && open.block.ends_at_blank());
            if !ended && opens_card(text) {
                open.hidden.push(k + 1);
            }
            if ended || open.block.ends_on(rest) {
                warnings.extend(open.hidden_cards(&sections, true));
                open_html = None;
            }
            if !ended {
                k += 1;
                continue;
            }
        }
        if matched < containers.len() {
            if in_paragraph && !blank && !opens_block(rest) {
                k += 1;
                continue;
            }
            containers.truncate(matched);
            in_paragraph = false;
        }
        if blank {
            in_paragraph = false;
            k += 1;
            continue;
        }

        if let Some(card) = card_line_at(text) {
            check_kind(card, k + 1, false)?;
            let above = byte_at(&lines, k);
            if let Some(section) = sections.last_mut() {
                section.body.end = above;
            }
            let (fields, below) =
                fields_below(markdown, &lines, &mut closers, k + 1, sections.len())?;
            sections.push(Section {
                kind: Some(card.word.to_string()),
                title: Some(card.title.to_string()).filter(|title| !title.is_empty()),
                block: match fields {
                    Fields::Block(block) => Some(*block),
                    Fields::Unclosed(opener_k) => {
                        unclosed_fields = Some(opener_k);
                        None
                    }
                    Fields::None => None,
                },
                body: byte_at(&lines, below)..markdown.len(),
            });
            if below == k + 1 {
                warnings.extend(near_fields(markdown, &lines, below, &sections));
            }
            containers.clear();
            in_paragraph = false;
            k = below;
            continue;
        }

        if let Some((b'~', run, _)) = fence_opener(text).filter(|_| !text.starts_with(' ')) {
            let closer_k = closers.below(&lines, k, (b'~', run), Closing::Code);
            refuse_kind(&lines, k, closer_k)?;
            if closer_k.is_some_and(|closer_k| reads_as_fields(markdown, &lines, k, closer_k)) {
                let (why, hint) = match unclosed_fields == Some(k) {
                    true => (
                        "closes on an indented line",
                        "To give the card these fields, start the closing `~~~` at the start of its line. To show code, fence it with backticks.",
                    ),
                    false => (
                        "stands under no card's `#` line",
                        "To open a card with these fields, write `# <kind> :: <title>` on the line above the block. To show code, fence it with backticks.",
                    ),
                };
                warnings.push(unattached_block(
                    &sections,
                    k + 1,
                    format!(
                        "the `{}` block at line {} {why}, so it is code in the text",
                        text.trim(),
                        k + 1
                    ),
                    hint,
                ));
            }
            open_code_fence = Some((b'~', run, 0, k));
            in_paragraph = false;
            k += 1;
            continue;
        }

        // Any other fence opener is an ordinary fenced code block, possibly
        // behind container markers opened on the same line.
        let mut rest = rest;
        let mut interrupting = in_paragraph;
        in_paragraph = loop {
            if let Some((ch, run_len, _)) = code_fence_on_line(rest, None) {
                open_code_fence = Some((ch, run_len, containers.len(), k));
                break false;
            }
            if interrupting && is_setext_underline(rest) {
                let level = if rest.trim_start().starts_with('=') {
                    1
                } else {
                    2
                };
                let (line, text) = &paragraph;
                warnings.extend(heading_warning(&sections, *line, level, text));
                break false;
            }
            if is_blank(rest) || is_thematic_break(rest) {
                break false;
            }
            if let Some(html) = HtmlBlock::opening(rest, interrupting) {
                open_html = (!html.ends_on(rest)).then(|| OpenHtml {
                    block: html,
                    depth: containers.len(),
                    line: k + 1,
                    hidden: Vec::new(),
                });
                break false;
            }
            if let Some((level, text)) = atx_heading(rest) {
                warnings.extend(heading_warning(&sections, k + 1, level, text));
                break false;
            }
            if leading_spaces(rest) >= 4 {
                break interrupting;
            }
            // Past the depth the body import admits, markers read as text: every
            // container closes at column zero, so no card turns on them.
            if containers.len() >= crate::error::MAX_NESTING_DEPTH {
                break true;
            }
            if let Some(quoted) = quote_content(rest) {
                containers.push(Container::Quote);
                rest = quoted;
            } else {
                match list_marker(rest) {
                    Some(marker) if marker.interrupts || !interrupting => {
                        containers.push(Container::Item {
                            width: marker.width,
                            empty: marker.empty,
                        });
                        rest = rest.get(marker.width..).unwrap_or("");
                    }
                    _ => {
                        if !interrupting {
                            paragraph = (k + 1, rest.trim().to_string());
                        }
                        break true;
                    }
                }
            }
            interrupting = false;
        };
        k += 1;
    }

    let card_count = sections.len() - 1;
    if card_count > crate::error::MAX_CARD_COUNT {
        return Err(ParseError::TooManyCards {
            count: card_count,
            max: crate::error::MAX_CARD_COUNT,
        });
    }

    if let Some(open) = open_html {
        warnings.extend(open.hidden_cards(&sections, open.block.ends_at_blank()));
    }

    // Cards below an unclosed opener were silently shielded, which is almost
    // never intended.
    if let Some((_, _, _, opener_line)) = open_code_fence {
        warnings.push(
            Diagnostic::new(
                Severity::Warning,
                format!(
                    "Unclosed fenced code block opened at line {}: end-of-document reached without a matching closing fence. Any card below that line was read as code.",
                    opener_line + 1
                ),
            )
            .with_code("parse::unclosed_code_block".to_string()),
        );
    }

    Ok(FenceScan {
        sections,
        warnings,
        unclosed_root,
    })
}

/// Whether `text` would open a card where it stood outside every block.
fn opens_card(text: &str) -> bool {
    card_line_at(text).is_some_and(|card| super::meta::validate_composable_kind(card.word).is_ok())
}

/// An HTML block that holds the lines below its first.
struct OpenHtml {
    block: HtmlBlock,
    /// How many containers it stands in.
    depth: usize,
    /// Its first line, 1-indexed.
    line: usize,
    /// The lines in it that would open a card.
    hidden: Vec<usize>,
}

impl OpenHtml {
    /// The warning owed for the cards the block hides, whose text no import
    /// keeps. `closed` where the block ends above the end of the file, or needs
    /// no closer.
    fn hidden_cards(&self, sections: &[Section], closed: bool) -> Option<Diagnostic> {
        let (&line, more) = self.hidden.split_first()?;
        let opener = self.line;
        let cards = match more.len() {
            0 => format!("the card at line {line} is"),
            n => format!("the card at line {line} and {n} more below it are"),
        };
        let (unclosed, hint) = match (closed, self.block.ends_at_blank()) {
            (true, true) => (
                "",
                "To open the card, leave a blank line above it. Otherwise delete it.",
            ),
            (true, false) => (
                "",
                "To open the card, close the HTML above it. Otherwise delete it.",
            ),
            (false, _) => (
                ", which never closes",
                "Close the HTML above the card, as `-->` closes a comment.",
            ),
        };
        let message = format!(
            "{cards} inside the HTML opened at line {opener}{unclosed}, and no HTML is kept, so a save leaves it out"
        );
        Some(
            Diagnostic::new(Severity::Warning, message)
                .with_code("parse::card_in_html".to_string())
                .with_args(diag_args! { "line" => line })
                .with_path(text_path(sections).to_string())
                .with_hint(hint.to_string()),
        )
    }
}

/// The byte line `k` starts at, or the end of the source past the last.
fn byte_at(lines: &Lines<'_>, k: usize) -> usize {
    match k < lines.len() {
        true => lines.line_start(k),
        false => lines.source.len(),
    }
}

/// Refuse a card line at `line` whose word names no kind a card can have.
/// `first` where it opens the file, where the document card's line stands.
fn check_kind(card: CardLine<'_>, line: usize, first: bool) -> Result<(), ParseError> {
    use super::meta::{CardKindError, validate_composable_kind};
    let CardLine { word, title, .. } = card;
    let title = Some(title).filter(|title| !title.is_empty());
    let shown = card_line_for(word, title);
    let keep = match first {
        true => format!(
            "To title the document with these words, write `{}`.",
            titling(&shown)
        ),
        false => format!(
            "For a heading in the text, write `{}`.",
            shown.replacen("::", "\\::", 1)
        ),
    };
    validate_composable_kind(word).map_err(|e| {
        let (why, hint) = match e {
            CardKindError::InvalidName => (
                "a card kind must match `[a-z_][a-z0-9_]*`",
                format!("Write the kind as the quill declares it. {keep}"),
            ),
            CardKindError::Reserved if first => (
                "the document card's kind is `document`",
                format!("Write `{}`.", card_line_for(DOCUMENT_KIND, title)),
            ),
            CardKindError::Reserved => (
                "a document has one document card, which opens the file",
                format!(
                    "Title the document with a `# {DOCUMENT_KIND} :: <title>` line at the top of \
                     the file. {keep}"
                ),
            ),
        };
        ParseError::CardLine {
            line,
            message: format!("line {line}, `{shown}`, opens a card of kind `{word}`, and {why}"),
            hint,
        }
    })
}

/// The document card's line titled with the words of the `#` line `shown`.
pub(super) fn titling(shown: &str) -> String {
    card_line_for(DOCUMENT_KIND, Some(shown.trim_start_matches("# ")))
}
