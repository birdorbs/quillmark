//! The spellings a paper's constructs take in markdown text: a reference
//! (`[@a, p. 7; @b]`, `@fig:x`, `@{a}`) and an attribute block
//! (`{#fig:x .unnumbered width=60%}`). The import reads both off a run of
//! text, and the export reads the same grammar to know what to escape.

use crate::attrs::{
    FigureAttrs, Placement, RefForm, RefItem, Reference, StatementAttrs, is_figure_columns,
    is_image_width, is_kind_name, is_label, is_label_char, label_len, ref_key_len, settle_affix,
};

/// The label prefixes a bare `@` reads as a reference before, with a colon.
pub(crate) const PREFIXES: [&str; 16] = [
    "sec", "fig", "tbl", "tab", "eq", "lst", "alg", "thm", "lem", "cor", "prp", "cnj", "def",
    "exm", "exr", "rem",
];

/// One character of a text run, and whether its author escaped it, which
/// leaves it no meaning but itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ch {
    pub c: char,
    pub lit: bool,
}

impl Ch {
    pub fn is(self, c: char) -> bool {
        self.c == c && !self.lit
    }
}

pub(crate) fn text(chars: &[Ch]) -> String {
    chars.iter().map(|ch| ch.c).collect()
}

/// What an attribute block holds, before a position reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct AttrBlock {
    label: Option<String>,
    classes: Vec<String>,
    keys: Vec<(String, String)>,
}

impl AttrBlock {
    /// The block `s` spells, braces included: `None` where a part of it is no
    /// `#label`, `.class`, `-` or `key=value`, or it holds none.
    pub fn parse(s: &str) -> Option<Self> {
        let inner = s.strip_prefix('{')?.strip_suffix('}')?;
        let mut out = AttrBlock::default();
        for part in inner.split_whitespace() {
            if let Some(label) = part.strip_prefix('#') {
                if out.label.is_some() || !is_label(label) {
                    return None;
                }
                out.label = Some(label.to_string());
            } else if part == "-" {
                out.classes.push("unnumbered".into());
            } else if let Some(class) = part.strip_prefix('.') {
                if !is_kind_name(class) {
                    return None;
                }
                out.classes.push(class.to_string());
            } else {
                let (key, value) = part.split_once('=')?;
                let word = |s: &str| {
                    !s.is_empty()
                        && s.chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '%' | '_' | '-'))
                };
                if !word(key) || !word(value) || out.keys.iter().any(|(k, _)| k == key) {
                    return None;
                }
                out.keys.push((key.to_string(), value.to_string()));
            }
        }
        (out != AttrBlock::default()).then_some(out)
    }

    /// A heading's or a statement's: a label and `.unnumbered`.
    pub fn named(&self) -> Option<(Option<String>, bool)> {
        let plain = self.keys.is_empty() && self.classes.iter().all(|c| c == "unnumbered");
        plain.then(|| (self.label.clone(), !self.classes.is_empty()))
    }

    /// An equation's: a label alone.
    pub fn equation(&self) -> Option<&str> {
        (self.keys.is_empty() && self.classes.is_empty())
            .then_some(self.label.as_deref())
            .flatten()
    }

    /// An image's: a width alone.
    pub fn image(&self) -> Option<u64> {
        let ([(key, value)], None, true) = (&self.keys[..], &self.label, self.classes.is_empty())
        else {
            return None;
        };
        let width = value.strip_suffix('%')?.parse().ok()?;
        (key == "width" && is_image_width(width)).then_some(width)
    }

    pub fn figure(&self) -> Option<FigureAttrs> {
        let mut out = FigureAttrs {
            label: self.label.clone(),
            ..FigureAttrs::default()
        };
        for class in &self.classes {
            match class.as_str() {
                "unnumbered" => return None,
                _ if out.kind.is_some() => return None,
                kind => out.kind = Some(kind.to_string()),
            }
        }
        for (key, value) in &self.keys {
            figure_key(&mut out, key, value).then_some(())?;
        }
        Some(out)
    }
}

