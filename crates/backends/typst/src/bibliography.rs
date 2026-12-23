//! A `bibliography` field's value, BibTeX source, read one entry at a time.
//!
//! Typst rejects a whole file for one entry it cannot read, and overflows its
//! stack on an entry that inherits from itself, so what reaches it is the
//! entries that read alone and together ([`Bibliography::source`]), each
//! without the fields that alone keep it from reading. Hayagriva, which Typst
//! reads BibTeX with, judges both.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use biblatex::{
    Bibliography as Parsed, Entry, Pair, ParseErrorKind, RawBibliography, RawChunk, RawEntry,
    Spanned, TypeError,
};

/// How many entries one entry may inherit from, and how many definitions one
/// `@string` may expand to, counting each at every use.
const MAX_REACH: usize = 64;

/// A key no source spells, for an entry read apart from the rest.
const NO_KEY: &str = " ";

/// What a `bibliography` field's source holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bibliography {
    /// The entries that read, in order, after the `@string` definitions; empty
    /// where none does.
    pub source: String,
    /// Each kept entry's key, in order.
    pub keys: Vec<String>,
    pub dropped: Vec<DroppedEntry>,
    /// Each field left out of an entry that is kept.
    pub fields: Vec<DroppedField>,
}

/// A field left out of an entry [`Bibliography::source`] holds.
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedField {
    /// The line of the source it opens on, from 1.
    pub line: usize,
    /// Its entry's key.
    pub key: String,
    pub field: String,
    /// Why it does not read.
    pub reason: String,
}

/// An entry left out of [`Bibliography::source`].
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedEntry {
    /// The line of the source it opens on, from 1.
    pub line: usize,
    /// Its key, where it has one.
    pub key: Option<String>,
    pub reason: DropReason,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DropReason {
    /// An entry above holds its key.
    Duplicate,
    /// Why it does not read.
    Invalid(String),
}

/// One `@…{…}` that reads on its own.
struct Item<'s> {
    span: Range<usize>,
    raw: RawEntry<'s>,
    /// Where each field left out of it stands.
    cut: Vec<Range<usize>>,
    /// What it inherits from, and the other keys it answers to.
    parents: Vec<String>,
    aliases: Vec<String>,
}

