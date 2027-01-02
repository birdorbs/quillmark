//! Assembly of a file's root and cards into a [`Document`]: the top-level parsing
//! glue over the scanner, the YAML payload parse, and `$` metadata extraction.
//!
//! Both `$` system metadata and user fields become [`PayloadItem`] variants in
//! one source-ordered list, so a comment attaches to whichever item precedes it
//! regardless of which side of the `$` boundary that is.

use crate::error::ParseError;
use crate::error::{Diagnostic, Severity};
use crate::path::{DocPath, DocSeg};
use crate::quill::{Shape, TITLE_KEY};
use crate::value::{PathSegment, QuillValue};

use super::BIBLIOGRAPHY_KEY;
use super::fences::{UnclosedRoot, card_line_for, scan_sections};
use super::meta::{extract_meta_items, meta_key, read_bibliography, yaml_type_name};
use super::payload::{Payload, PayloadItem, TITLE_FIELD, as_title, is_broken};

use super::prescan::{NestedComment, PreItem, Refusal, prescan_fence_content};
use super::{Card, Document};
use quillmark_content::markdown::{DroppedConstruct, ImportError, ImportWarning, Imported};
use quillmark_content::model::Content;

/// How a document opens, for a message to show.
const OPENING: &str = "A document opens with an optional `# document :: <title>` line, then its fields:\n\n\
                       ~~~yaml\n$quill: <name>\n~~~";

/// A `MissingQuill` message naming the specific malformation. LLM authors hit a
/// few recurring shapes, a bare YAML mapping with no fences or an opener whose
/// closer is missing or misspelt, where naming the concrete edit converges
/// faster than generic advice. `unclosed_root` is what the scanner saw at the
/// root position, so a document that *does* open correctly is never told to
/// open correctly.
fn missing_root_message(markdown: &str, unclosed_root: Option<&UnclosedRoot>) -> String {
    if let Some(UnclosedRoot {
        opener_line,
        near_closer,
        last_field,
    }) = unclosed_root
    {
        let mut msg = format!(
            "The document's fields block opened at line {} is never closed.",
            opener_line + 1
        );
        if let Some((line, text)) = near_closer {
            msg.push_str(&format!(
                " The line `{}` at line {} does not close it: the line that does is at \
                 column zero and at least as long as the one that opened it.",
                text,
                line + 1
            ));
        }
        msg.push_str(" Add the block's opening line again, without `yaml`, after the last field");
        if let Some(key) = last_field {
            msg.push_str(&format!(" (`{key}`)"));
        }
        msg.push('.');
        return msg;
    }

    let mut lines = markdown
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .peekable();
    let titled = lines.next_if(|(_, line)| {
        line.starts_with("# ")
            && super::fences::card_line_at(line)
                .is_none_or(|card| card.word == super::fences::DOCUMENT_KIND)
    });
    let Some((at, first)) = lines.next().or(titled) else {
        return OPENING.to_string();
    };
    let line = at + 1;
    let first = first.trim_end();
    let names_quill = |line: &str| {
        let line = line.trim_start();
        line.starts_with("$quill:") || line.starts_with("quill:")
    };
    let edit = if first == "---" {
        format!(
            "Line {line} opens `---` YAML front matter. Write its opening `---` as `~~~yaml` and \
             its closing `---` as `~~~`."
        )
    } else if names_quill(first) {
        format!(
            "Line {line} starts the document's fields outside a `~~~yaml` block. Add a line `~~~yaml` \
             above them and a line `~~~` below the last."
        )
    } else if first.starts_with([' ', '\t']) && first.trim_start().starts_with("~~~") {
        format!(
            "The `~~~` at line {line} is indented, and a fields block starts at column zero. \
             Dedent the whole block, so nested fields keep their relative indentation."
        )
    } else if first.starts_with("~~~") || first.starts_with("```") {
        format!("Line {line} opens a code block. Write it as `~~~yaml`.")
    } else if let Some(card) = super::fences::card_line_at(first) {
        let title = Some(card.title).filter(|title| !title.is_empty());
        let titling = super::fences::titling(&card_line_for(card.word, title));
        format!(
            "Line {line} opens a card, and the document's own fields come first. To title the \
             document with these words, write `{titling}`."
        )
    } else if let Some((below, _)) = lines.find(|(_, line)| names_quill(line)) {
        format!(
            "Line {line} is text, and only the document's title line may stand above the block that \
             names the quill, at line {}. Move the text below that block.",
            below + 1
        )
    } else {
        return format!("The document names no quill. {OPENING}");
    };
    format!("The document names no quill. {edit} {OPENING}")
}