/// Sets a figure's `placement`, `span` or `columns` from its spelling; false
/// for any other key or value.
fn figure_key(out: &mut FigureAttrs, key: &str, value: &str) -> bool {
    match key {
        "placement" => {
            out.placement = Placement::parse(value);
            out.placement.is_some()
        }
        "span" => {
            out.span_page = value == "page";
            out.span_page
        }
        "columns" => {
            out.columns = value.parse().ok().filter(|&n| is_figure_columns(n));
            out.columns.is_some()
        }
        _ => false,
    }
}

/// A statement's `label` and `numbered` as its tag spells them; false for any
/// other key or value.
fn named_key(label: &mut Option<String>, unnumbered: &mut bool, key: &str, value: &str) -> bool {
    match (key, value) {
        ("label", v) if is_label(v) => {
            *label = Some(v.to_string());
            true
        }
        ("numbered", "false") => {
            *unnumbered = true;
            true
        }
        ("numbered", "true") => true,
        _ => false,
    }
}

/// A `qm-figure` tag's attributes, and the names it does not read.
pub(crate) fn figure_tag<'a>(
    attrs: impl Iterator<Item = (&'a String, &'a String)>,
) -> (FigureAttrs, Vec<String>) {
    let (mut out, mut refused) = (FigureAttrs::default(), Vec::new());
    for (key, value) in attrs {
        let read = match key.as_str() {
            "kind" if is_kind_name(value) => {
                out.kind = Some(value.clone());
                true
            }
            "label" if is_label(value) => {
                out.label = Some(value.clone());
                true
            }
            key => figure_key(&mut out, key, value),
        };
        if !read {
            refused.push(key.clone());
        }
    }
    (out, refused)
}

/// A `qm-statement` tag's attributes, its kind in lowercase, and the names it
/// does not read; `None` where it names no kind.
pub(crate) fn statement_tag<'a>(
    attrs: impl Iterator<Item = (&'a String, &'a String)>,
) -> Option<(StatementAttrs, Vec<String>)> {
    let (mut out, mut refused) = (StatementAttrs::default(), Vec::new());
    for (key, value) in attrs {
        let read = match key.as_str() {
            "kind" => {
                out.kind = value.to_ascii_lowercase();
                true
            }
            key => named_key(&mut out.label, &mut out.unnumbered, key, value),
        };
        if !read {
            refused.push(key.clone());
        }
    }
    is_kind_name(&out.kind).then_some((out, refused))
}

/// A stretch of a run: text, or a reference.
#[derive(Debug, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    Ref(Reference),
}

/// `run` parted at each reference it holds.
pub(crate) fn references(run: &[Ch]) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut held = String::new();
    let mut at = 0;
    while at < run.len() {
        let found = match run[at] {
            ch if ch.is('[') => group(&run[at..]),
            ch if ch.is('@') && run.get(at + 1).is_some_and(|n| n.is('{')) => prose(&run[at..]),
            ch if ch.is('@') && !(at > 0 && run[at - 1].c.is_alphanumeric()) => {
                bare(&run[at + 1..]).map(|len| {
                    let key = text(&run[at + 1..at + 1 + len]);
                    (Reference::to_key(key), len + 1)
                })
            }
            _ => None,
        };
        match found {
            Some((reference, len)) => {
                if !held.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut held)));
                }
                out.push(Piece::Ref(reference));
                at += len;
            }
            None => {
                held.push(run[at].c);
                at += 1;
            }
        }
    }
    if !held.is_empty() {
        out.push(Piece::Text(held));
    }
    out
}