impl Bibliography {
    pub fn read(source: &str) -> Self {
        let mut out = Bibliography::default();
        let mut strings: Vec<(Range<usize>, Vec<Pair>)> = Vec::new();
        let mut entries: Vec<(Range<usize>, RawEntry)> = Vec::new();
        let mut dropped: Vec<(usize, Option<String>, DropReason)> = Vec::new();
        for (span, block) in blocks(source) {
            match block {
                Ok(raw) => {
                    if !raw.abbreviations.is_empty() {
                        strings.push((span.clone(), raw.abbreviations));
                    }
                    entries.extend(raw.entries.into_iter().map(|e| (span.clone(), e.v)));
                }
                Err(reason) => {
                    let key = key_of(&source[span.start..]);
                    dropped.push((span.start, key, DropReason::Invalid(reason)));
                }
            }
        }
        drop_deep_strings(&mut strings, &mut dropped);
        let abbreviations: Abbreviations = strings
            .iter()
            .flat_map(|(_, pairs)| pairs)
            .map(|pair| (pair.key.v, pair))
            .collect();
        let mut cut_fields: Vec<(usize, DroppedField)> = Vec::new();

        let mut items: Vec<Item> = Vec::new();
        let mut held: HashSet<String> = HashSet::new();
        for (span, mut raw) in entries {
            let key = raw.key.v.to_string();
            let mut lose = |reason| dropped.push((span.start, Some(key.clone()), reason));
            if key.is_empty() {
                lose(DropReason::Invalid("it has no key".into()));
                continue;
            }
            if held.contains(&key) {
                lose(DropReason::Duplicate);
                continue;
            }
            let mut read = links(&raw, &abbreviations);
            let bad = match read {
                Ok(_) => Vec::new(),
                Err(_) => faulty_fields(&raw, &abbreviations).unwrap_or_default(),
            };
            let cut = bad
                .iter()
                .map(|(i, reason)| {
                    let at = field_span(source, &span, &raw, *i);
                    let field = DroppedField {
                        line: 0,
                        key: key.clone(),
                        field: raw.fields[*i].key.v.to_string(),
                        reason: reason.clone(),
                    };
                    cut_fields.push((at.start, field));
                    at
                })
                .collect();
            if !bad.is_empty() {
                raw = without(&raw, bad.iter().map(|(i, _)| *i));
                read = links(&raw, &abbreviations);
            }
            match read {
                Ok((parents, aliases)) => {
                    held.insert(key);
                    held.extend(aliases.iter().cloned());
                    items.push(Item {
                        span,
                        raw,
                        cut,
                        parents,
                        aliases,
                    });
                }
                Err(reason) => lose(DropReason::Invalid(reason)),
            }
        }
        for i in deep(&items).into_iter().rev() {
            let item = items.remove(i);
            dropped.push((
                item.span.start,
                Some(item.raw.key.v.to_string()),
                DropReason::Invalid(
                    "its `crossref` or `xdata` leads back to itself or too far".into(),
                ),
            ));
        }
        // An entry reads with what it inherits, so the rest are read together,
        // and again without each one that does not read.
        while let Err((at, reason)) = together(&items, &abbreviations) {
            let item = items.remove(at);
            dropped.push((item.span.start, Some(item.raw.key.v.to_string()), reason));
        }

        if !items.is_empty() {
            for (span, _) in &strings {
                out.source.push_str(source[span.clone()].trim_end());
                out.source.push('\n');
            }
            for item in &items {
                let mut at = item.span.start;
                for cut in &item.cut {
                    out.source.push_str(&source[at..cut.start]);
                    at = cut.end;
                }
                out.source.push_str(source[at..item.span.end].trim_end());
                out.source.push('\n');
            }
        }
        let line = |at: usize| source[..at].matches('\n').count() + 1;
        out.keys = items.iter().map(|i| i.raw.key.v.to_string()).collect();
        dropped.sort_by_key(|(at, _, _)| *at);
        out.dropped = dropped
            .into_iter()
            .map(|(at, key, reason)| DroppedEntry {
                line: line(at),
                key,
                reason,
            })
            .collect();
        out.fields = cut_fields
            .into_iter()
            .filter(|(_, field)| out.keys.contains(&field.key))
            .map(|(at, field)| DroppedField {
                line: line(at),
                ..field
            })
            .collect();
        out
    }
}

/// Each `@…{…}` of `source` with its range, as the parser reads it alone. Text
/// between two is a comment, as `@comment{…}` and `@preamble{…}` are here. One
/// that does not read runs to the next line that opens another.
fn blocks(source: &str) -> Vec<(Range<usize>, Result<RawBibliography<'_>, String>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = source[at..].chars().next() {
        if c == '%' {
            at += source[at..].find('\n').unwrap_or(source.len() - at);
            continue;
        }
        if c != '@' {
            at += c.len_utf8();
            continue;
        }
        let name: String = source[at + 1..]
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        let body = source[at + 1 + name.len()..].trim_start();
        if name.is_empty() || !body.starts_with(['{', '(']) {
            at += 1;
            continue;
        }
        let end = balanced(&source[at..]).map(|n| at + n);
        if matches!(name.to_ascii_lowercase().as_str(), "comment" | "preamble") {
            at = end.unwrap_or(source.len());
            continue;
        }
        let read = match end {
            Some(end) => parse_at(source, at, end),
            None => Err("a brace or a quote in it is not closed".to_string()),
        };
        let next = match (&read, end) {
            (_, Some(end)) => end,
            _ => next_opening(source, at + 1),
        };
        out.push((at..next, read));
        at = next;
    }
    out
}