/// Strip exactly one structural separator from the tail of a body slice.
///
/// A body followed by a card ends with the blank line above the card's line,
/// exactly one `\n` or `\r\n`, so stripping it leaves only authored content.
fn strip_blank_separator(body: &str) -> &str {
    body.strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body)
}

/// The markdown a card's title reads as: a heading, whose attribute block is no
/// text of it, with no other block's syntax.
fn title_source(title: &str) -> String {
    let admitted = quillmark_content::markdown::admitting(title, Shape::Line.admit());
    // Past the `##`, a `$$` opens no block to escape.
    let admitted = match admitted.strip_prefix('\\') {
        Some(rest) if title.starts_with("$$") => rest,
        _ => &admitted,
    };
    format!("## {admitted}")
}

/// The title a [`title_source`] reads as.
pub(super) struct ReadTitle {
    pub(super) title: Content,
    label: Option<String>,
    unnumbered: bool,
    /// What one line cannot hold and keeps as text.
    kept_as_text: Vec<ImportWarning>,
}

/// The one line `heading`, a [`title_source`] read as content, holds: an image
/// in it is its alt text, and a displayed equation its source.
pub(super) fn title_of_heading(mut heading: Content) -> ReadTitle {
    use quillmark_content::model::{BlockKind, HARD_BREAK, ISLAND_SLOT, IslandType};
    let kind = std::mem::replace(&mut heading.blocks[0].kind, BlockKind::Para);
    let (label, unnumbered) = match kind {
        BlockKind::Heading {
            label, unnumbered, ..
        } => (label, unnumbered),
        _ => (None, false),
    };
    let prop = |props: &serde_json::Value, key: &str| {
        let text = props[key].as_str().unwrap_or_default();
        text.replace(['\n', HARD_BREAK, ISLAND_SLOT], " ")
    };
    let (mut images, mut equations) = (0, 0);
    let mut text = String::with_capacity(heading.text.len());
    let mut kept = Vec::new();
    let mut islands = std::mem::take(&mut heading.islands).into_iter();
    // Where each character of the heading lands in the title, and the end.
    let mut landed = Vec::with_capacity(heading.text.len() + 1);
    let mut len = 0;
    for ch in heading.text.chars() {
        landed.push(len);
        let island = (ch == ISLAND_SLOT).then(|| islands.next()).flatten();
        let words = match island {
            Some(island) if island.island_type == IslandType::Image => {
                images += 1;
                prop(&island.props, "alt")
            }
            Some(island)
                if island.island_type == IslandType::Math && island.props["display"] == true =>
            {
                equations += 1;
                format!("$${}$$", prop(&island.props, "tex"))
            }
            island => {
                kept.extend(island);
                ch.to_string()
            }
        };
        len += words.chars().count();
        text.push_str(&words);
    }
    landed.push(len);
    heading.text = text;
    heading.islands = kept;
    for mark in &mut heading.marks {
        (mark.start, mark.end) = (landed[mark.start], landed[mark.end]);
    }
    heading.marks.retain(|mark| mark.start < mark.end);
    for anchor in &mut heading.anchors {
        (anchor.start, anchor.end) = (landed[anchor.start], landed[anchor.end]);
    }
    heading.normalize();
    let kept_as_text = [
        (DroppedConstruct::Image, images),
        (DroppedConstruct::Math, equations),
    ]
    .into_iter()
    .filter(|&(_, count)| count > 0)
    .map(|(construct, count)| ImportWarning { construct, count })
    .collect();
    ReadTitle {
        title: heading,
        label,
        unnumbered,
        kept_as_text,
    }
}

