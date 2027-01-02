//! Text a ` #` cuts short in `Quill.yaml`: YAML reads the rest of an unquoted
//! value as a comment.

use serde_saphyr::granit_parser::{Event, Options, Parser, Placement, ScalarStyle};

use crate::error::{Diagnostic, Location, Severity};

/// The keys whose value is prose, where a comment beside it is seldom meant.
const PROSE_KEYS: &[&str] = &["description", "title", "example"];

/// An open collection, and the key its next value answers.
struct Open {
    mapping: bool,
    key: Option<String>,
    /// It stands under an `example:`.
    example: bool,
}

/// One `quill::text_cut_by_comment` for each unquoted text under a
/// [`PROSE_KEYS`] key, or anywhere in an `example:`, with a comment after it
/// on its line. `yaml` is text the value parse reads.
pub(super) fn warnings(yaml: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let mut last: Option<(String, usize)> = None;
    let mut options = Options::default();
    options.max_buffered_comment_events = usize::MAX;
    for next in Parser::new_from_str_with_options(yaml, options) {
        let Ok((event, span)) = next else { break };
        if let Event::Comment {
            placement: Placement::Right,
            ..
        } = &event
        {
            if let Some((text, line)) = last.take()
                && line == span.start.line()
            {
                out.push(warning(&text, line, span.start.col() + 1));
            }
            continue;
        }
        last = None;
        match event {
            Event::MappingStart { .. } | Event::SequenceStart { .. } => {
                let example = answer(&mut open)
                    .is_some_and(|(key, example)| example || key.as_deref() == Some("example"));
                open.push(Open {
                    mapping: matches!(event, Event::MappingStart { .. }),
                    key: None,
                    example,
                });
            }
            Event::MappingEnd { .. } | Event::SequenceEnd { .. } => {
                open.pop();
            }
            Event::Scalar {
                ref value, style, ..
            } => {
                if let Some(top) = open.last_mut()
                    && top.mapping
                    && top.key.is_none()
                {
                    top.key = Some(value.to_string());
                    continue;
                }
                let Some((key, example)) = answer(&mut open) else {
                    continue;
                };
                let prose = example || key.is_some_and(|k| PROSE_KEYS.contains(&k.as_str()));
                if prose && matches!(style, ScalarStyle::Plain { .. }) && is_text(value) {
                    last = Some((value.to_string(), span.end.line()));
                }
            }
            Event::Alias { .. } => {
                if let Some(top) = open.last_mut()
                    && top.mapping
                {
                    top.key = match top.key {
                        Some(_) => None,
                        None => Some(String::new()),
                    };
                }
            }
            _ => {}
        }
    }
    out
}

/// The key the value starting here answers, `None` in a sequence, and whether
/// it stands in an `example:`.
fn answer(open: &mut [Open]) -> Option<(Option<String>, bool)> {
    let top = open.last_mut()?;
    Some((top.key.take(), top.example))
}

fn is_text(plain: &str) -> bool {
    matches!(
        crate::value::parse_yaml::<serde_json::Value>(plain),
        Ok(serde_json::Value::String(_))
    )
}

fn warning(text: &str, line: usize, column: usize) -> Diagnostic {
    let end: String = {
        let words: Vec<&str> = text.split_whitespace().collect();
        words[words.len().saturating_sub(4)..].join(" ")
    };
    Diagnostic::new(
        Severity::Warning,
        format!("This text ends at \"{end}\": YAML reads the ` #` after it as a comment."),
    )
    .with_code("quill::text_cut_by_comment".to_string())
    .with_location(Location::new(
        "Quill.yaml".to_string(),
        line as u32,
        column as u32,
    ))
    .with_hint(
        "Quote the text to keep all of it. If it is a comment, give it a line of its own."
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::warnings;

    fn lines(yaml: &str) -> Vec<u32> {
        warnings(yaml)
            .iter()
            .map(|d| d.location.as_ref().expect("a location").line)
            .collect()
    }

    #[test]
    fn a_comment_after_unquoted_prose_warns_at_its_line() {
        let yaml = "\
schema:
  document:
    fields:
      issue:
        type: text # the number
        title: Issue #14
        description: Such as Spring or #14. Leave blank.
        example: Spring #14
      rows:
        type: array
        description: \"Such as Spring or #14\" # quoted
        example:
          - { name: Ana, seat: A } # a row
          - name: Ana #2
            seat: 14 # a number
      title: # a field of this name
        type: text
        description: >- # a block
          Such as Spring or #14
      note:
        description: C#14 is one word
        # a comment of its own
        type: text
";
        assert_eq!(lines(yaml), [6, 7, 8, 14]);
        assert!(warnings(yaml)[1].message.contains("Such as Spring or\""));
    }
}