/// The parser's reading of `source[at..end]`.
fn parse_at(source: &str, at: usize, end: usize) -> Result<RawBibliography<'_>, String> {
    let raw = RawBibliography::parse(&source[at..end]).map_err(|e| e.kind.to_string())?;
    match raw.entries.len() + usize::from(!raw.abbreviations.is_empty()) {
        1 => Ok(raw),
        _ => Err("it does not read as one entry".to_string()),
    }
}

/// The bytes to the brace closing the first one `s` opens.
fn balanced(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '{' => depth += 1,
            '}' if depth <= 1 => return Some(i + 1),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where the next line opening `@name{` starts after `from`, else the end.
fn next_opening(source: &str, from: usize) -> usize {
    source[from..]
        .match_indices('\n')
        .map(|(i, _)| from + i + 1)
        .find_map(|line| {
            let rest = &source[line..];
            let at = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            let name = rest[at..].strip_prefix('@')?;
            let body = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
            (body.len() < name.len() && body.trim_start().starts_with('{')).then_some(line + at)
        })
        .unwrap_or(source.len())
}

/// The key of an entry that does not read, where the text after its opening
/// brace spells one.
fn key_of(entry: &str) -> Option<String> {
    let body = entry.split_once('{')?.1.trim_start();
    let key = &body[..body
        .find(|c: char| matches!(c, ',' | '}') || c.is_control() || c.is_whitespace())
        .unwrap_or(body.len())];
    let after = body[key.len()..].trim_start();
    (!key.is_empty() && !key.contains(['=', '{']) && after.starts_with(','))
        .then(|| key.to_string())
}

/// Drop each `@string` whose definition expands through itself or past
/// [`MAX_REACH`] others.
fn drop_deep_strings(
    strings: &mut Vec<(Range<usize>, Vec<Pair>)>,
    dropped: &mut Vec<(usize, Option<String>, DropReason)>,
) {
    let mut uses: HashMap<&str, Vec<&str>> = HashMap::new();
    for pair in strings.iter().flat_map(|(_, pairs)| pairs) {
        let named = pair.value.v.iter().filter_map(|chunk| match chunk.v {
            RawChunk::Abbreviation(name) => Some(name),
            RawChunk::Normal(_) => None,
        });
        uses.insert(pair.key.v, named.collect());
    }
    let far = |name: &str| {
        reaches_far(name, |n, next| {
            next.extend(uses.get(n).into_iter().flatten().copied())
        })
    };
    strings.retain(|(span, pairs)| {
        let Some(pair) = pairs.iter().find(|p| far(p.key.v)) else {
            return true;
        };
        let reason = "its `@string` definition leads back to itself or too far".to_string();
        dropped.push((
            span.start,
            Some(pair.key.v.to_string()),
            DropReason::Invalid(reason),
        ));
        false
    });
}

/// Whether walking `next` from `start` visits more than [`MAX_REACH`] nodes,
/// one visit for each way there is to reach a node.
fn reaches_far<N: Copy>(start: N, next: impl Fn(N, &mut Vec<N>)) -> bool {
    let mut open = vec![start];
    let mut seen = 0;
    while let Some(n) = open.pop() {
        seen += 1;
        if seen > MAX_REACH {
            return true;
        }
        next(n, &mut open);
    }
    false
}

/// Each `@string`, by its name.
type Abbreviations<'a, 's> = HashMap<&'s str, &'a Pair<'s>>;

/// The abbreviations `raw` uses, and those they do.
fn used<'s>(raw: &RawEntry<'s>, abbreviations: &Abbreviations<'_, 's>) -> Vec<Pair<'s>> {
    let mut held: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    let mut open: Vec<&Pair> = raw.fields.iter().collect();
    while let Some(pair) = open.pop() {
        for chunk in &pair.value.v {
            if let RawChunk::Abbreviation(name) = chunk.v
                && let Some(named) = abbreviations.get(name)
                && held.insert(name)
            {
                out.push((*named).clone());
                open.push(named);
            }
        }
    }
    out
}