/// Set `payload`'s title and label: `line`'s, a title as its `#` line writes
/// it, or those its block's `title` field holds, which is warned as such.
fn read_title(
    payload: &mut Payload,
    line: Option<&str>,
    at: &DocPath,
    import: Import,
    warnings: &mut Vec<Diagnostic>,
) -> Result<Option<String>, ParseError> {
    let in_block = payload.get(TITLE_FIELD).cloned();
    let path = at.title().to_string();
    let composable = matches!(at.segs().last(), Some(DocSeg::Card { .. }));
    let mut label = None;
    let mut read = |text: &str| -> Result<_, ParseError> {
        let source = title_source(text);
        let heading = import_at(&source, &at.title(), import, warnings)?;
        let read = title_of_heading(heading);
        let dropped = match read.label {
            Some(held) if composable => {
                label = Some(held);
                None
            }
            Some(_) => Some("a label on the document's title line is dropped"),
            None => None,
        };
        let dropped = dropped.or(read
            .unnumbered
            .then_some("`.unnumbered` on a title's `#` line is dropped"));
        if let Some(message) = dropped {
            warnings.push(
                Diagnostic::new(Severity::Warning, message.to_string())
                    .with_code("parse::card_line_label".to_string())
                    .with_path(path.clone())
                    .with_hint(
                        "A card's line takes a label, `# <kind> :: <title> {#label}`, and nothing \
                         else in braces. The document's takes none. Remove it, or escape it as \
                         `\\{…}` to print it."
                            .to_string(),
                    ),
            );
        }
        warnings.extend(super::dropped_constructs(
            read.kept_as_text,
            Some(&at.title()),
        ));
        let title = as_title(&read.title.to_value()).flatten();
        Ok(title.map(|title| (title, source)))
    };
    let on_line = line.map(&mut read).transpose()?.flatten();
    let above = on_line.is_some();
    // A block's title of one line is markdown, as its line's is.
    let spelled = in_block.as_ref().and_then(|value| value.as_str());
    let spelled = spelled
        .map(str::trim_end)
        .filter(|text| !above && !is_broken(text) && !text.is_empty());
    let on_line = match spelled {
        Some(text) => {
            // A closing run of `#` ends a line, but is text of a YAML string.
            let (words, run) = text.split_at(text.trim_end_matches('#').len());
            match !run.is_empty() && (words.is_empty() || words.ends_with([' ', '\t'])) {
                true => read(&format!("{words}\\{run}"))?,
                false => read(text)?,
            }
        }
        None => on_line,
    };
    payload.set_label(label);
    let source = match on_line {
        Some((title, source)) => {
            payload.remove(TITLE_FIELD);
            payload.hold_title(title);
            Some(source)
        }
        None => {
            payload.lift_title();
            None
        }
    };
    if let Some(value) = in_block {
        let stays_a_field = payload
            .items()
            .iter()
            .any(|item| matches!(item, PayloadItem::Field { key, .. } if key == TITLE_FIELD));
        let title = payload.title().map_or("<title>".to_string(), |title| {
            super::emit::on_title_line(
                title,
                payload.label(),
                quillmark_content::markdown::to_markdown,
            )
        });
        let written = match at.segs().last() {
            Some(DocSeg::Card {
                kind: Some(kind), ..
            }) => card_line_for(kind, Some(&title)),
            _ => format!("# {title}"),
        };
        let remove = "Remove `title` from the block.".to_string();
        let (message, hint) = if above {
            let dropped = match value.as_str() {
                Some(text) => format!("the block's `title`, `{text}`, is dropped"),
                None => "the block's `title` is dropped".to_string(),
            };
            (
                format!("the `#` line above the block holds the title, so {dropped}"),
                remove,
            )
        } else if payload.title_value().is_none() && !stays_a_field {
            (
                "the block's `title` is blank, so it is no title".to_string(),
                remove,
            )
        } else if stays_a_field {
            (
                "`title` names the title, which this value cannot be, so it stays a field"
                    .to_string(),
                format!(
                    "Write the title as one line of text above the block, `{}`, and remove \
                     `title`.",
                    written
                ),
            )
        } else {
            (
                "a title goes on the `#` line above the block, and is read from its `title` field"
                    .to_string(),
                format!("Write `{}` above the block, and remove `title`.", written),
            )
        };
        warnings.push(
            Diagnostic::new(Severity::Warning, message)
                .with_code("parse::title_in_block".to_string())
                .with_path(path)
                .with_hint(hint),
        );
    }
    Ok(source)
}