/// Per character of `chars`, whether text writes it escaped: an `@` that would
/// open a reference and a `{` that would open an attribute block. A `[` is
/// escaped wherever it stands.
pub(crate) fn escapes(chars: &[char]) -> Vec<bool> {
    let mut out = vec![false; chars.len()];
    for (at, c) in chars.iter().enumerate() {
        let after = &chars[at + 1..];
        out[at] = match c {
            '@' => {
                let label = after.iter().take_while(|c| is_label_char(**c));
                let label: Vec<Ch> = label.map(|&c| Ch { c, lit: false }).collect();
                after.first() == Some(&'{') || bare(&label).is_some()
            }
            '{' => after
                .iter()
                .position(|c| matches!(c, '{' | '}'))
                .filter(|&n| after[n] == '}')
                .is_some_and(|n| {
                    let block: String = chars[at..=at + 1 + n].iter().collect();
                    AttrBlock::parse(&block).is_some()
                }),
            _ => false,
        };
    }
    out
}

/// Whether `markup`, a reference as brackets spell it, may drop them: one
/// plain key a bare `@` reads, `before` and `after` the characters around it.
pub(crate) fn unbracketed<'m>(
    markup: &'m str,
    before: Option<char>,
    after: &[char],
) -> Option<&'m str> {
    let inner = markup.strip_prefix('[')?.strip_suffix(']')?;
    let label = inner.strip_prefix('@')?;
    let runs_on = match after {
        [c, d, ..] if is_label_char(*c) => c.is_alphanumeric() || d.is_alphanumeric(),
        [c, ..] => c.is_alphanumeric(),
        [] => false,
    };
    (is_label(label) && has_prefix(label) && !runs_on && !before.is_some_and(char::is_alphanumeric))
        .then_some(inner)
}

/// The length of the label after a bare `@` that a reference reads, one
/// opening with a [known prefix](PREFIXES) and a colon. Punctuation the label
/// ends before is the sentence's.
pub(crate) fn bare(after: &[Ch]) -> Option<usize> {
    let len = label_len(after.iter().take_while(|ch| !ch.lit).map(|ch| ch.c));
    if after.get(len).is_some_and(|ch| ch.c.is_alphanumeric()) {
        return None;
    }
    let label = text(&after[..len]);
    (is_label(&label) && has_prefix(&label)).then_some(len)
}

/// Whether `label` opens with a prefix a bare `@` reads a reference before, `fig` or
/// `eq` say, and a colon.
pub fn has_prefix(label: &str) -> bool {
    label
        .split_once(':')
        .is_some_and(|(prefix, _)| PREFIXES.contains(&prefix))
}

/// `@{key}`, or `@{key, suffix}`.
fn prose(run: &[Ch]) -> Option<(Reference, usize)> {
    let end = 2 + run[2..]
        .iter()
        .position(|ch| ch.is('}') || ch.is('@'))
        .filter(|&n| run[2 + n].is('}'))?;
    let (key, suffix) = keyed(&run[2..end])?;
    let item = RefItem {
        key,
        prefix: None,
        suffix,
    };
    let reference = Reference {
        items: vec![item],
        form: Some(RefForm::Prose),
    };
    Some((reference, end + 1))
}

/// `[see @a, p. 7; @b]`, each item one key, and each or none of them `-@`.
fn group(run: &[Ch]) -> Option<(Reference, usize)> {
    let end = 1 + run[1..]
        .iter()
        .position(|ch| ch.is(']') || ch.is('['))
        .filter(|&n| run[1 + n].is(']'))?;
    let mut items = Vec::new();
    let mut bare = None;
    for item in run[1..end].split(|ch| ch.is(';')) {
        let at = item.iter().position(|ch| ch.is('@'))?;
        let dash = at > 0 && item[at - 1].is('-');
        let before = &item[..at - usize::from(dash)];
        if before.last().is_some_and(|ch| !ch.c.is_whitespace())
            || *bare.get_or_insert(dash) != dash
        {
            return None;
        }
        let (key, suffix) = keyed(&item[at + 1..])?;
        items.push(RefItem {
            key,
            prefix: settle_affix(&text(before)),
            suffix,
        });
    }
    let form = (bare == Some(true)).then_some(RefForm::Bare);
    Some((Reference { items, form }, end + 1))
}