/// `raw` without the fields at `bad`.
fn without<'s>(raw: &RawEntry<'s>, bad: impl Iterator<Item = usize>) -> RawEntry<'s> {
    let bad: HashSet<usize> = bad.collect();
    let mut raw = raw.clone();
    let mut at = 0;
    raw.fields.retain(|_| {
        at += 1;
        !bad.contains(&(at - 1))
    });
    raw
}

/// The fields `raw`, which does not read, reads without, ascending and each
/// with why: every one that does not read as its entry's only one, then the
/// first whose absence is enough. `None` where no such set is.
fn faulty_fields(raw: &RawEntry, abbreviations: &Abbreviations) -> Option<Vec<(usize, String)>> {
    let all = 0..raw.fields.len();
    let mut bad: Vec<(usize, String)> = all
        .clone()
        .filter_map(|i| {
            let alone = without(raw, all.clone().filter(|&k| k != i));
            Some((i, links(&alone, abbreviations).err()?))
        })
        .collect();
    let rest = |bad: &[(usize, String)], and: Option<usize>| {
        let raw = without(raw, bad.iter().map(|(i, _)| *i).chain(and));
        links(&raw, abbreviations)
    };
    if let Err(reason) = rest(&bad, None) {
        let one = all.clone().find(|&i| rest(&bad, Some(i)).is_ok())?;
        bad.push((one, reason));
        bad.sort();
    }
    Some(bad)
}

/// Where the field at `i` of `raw`, read from `source[span]`, stands: to the
/// next one, or to the brace closing the entry.
fn field_span(source: &str, span: &Range<usize>, raw: &RawEntry, i: usize) -> Range<usize> {
    let end = match raw.fields.get(i + 1) {
        Some(next) => span.start + next.key.span.start,
        None => span.start + source[span.clone()].trim_end().len() - 1,
    };
    span.start + raw.fields[i].key.span.start..end
}

/// The keys `raw` inherits from and the other keys it answers to, where it
/// reads. It is read apart from every other entry and with its links renamed,
/// since resolving an entry follows them.
fn links(
    raw: &RawEntry,
    abbreviations: &Abbreviations,
) -> Result<(Vec<String>, Vec<String>), String> {
    const LINKS: [(&str, &str); 3] = [
        ("crossref", "qm-crossref"),
        ("xdata", "qm-xdata"),
        ("ids", "qm-ids"),
    ];
    let mut raw = raw.clone();
    raw.key.v = NO_KEY;
    let used = used(&raw, abbreviations);
    for pair in &mut raw.fields {
        let link = LINKS
            .iter()
            .find(|(name, _)| pair.key.v.eq_ignore_ascii_case(name));
        if let Some((_, apart)) = link {
            pair.key.v = apart;
        }
    }
    let entry = Parsed::from_raw(RawBibliography {
        preamble: String::new(),
        entries: vec![Spanned::detached(raw)],
        abbreviations: used,
    })
    .map_err(|e| e.kind.to_string())?
    .into_vec()
    .remove(0);
    typed(&entry).map_err(|e| e.kind.to_string())?;
    let keys = |field: &str| entry.get_as::<Vec<String>>(field).unwrap_or_default();
    let mut parents: Vec<String> = entry.get_as("qm-crossref").into_iter().collect();
    parents.extend(keys("qm-xdata"));
    Ok((parents, keys("qm-ids")))
}

/// The items inheriting through themselves or from more than [`MAX_REACH`]
/// others, ascending.
fn deep(items: &[Item]) -> Vec<usize> {
    let mut named: HashMap<&str, usize> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        named.insert(item.raw.key.v, i);
        named.extend(item.aliases.iter().map(|a| (a.as_str(), i)));
    }
    let parents: Vec<Vec<usize>> = items
        .iter()
        .map(|item| {
            let named = item.parents.iter().filter_map(|p| named.get(p.as_str()));
            named.copied().collect()
        })
        .collect();
    (0..items.len())
        .filter(|&i| reaches_far(i, |n, next| next.extend(&parents[n])))
        .collect()
}