/// A card's title line and text as markdown, for a revise to read again.
#[derive(Debug, Default)]
pub(crate) struct CardSource {
    pub title: Option<String>,
    pub body: String,
}

fn import_at(
    markdown: &str,
    at: &DocPath,
    import: Import,
    warnings: &mut Vec<Diagnostic>,
) -> Result<quillmark_content::model::Content, ParseError> {
    let imported = import(markdown).map_err(|e| ParseError::BodyImport {
        path: at.to_string(),
        message: e.to_string(),
    })?;
    warnings.extend(super::dropped_constructs(imported.warnings, Some(at)));
    Ok(imported.content)
}

/// The markdown import a parse reads each title and body with.
pub(super) type Import = fn(&str) -> Result<Imported, ImportError>;

/// One fields block as parsed.
#[derive(Debug)]
pub(super) struct MetadataBlock {
    /// The byte its opening fence starts at.
    pub(super) start: usize,
    pub(super) yaml_value: Option<serde_json::Value>, // Parsed YAML payload as JSON
    /// Typed `$` system-metadata payload items in source order.
    pub(super) meta_items: Vec<PayloadItem>,
    /// What the block holds under [`BIBLIOGRAPHY_KEY`].
    pub(super) bibliography: Option<serde_json::Value>,
    /// Pre-scan items (comments + field keys) in source order.
    pub(super) pre_items: Vec<PreItem>,
    /// Pre-scan nested comments (with structural paths).
    pub(super) pre_nested_comments: Vec<NestedComment>,
    /// Fence-relative pre-scan paths of the tagged nodes.
    pub(super) unsupported_tags: Vec<Vec<PathSegment>>,
}

/// The document-absolute, 1-indexed position of a YAML parse failure.
///
/// `parser` is the position the YAML parser reports inside the string it parsed:
/// `yaml`, the fence content line-for-line, less the leading whitespace `trim`
/// removes. With no reported position the block's first content line is the
/// anchor.
fn document_position(
    markdown: &str,
    content_start: usize,
    yaml: &str,
    parser: Option<(usize, usize)>,
) -> (usize, usize) {
    let first_line = markdown[..content_start].lines().count() + 1;
    let Some((rel_line, rel_column)) = parser else {
        return (first_line, 1);
    };

    let trimmed_prefix = &yaml[..yaml.len() - yaml.trim_start().len()];
    let source_index = trimmed_prefix.matches('\n').count() + rel_line.saturating_sub(1);

    // Only the first parsed line lost leading whitespace to `trim`.
    let column = if rel_line <= 1 {
        let head = trimmed_prefix.rsplit('\n').next().unwrap_or("");
        rel_column + head.chars().count()
    } else {
        rel_column
    };

    (first_line + source_index, column)
}