/// A key, and the suffix a comma parts from it.
fn keyed(chars: &[Ch]) -> Option<(String, Option<String>)> {
    if chars.iter().any(|ch| ch.is('@')) {
        return None;
    }
    let all = text(chars);
    let key = &all[..ref_key_len(&all)];
    if !crate::attrs::is_ref_key(key) {
        return None;
    }
    let rest = &chars[key.chars().count()..];
    let suffix = match rest.iter().position(|ch| !ch.c.is_whitespace()) {
        None => None,
        Some(0) if rest[0].is(',') => settle_affix(&text(&rest[1..])),
        Some(_) => return None,
    };
    Some((key.to_string(), suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str) -> Vec<String> {
        let run: Vec<Ch> = s.chars().map(|c| Ch { c, lit: false }).collect();
        references(&run)
            .into_iter()
            .map(|p| match p {
                Piece::Text(t) => t,
                Piece::Ref(r) => format!("<{}>", r.spelled(str::to_string, str::to_string)),
            })
            .collect()
    }

    #[test]
    fn a_reference_reads_where_its_whole_spelling_does() {
        for (s, want) in [
            ("[@a]", vec!["<[@a]>"]),
            ("x [@a, p. 7]. y", vec!["x ", "<[@a, p. 7]>", ". y"]),
            ("[see @a; @b, ch. 2]", vec!["<[see @a; @b, ch. 2]>"]),
            ("[-@a; -@b]", vec!["<[-@a; -@b]>"]),
            ("@{smith2020} says", vec!["<@{smith2020}>", " says"]),
            ("as @fig:sun.", vec!["as ", "<[@fig:sun]>", "."]),
            ("(@eq:a-b)", vec!["(", "<[@eq:a-b]>", ")"]),
            (
                "@fig:x---which @fig:a--b @fig:x...",
                vec![
                    "<[@fig:x]>",
                    "---which ",
                    "<[@fig:a]>",
                    "--b ",
                    "<[@fig:x]>",
                    "...",
                ],
            ),
            ("[[@a]]", vec!["[", "<[@a]>", "]"]),
        ] {
            assert_eq!(read(s), want, "{s}");
        }
        for s in [
            "@nibs",
            "a@b.org",
            "a@fig:x",
            "@fig:",
            "@fig:sunü",
            "[-@a; @b]",
            "[@a p. 7]",
            "[@a; b]",
            "[a@b]",
            "[^@a]",
            "@{a b}",
            "@{}",
            "@foo:bar",
        ] {
            assert_eq!(read(s), [s], "{s}");
        }
    }

    #[test]
    fn an_attribute_block_reads_whole_or_not_at_all() {
        let figure = |s| AttrBlock::parse(s).and_then(|b| b.figure());
        assert_eq!(
            figure("{#fig:x .table placement=top span=page columns=2}"),
            Some(FigureAttrs {
                kind: Some("table".into()),
                label: Some("fig:x".into()),
                placement: Some(Placement::Top),
                span_page: true,
                columns: Some(2),
            })
        );
        for s in [
            "{}",
            "{x}",
            "{#fig:x y}",
            "{#a #b}",
            "{.a .b}",
            "{#a--b}",
            "{#a .unnumbered}",
            "{-}",
            "{.qm-a}",
            "{columns=1}",
            "{placement=left}",
            "{#}",
        ] {
            assert_eq!(figure(s), None, "{s}");
        }
        let image = |s| AttrBlock::parse(s).and_then(|b| b.image());
        assert_eq!(image("{width=60%}"), Some(60));
        assert_eq!(image("{width=60}"), None);
        assert_eq!(image("{width=0%}"), None);
        assert_eq!(image("{width=60% #x}"), None);
        assert_eq!(AttrBlock::parse("{-}").unwrap().named(), Some((None, true)));
        assert_eq!(AttrBlock::parse("{.wide}").unwrap().named(), None);
    }
}