/// Read every item with what it inherits, as Typst does. `Err` names the first
/// that does not read.
fn together(items: &[Item], abbreviations: &Abbreviations) -> Result<(), (usize, DropReason)> {
    let build = |items: &[Item]| {
        Parsed::from_raw(RawBibliography {
            preamble: String::new(),
            entries: items
                .iter()
                .map(|i| Spanned::detached(i.raw.clone()))
                .collect(),
            abbreviations: abbreviations.values().map(|&p| p.clone()).collect(),
        })
    };
    let reason = |kind: ParseErrorKind| match kind {
        ParseErrorKind::DuplicateKey(_) => DropReason::Duplicate,
        kind => DropReason::Invalid(kind.to_string()),
    };
    let parsed = match build(items) {
        Ok(parsed) => parsed,
        Err(e) => {
            // The error names no entry, so the first prefix that fails does.
            let mut at = 0;
            let mut end = items.len();
            while at + 1 < end {
                let mid = (at + end) / 2;
                match build(&items[..mid]) {
                    Ok(_) => at = mid,
                    Err(_) => end = mid,
                }
            }
            let kind = build(&items[..end]).err().map_or(e.kind, |e| e.kind);
            return Err((end - 1, reason(kind)));
        }
    };
    for (i, entry) in parsed.iter().enumerate() {
        typed(entry).map_err(|e| (i, DropReason::Invalid(e.kind.to_string())))?;
    }
    Ok(())
}