/// Parse the fields block opening at `block_start` into a [`MetadataBlock`].
///
/// `line` is the opener's, 1-indexed, and `content_start` and `content_end`
/// bound the content between the fences.
/// `block_index` is the card's, 0 the root's, for an error to name.
pub(super) fn build_block(
    markdown: &str,
    line: usize,
    block_start: usize,
    content_start: usize,
    content_end: usize,
    block_index: usize,
) -> Result<MetadataBlock, ParseError> {
    let raw_content = &markdown[content_start..content_end];

    if raw_content.len() > crate::error::MAX_YAML_SIZE {
        return Err(ParseError::InputTooLarge {
            size: raw_content.len(),
            max: crate::error::MAX_YAML_SIZE,
        });
    }

    let yaml = raw_content.replace("\r\n", "\n");

    // White space YAML holds as text, a no-break space, stays at the last value's end.
    let mut content = yaml.trim_start();
    loop {
        content = content.trim_end_matches([' ', '\t', '\n', '\r']);
        match content.rsplit_once('\n') {
            Some((head, tail)) if tail.trim().is_empty() => content = head,
            _ => break,
        }
    }
    let content = content.to_string();
    let (meta, bibliography, mut yaml_value) = if content.is_empty() {
        (Vec::new(), None, None)
    } else {
        let mut parsed = match crate::value::parse_yaml::<serde_json::Value>(&content) {
            Ok(parsed) => parsed,
            Err(e) => {
                let parser = e
                    .location()
                    .map(|l| (l.line() as usize, l.column() as usize));
                let (line, column) = document_position(markdown, content_start, &yaml, parser);
                let line_offset = parser.map_or(0, |(rel_line, _)| line.saturating_sub(rel_line));
                let enriched =
                    super::yaml_hints::enrich_embedded_yaml_error(&e, &content, line_offset);
                return Err(ParseError::YamlErrorWithLocation {
                    message: enriched.message,
                    line,
                    column,
                    block_index,
                    hint: enriched.hint,
                });
            }
        };
        refuse_line_keys(&parsed, line)?;
        let bibliography = parsed
            .as_object_mut()
            .and_then(|map| map.shift_remove(BIBLIOGRAPHY_KEY));
        let meta = extract_meta_items(&mut parsed)?;
        (meta, bibliography, Some(parsed))
    };

    // Field-count check (spec §8), after `$`-key extraction so the bound is on
    // user-data fields. The title is none.
    if let Some(serde_json::Value::Object(ref map)) = yaml_value {
        let count = map.len() - usize::from(map.contains_key(TITLE_FIELD));
        if count > crate::error::MAX_FIELD_COUNT {
            return Err(ParseError::TooManyFields {
                count,
                max: crate::error::MAX_FIELD_COUNT,
            });
        }
    }

    let pre = prescan_fence_content(&content).map_err(|refusal| {
        let (message, hint, line, column) = match refusal {
            Refusal::OverBudget { budget } => {
                return ParseError::InvalidStructure(format!(
                    "The fields block's comments, tags and numbers spelled other than \
                     plainly (`0012`, `1.50`) record their nesting paths in more than {} \
                     bytes, each level above them costing its key and a fixed overhead. \
                     Merge the comments, quote the numbers, or move them nearer the top level.",
                    budget
                ));
            }
            Refusal::PastRoot { line, column } => (
                "text follows the block's YAML value".to_string(),
                "A fields block holds one YAML value, which ends where a `{...}`, \
                 `[...]` or quoted value written as the whole value closes, or at a `...` \
                 line. Write each field as its own `key: value` line, or close the block \
                 above this text."
                    .to_string(),
                line,
                column,
            ),
            Refusal::UnheldInteger { text, line, column } => (
                format!("integer `{text}` is past 64 bits"),
                format!(
                    "A number holds an integer from -9223372036854775808 to \
                     18446744073709551615. Quote it to keep the digits as text: `\"{text}\"`."
                ),
                line,
                column,
            ),
            Refusal::SharedKey { key, line, column } => (
                format!("duplicate mapping key: {key}"),
                format!(
                    "Two spellings of `{key}`, such as `1` and `\"1\"`, name one field. \
                     Keep one of them."
                ),
                line,
                column,
            ),
        };
        let (line, column) =
            document_position(markdown, content_start, &yaml, Some((line, column)));
        ParseError::YamlErrorWithLocation {
            message,
            line,
            column,
            block_index,
            hint: Some(hint),
        }
    })?;

    if let Some(value) = yaml_value.as_mut() {
        resolve_core_numbers(value, pre.numeric_spellings);
    }

    Ok(MetadataBlock {
        start: block_start,
        yaml_value,
        meta_items: meta,
        bibliography,
        pre_items: pre.items,
        pre_nested_comments: pre.nested_comments,
        unsupported_tags: pre.unsupported_tags,
    })
}

/// Refuse the `$kind` and `$title` of the block opening at `line`, which a
/// card's `#` line writes.
fn refuse_line_keys(parsed: &serde_json::Value, line: usize) -> Result<(), ParseError> {
    let text = |key: &str| parsed.get(key).and_then(|v| v.as_str()).map(str::to_string);
    if parsed.get("$kind").is_some() {
        return Err(ParseError::KindInBlock {
            line,
            kind: text("$kind"),
            title: text(TITLE_FIELD),
        });
    }
    if parsed.get(TITLE_KEY).is_some() {
        return Err(ParseError::CardLine {
            line,
            message: format!("`{TITLE_KEY}` is not written in a fields block"),
            hint: "Write a card's title on the `#` line above the block, `# <kind> :: <title>`, \
                   and the document's on `# document :: <title>`."
                .to_string(),
        });
    }
    Ok(())
}

/// Resolve each plain scalar the parser read as a number by YAML 1.2.2's core
/// schema: `0012` is the integer 12 and `1.50` the float 1.5, and a spelling
/// the core schema holds no number, `0b11` or `1_000`, is the text written.
fn resolve_core_numbers(value: &mut serde_json::Value, spellings: Vec<(Vec<PathSegment>, String)>) {
    for (path, text) in spellings {
        let node = path.iter().try_fold(&mut *value, |v, seg| match seg {
            PathSegment::Key(k) => v.get_mut(k.as_str()),
            PathSegment::Index(i) => v.get_mut(*i),
        });
        if let Some(node) = node
            && let serde_json::Value::Number(_) = node
        {
            *node = match crate::value::core_number(&text) {
                Some(core) => serde_json::Value::Number(core),
                None => serde_json::Value::String(text),
            };
        }
    }
}