/// Whether `entry` converts to what Typst cites.
fn typed(entry: &Entry) -> Result<(), TypeError> {
    hayagriva::Entry::try_from(entry).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The keys Typst reads `bib.source` to hold.
    fn typst_reads(bib: &Bibliography) -> Vec<String> {
        let library = hayagriva::io::from_biblatex_str(&bib.source)
            .unwrap_or_else(|e| panic!("{e:?}\n{}", bib.source));
        library.iter().map(|e| e.key().to_string()).collect()
    }

    fn read(source: &str) -> (Vec<String>, Vec<(usize, Option<String>)>) {
        let bib = Bibliography::read(source);
        if !bib.source.is_empty() {
            assert_eq!(typst_reads(&bib), bib.keys);
        }
        let dropped = bib.dropped.into_iter().map(|d| (d.line, d.key)).collect();
        (bib.keys, dropped)
    }

    fn lost(line: usize, key: &str) -> (usize, Option<String>) {
        (line, Some(key.to_string()))
    }

    #[test]
    fn a_bad_entry_is_dropped_at_its_line_and_the_rest_are_kept() {
        let unclosed =
            "@article{a, title={A}, year=2020}\n\n@book{b, title={B\n}\n\n@book{c, title={C}}\n";
        assert_eq!(
            read(unclosed),
            (vec!["a".into(), "c".into()], vec![lost(3, "b")])
        );
        let no_comma = "@article{a, title={A} year=2020}\n@book{c, title={C}}";
        assert_eq!(read(no_comma), (vec!["c".into()], vec![lost(1, "a")]));
    }

    #[test]
    fn a_bad_field_is_dropped_and_its_entry_kept() {
        let source = "@article{a, title={A},\n journal=nope, year={in press}, volumes={many},\n month=sept}\n@book{c, title={C}, volumes={many}, year={}}";
        assert_eq!(read(source), (vec!["a".into(), "c".into()], vec![]));
        let bib = Bibliography::read(source);
        let cut: Vec<(usize, &str, &str)> = bib
            .fields
            .iter()
            .map(|f| (f.line, f.key.as_str(), f.field.as_str()))
            .collect();
        assert_eq!(
            cut,
            [
                (2, "a", "journal"),
                (2, "a", "year"),
                (3, "a", "month"),
                (4, "c", "year")
            ],
            "Typst reads no `volumes` of these entries"
        );
        assert!(bib.source.contains("title={C}, volumes={many}"));
    }

    #[test]
    fn a_repeated_key_keeps_the_first() {
        let bib = Bibliography::read("@book{a, title={One}}\n@book{a, title={Two}}");
        assert!(bib.source.contains("One") && !bib.source.contains("Two"));
        assert_eq!(bib.dropped[0].reason, DropReason::Duplicate);
    }

    #[test]
    fn strings_comments_and_months_read() {
        let source = "@string{jo = \"Journal\"}\n% @book{no, title={No}}\nText.\n@comment{x {y} @book{no}}\n@article{a, title={A}, journal=jo # { B}, month=jan, year=2020}";
        assert_eq!(read(source), (vec!["a".into()], vec![]));
    }

    #[test]
    fn an_entry_or_a_string_that_leads_back_to_itself_is_dropped() {
        let entries = "@book{a, title={A}, crossref={b}}\n@book{b, title={B}, xdata={a}}\n@book{c, title={C}}";
        assert_eq!(
            read(entries),
            (vec!["c".into()], vec![lost(1, "a"), lost(2, "b")])
        );
        let strings =
            "@string{x = y}\n@string{y = x}\n@book{a, title=x, year=2020}\n@book{c, title={C}}";
        let bib = Bibliography::read(strings);
        assert_eq!(typst_reads(&bib), ["a", "c"]);
        assert_eq!((bib.dropped.len(), bib.fields.len()), (2, 1));
    }

    #[test]
    fn a_chapter_inherits_from_its_book() {
        let source =
            "@incollection{a, title={A}, crossref={b}}\n@collection{b, title={B}, year=2020}";
        assert_eq!(read(source), (vec!["a".into(), "b".into()], vec![]));
    }

    fn token() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec![
            "@book{a,",
            "@article{b,",
            "@inproceedings{c,",
            "@xdata{d,",
            "@string{s=",
            "@comment{",
            "}\n",
            "}",
            "{",
            "\n",
            " title={T}",
            " title={A {B} \\\"o $x$}",
            ",",
            " date={2020-01}",
            " date={2020-99-99}",
            " year=2020",
            " month=jan",
            " eventdate={x}",
            " crossref={a}",
            " crossref={b}",
            " xdata={d}",
            " ids={a, z}",
            " volumes={many}",
            " volumes={III}",
            " language={french}",
            " editor={A and B}",
            " editortype={king}",
            " url={https://x.io}",
            " urldate={2020-0-0}",
            " journal=s",
            "\"x\"",
            "=",
            "#",
            " s",
            "\\",
            "%",
            "@",
            "é",
            " pages={1--}",
            " edition={2nd}",
            " type={x}",
            " langid={zz}",
            "$",
        ])
    }

    proptest! {
        /// Whatever the source, Typst reads what is kept, under the keys named.
        #[test]
        fn typst_reads_what_is_kept(tokens in prop::collection::vec(token(), 0..40)) {
            read(&tokens.concat());
        }

        /// And where each entry is whole, whatever its fields hold.
        #[test]
        fn typst_reads_whole_entries(entries in prop::collection::vec((0..4usize, prop::collection::vec(token(), 0..6)), 0..6)) {
            let source: String = entries
                .iter()
                .map(|(k, fields)| {
                    let (kind, key) = [("article", "a"), ("proceedings", "b"), ("incollection", "c"), ("xdata", "d")][*k];
                    let fields: Vec<_> = fields.iter().filter(|f| f.contains('=') && !f.contains('@')).copied().collect();
                    format!("@{kind}{{{key}, {}}}\n", fields.join(","))
                })
                .collect();
            read(&source);
        }
    }
}