/// Decompose markdown into a typed [`Document`], its non-fatal warnings (the
/// scan's, then each card's title-line, YAML-tag and text warnings in card
/// order) and each card's title and text as markdown, the document card's first,
/// all read through `import`. Each card holds the `$id` it spells, or none: the
/// caller settles them.
pub(super) fn decompose_with_warnings(
    markdown: &str,
    import: Import,
) -> Result<(Document, Vec<Diagnostic>, Vec<CardSource>), crate::error::ParseError> {
    let markdown = markdown.strip_prefix('\u{FEFF}').unwrap_or(markdown);

    if markdown.trim().is_empty() {
        return Err(crate::error::ParseError::EmptyInput(format!(
            "Empty markdown input cannot be parsed as a Quillmark Document. {OPENING}"
        )));
    }

    if markdown.len() > crate::error::MAX_INPUT_SIZE {
        return Err(crate::error::ParseError::InputTooLarge {
            size: markdown.len(),
            max: crate::error::MAX_INPUT_SIZE,
        });
    }

    let scan = scan_sections(markdown)?;
    let mut warnings = scan.warnings;
    let mut bibliography = None;
    if scan.sections.is_empty() {
        return Err(crate::error::ParseError::MissingQuill(
            missing_root_message(markdown, scan.unclosed_root.as_ref()),
        ));
    }

    let count = scan.sections.len();
    let mut read = Vec::with_capacity(count);
    let mut sources = Vec::with_capacity(count);
    for (index, section) in scan.sections.into_iter().enumerate() {
        let at = match &section.kind {
            Some(kind) => DocPath::card(Some(kind), index - 1),
            None => DocPath::document(),
        };
        let mut payload = Payload::new();
        if let Some(mut block) = section.block {
            let mapping = payload_mapping(markdown, &mut block)?;
            if let Some(value) = block.bibliography.take() {
                bibliography = read_bibliography(value, section.kind.as_deref())?;
            }
            check_meta(&block.meta_items, &mapping, section.kind.as_deref())?;
            warnings.extend(tag_warnings(&at, &block));
            payload = build_payload(
                block.meta_items,
                block.pre_items,
                block.pre_nested_comments,
                mapping,
            )?;
        }
        payload.set_kind(section.kind.as_deref().unwrap_or("document"));

        let line = section.title.as_deref();
        let title = read_title(&mut payload, line, &at, import, &mut warnings)?;
        let text = &markdown[section.body];
        let body = match index + 1 < count {
            true => strip_blank_separator(text),
            false => text,
        }
        .to_string();
        let content = import_at(&body, &at.body(), import, &mut warnings)?;
        sources.push(CardSource { title, body });
        read.push(Card::from_parts(payload, content));
    }

    let mut read = read.into_iter();
    let document_card = read.next().expect("the scan holds a root");
    let cards = read.collect();
    Ok((
        Document {
            document_card,
            cards,
            bibliography: bibliography.filter(|text| !text.trim().is_empty()),
        },
        warnings,
        sources,
    ))
}

/// Refuse a `$` key that does not belong on its card: the root names the quill
/// and carries no id, and a card of `kind` neither names a quill nor seeds.
fn check_meta(
    items: &[PayloadItem],
    fields: &serde_json::Map<String, serde_json::Value>,
    kind: Option<&str>,
) -> Result<(), ParseError> {
    let holds = |key: &str| items.iter().any(|item| meta_key(item) == Some(key));
    let Some(kind) = kind else {
        if !holds("$quill") {
            let edit = if fields.contains_key("quill") {
                "The document's fields declare `quill:` without the `$`. Write it as \
                 `$quill: <name>`"
            } else {
                "The document's fields must declare `$quill: <name>`"
            };
            return Err(ParseError::MissingQuill(format!(
                "{edit} (e.g. `$quill: sample_memo@0.2.0`)."
            )));
        }
        if holds("$id") {
            return Err(ParseError::InvalidStructure(
                "The document's fields must not declare `$id`: the document is addressed as \
                 `document`, and only a card carries an id."
                    .to_string(),
            ));
        }
        return Ok(());
    };
    for (key, why) in [
        ("$quill", "binds the document to a quill"),
        ("$seed", "carries seeding overlays"),
    ] {
        if holds(key) {
            return Err(ParseError::InvalidStructure(format!(
                "The `{kind}` card's fields must not declare `{key}`: only the block at the top \
                 of the file {why}."
            )));
        }
    }
    Ok(())
}

/// Validate a user field entering the payload from the parse path, mapping a
/// violation to `ParseError::InvalidStructure` (spec §10).
fn validate_parsed_field(key: &str, value: &serde_json::Value) -> Result<(), ParseError> {
    crate::document::edit::validate_field(key, value)
        .map_err(|v| ParseError::InvalidStructure(v.message(key)))
}

/// Take the typed `$` item for `key` out of `typed`, leaving its slot empty.
fn take_meta_item(typed: &mut [Option<PayloadItem>], key: &str) -> Option<PayloadItem> {
    typed
        .iter_mut()
        .find(|slot| slot.as_ref().and_then(meta_key) == Some(key))?
        .take()
}

/// The block's payload as a mapping, an empty or null payload reading as an
/// empty one. Anything else is refused at the opener's line.
fn payload_mapping(
    markdown: &str,
    block: &mut MetadataBlock,
) -> Result<serde_json::Map<String, serde_json::Value>, ParseError> {
    match block.yaml_value.take() {
        Some(serde_json::Value::Object(map)) => Ok(map),
        Some(serde_json::Value::Null) | None => Ok(serde_json::Map::new()),
        Some(other) => Err(ParseError::PayloadNotMapping {
            line: line_of(markdown, block.start),
            actual: yaml_type_name(&other),
        }),
    }
}

/// The 1-indexed line holding byte `pos`.
fn line_of(markdown: &str, pos: usize) -> usize {
    markdown[..pos].matches('\n').count() + 1
}

fn build_payload(
    meta_items: Vec<PayloadItem>,
    pre_items: Vec<PreItem>,
    pre_nested_comments: Vec<NestedComment>,
    mut mapping: serde_json::Map<String, serde_json::Value>,
) -> Result<Payload, ParseError> {
    // Typed `$` items, consumed at most once each; leftovers are appended in
    // source order. The assert pins `extract_meta_items` to the closed set, so a
    // regression upstream is loud rather than a silent drop.
    let mut typed: Vec<Option<PayloadItem>> = Vec::with_capacity(meta_items.len());
    for m in meta_items {
        meta_key(&m).expect(
            "build_payload: meta_items must contain only system variants \
             ($quill/$id/$ext/$seed); got a Field or Comment",
        );
        typed.push(Some(m));
    }

    let mut items: Vec<PayloadItem> = Vec::new();
    // Whether the key above holds no item here, so that a comment beside it
    // would read as the item above's.
    let mut keyless = false;

    for item in pre_items {
        match item {
            PreItem::Comment { text, inline } => {
                let inline = inline && !std::mem::take(&mut keyless);
                items.push(PayloadItem::Comment { text, inline });
            }
            PreItem::Field { key } => {
                keyless = false;
                if key.starts_with('$') {
                    match take_meta_item(&mut typed, &key) {
                        Some(meta) => items.push(meta),
                        None => keyless = true,
                    }
                    continue;
                }
                if let Some(value) = mapping.shift_remove(&key) {
                    validate_parsed_field(&key, &value)?;
                    items.push(PayloadItem::Field {
                        key,
                        value: QuillValue::from_json(value),
                    });
                }
            }
        }
    }

    // Drain `$` entries the prescan didn't reach, in source order, so the
    // conversion stays total.
    items.extend(typed.into_iter().flatten());

    for (key, value) in mapping {
        validate_parsed_field(&key, &value)?;
        items.push(PayloadItem::Field {
            key,
            value: QuillValue::from_json(value),
        });
    }

    Ok(Payload::from_items_with_nested(items, pre_nested_comments))
}

/// `true` for a fence-relative path under a `$` key.
fn in_meta(path: &[PathSegment]) -> bool {
    matches!(path.first(), Some(PathSegment::Key(k)) if k.starts_with('$'))
}

/// The warnings `block`'s tags raise, a user field's anchored at its path under
/// `base`, the block's card root. `$ext` and `$seed` are opaque, with no
/// document address, so a tag under a `$` key names its path in the message
/// alone.
fn tag_warnings<'a>(
    base: &'a DocPath,
    block: &'a MetadataBlock,
) -> impl Iterator<Item = Diagnostic> + 'a {
    block.unsupported_tags.iter().map(move |path| {
        let meta = in_meta(path);
        let root = if meta { DocPath::new() } else { base.clone() };
        let at = path.iter().fold(root, |p, seg| p.segment(seg)).to_string();
        let diag = Diagnostic::new(
            Severity::Warning,
            format!("YAML tag on `{at}` is not supported; the tag has been dropped and the value kept as read"),
        )
        .with_code("parse::unsupported_yaml_tag".to_string());
        if meta {
            diag
        } else {
            diag.with_path(at)
        }
    })
}
