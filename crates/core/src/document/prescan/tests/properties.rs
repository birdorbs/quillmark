//! The prescan reads comments and tags out of YAML it did not write.
//!
//! Generated documents carry a comment at any or every slot, written with each
//! block sequence under a key both ways: indented past the key, and at its
//! column. Both spellings read back into the slots the generator wrote, and
//! `to_markdown` round-trips the document. Over arbitrary fence bodies the parse
//! never panics, and the prescan's parser reads the root node of each body the
//! value parse reads and refuses what follows it.

use proptest::prelude::*;
use serde_json::{Map, Value};
use serde_saphyr::granit_parser::{Event, Parser, ScanError};

use super::super::{Refusal, options, prescan_fence_content};
use crate::document::{Document, NestedComment, PayloadItem};
use crate::value::{PathSegment, QuillValue};

#[derive(Debug, Clone)]
enum Node {
    Word(String),
    Absent,
    /// An empty value under this tag.
    Tagged(&'static str),
    EmptyMap,
    EmptySeq,
    Map(Vec<(String, Node)>),
    Seq(Vec<Node>),
}

impl Node {
    fn json(&self) -> Value {
        match self {
            Node::Word(w) => Value::String(w.clone()),
            Node::Absent => Value::Null,
            Node::Tagged(tag) if reads_text(tag) => Value::String(String::new()),
            Node::Tagged(_) => Value::Null,
            Node::EmptyMap => Value::Object(Map::new()),
            Node::EmptySeq => Value::Array(Vec::new()),
            Node::Map(entries) => {
                Value::Object(entries.iter().map(|(k, v)| (k.clone(), v.json())).collect())
            }
            Node::Seq(items) => Value::Array(items.iter().map(Node::json).collect()),
        }
    }
}

/// `!!str` and `!` read an empty value as text; `!!null` and an unknown tag as
/// null.
fn reads_text(tag: &str) -> bool {
    matches!(tag, "!!str" | "!")
}

fn distinct(entries: Vec<(String, Node)>) -> Vec<(String, Node)> {
    let mut seen = std::collections::HashSet::new();
    entries
        .into_iter()
        .filter(|(k, _)| seen.insert(k.clone()))
        .collect()
}

fn arb_entries(node: impl Strategy<Value = Node>) -> impl Strategy<Value = Vec<(String, Node)>> {
    prop::collection::vec(("k[a-z0-9]{0,2}", node), 1..4).prop_map(distinct)
}

fn arb_node() -> impl Strategy<Value = Node> {
    let leaf = prop_oneof![
        4 => "v[a-z0-9]{0,3}".prop_map(Node::Word),
        1 => Just(Node::Absent),
        1 => prop::sample::select(&["!!str", "!", "!!null", "!t"][..]).prop_map(Node::Tagged),
        1 => Just(Node::EmptyMap),
        1 => Just(Node::EmptySeq),
    ];
    leaf.prop_recursive(4, 48, 4, |inner| {
        prop_oneof![
            2 => arb_entries(inner.clone()).prop_map(Node::Map),
            2 => prop::collection::vec(inner, 1..4).prop_map(Node::Seq),
        ]
    })
}

/// Which slots carry a comment, cycled: `[true]` is every slot.
fn arb_fill() -> impl Strategy<Value = Vec<bool>> {
    prop_oneof![
        Just(vec![true]),
        prop::collection::vec(prop::bool::weighted(0.7), 1..48),
    ]
}

#[derive(Debug, PartialEq)]
enum Item {
    Field(String),
    Comment(String, bool),
}

/// Writes a payload as a hand might, recording the slot each comment takes in
/// the document model. The layout is `to_markdown`'s but for `zero`, which
/// writes a sequence under a key at the key's column.
struct Render {
    zero: bool,
    fill: Vec<bool>,
    slot: usize,
    count: usize,
    src: String,
    /// Each top-level item, with the slot it takes: its position, then `0`
    /// for an own-line comment, `1` for a field and `2` for a trailer.
    items: Vec<(usize, usize, Item)>,
    nested: Vec<NestedComment>,
}

/// The slot of a comment below the value of `entries[i]` that holds none: it
/// waits for the next key, or follows the last.
fn next_slot(entries: &[(String, Node)], i: usize) -> usize {
    (i + 1).min(entries.len())
}

fn child(path: &[PathSegment], segment: PathSegment) -> Vec<PathSegment> {
    let mut path = path.to_vec();
    path.push(segment);
    path
}

fn trailer(text: &Option<String>) -> String {
    text.as_ref()
        .map_or_else(String::new, |t| format!(" # {}", spaced(t)))
}

/// `c`, numbered `cN`, as a hand might end it: bare or past trailing
/// whitespace, which its text does not keep.
fn spaced(c: &str) -> String {
    let n: usize = c[1..].parse().expect("a numbered comment");
    format!("{c}{}", ["", "  ", " \t", "\u{3000}"][n % 4])
}

impl Render {
    fn new(zero: bool, fill: Vec<bool>) -> Self {
        Self {
            zero,
            fill,
            slot: 0,
            count: 0,
            src: String::new(),
            items: Vec::new(),
            nested: Vec::new(),
        }
    }

    fn comment(&mut self) -> Option<String> {
        let on = self.fill[self.slot % self.fill.len()];
        self.slot += 1;
        on.then(|| {
            self.count += 1;
            format!("c{}", self.count)
        })
    }

    fn line(&mut self, column: usize, text: &str) {
        self.src.push_str(&" ".repeat(column));
        self.src.push_str(text);
        self.src.push('\n');
    }

    fn mark(&mut self, path: &[PathSegment], position: usize, text: &str, inline: bool) {
        if path.is_empty() {
            let comment = Item::Comment(text.to_string(), inline);
            self.items
                .push((position, 2 * usize::from(inline), comment));
            return;
        }
        self.nested.push(NestedComment {
            container_path: path.to_vec(),
            position,
            text: text.to_string(),
            inline,
        });
    }

    fn own(&mut self, column: usize, path: &[PathSegment], position: usize) {
        if let Some(c) = self.comment() {
            self.line(column, &format!("# {}", spaced(&c)));
            self.mark(path, position, &c, false);
        }
    }

    fn field(&mut self, path: &[PathSegment], position: usize, k: &str) {
        if path.is_empty() {
            self.items.push((position, 1, Item::Field(k.to_string())));
        }
    }

    /// A key's line and its value's lines, `lead` ahead of the key, which sits
    /// at `column`. `path` is the value's. Answers a comment written under a
    /// value that holds none, which the caller's slot after the entry takes.
    fn entry(
        &mut self,
        lead: String,
        column: usize,
        k: &str,
        v: &Node,
        path: &[PathSegment],
        t: &Option<String>,
    ) -> Option<String> {
        let t = trailer(t);
        let head = |sep: &str| format!("{lead}{k}{sep}{t}");
        match v {
            Node::Word(w) => self.line(0, &head(&format!(": {w}"))),
            Node::Tagged(tag) if reads_text(tag) => {
                self.line(0, &head(&format!(": {tag}")));
                let c = self.comment()?;
                self.line(column + 2, &format!("# {}", spaced(&c)));
                return Some(c);
            }
            Node::Absent | Node::Tagged(_) | Node::EmptyMap | Node::EmptySeq => {
                let sep = match v {
                    Node::Tagged(tag) => format!(": {tag}"),
                    Node::EmptyMap => ": {}".to_string(),
                    Node::EmptySeq => ": []".to_string(),
                    _ => ":".to_string(),
                };
                self.line(0, &head(&sep));
                self.own(column + 2, path, 0);
            }
            Node::Map(entries) => {
                self.line(0, &head(":"));
                self.map(entries, 0, column + 2, path);
            }
            Node::Seq(items) => {
                self.line(0, &head(":"));
                let dash = if self.zero { column } else { column + 2 };
                self.seq(items, dash, path, self.zero);
            }
        }
        None
    }

    /// A mapping's entries from `from` on, at `column`.
    fn map(
        &mut self,
        entries: &[(String, Node)],
        from: usize,
        column: usize,
        path: &[PathSegment],
    ) {
        let n = entries.len();
        for (i, (k, v)) in entries.iter().enumerate().skip(from) {
            self.own(column, path, i);
            self.field(path, i, k);
            let t = self.comment();
            if let Some(t) = &t {
                self.mark(path, i, t, true);
            }
            let value = child(path, PathSegment::Key(k.clone()));
            if let Some(c) = self.entry(" ".repeat(column), column, k, v, &value, &t) {
                self.mark(path, next_slot(entries, i), &c, false);
            }
        }
        self.own(column, path, n);
    }

    /// A comment at the dashes' column after the last item is the next key's
    /// when the dashes sit at that key's column, so one inside the sequence
    /// goes a column past them.
    fn seq(&mut self, items: &[Node], dash: usize, path: &[PathSegment], at_key: bool) {
        for (i, item) in items.iter().enumerate() {
            self.own(dash, path, i);
            let t = self.comment();
            self.item(dash, item, path, i, t);
        }
        self.own(dash + usize::from(at_key), path, items.len());
    }

    fn item(
        &mut self,
        dash: usize,
        item: &Node,
        path: &[PathSegment],
        i: usize,
        t: Option<String>,
    ) {
        let own = child(path, PathSegment::Index(i));
        match item {
            Node::Map(entries) => {
                let (k, v) = &entries[0];
                let value = child(&own, PathSegment::Key(k.clone()));
                let lead = self.comment();
                let first = self.comment();
                let after = if lead.is_some() || (t.is_some() && first.is_some()) {
                    if let Some(t) = &t {
                        self.mark(path, i, t, true);
                    }
                    self.line(dash, &format!("-{}", trailer(&t)));
                    if let Some(c) = &lead {
                        self.line(dash + 2, &format!("# {}", spaced(c)));
                        self.mark(&own, 0, c, false);
                    }
                    if let Some(f) = &first {
                        self.mark(&own, 0, f, true);
                    }
                    self.entry(" ".repeat(dash + 2), dash + 2, k, v, &value, &first)
                } else {
                    // The dash line's trailer is the item's.
                    let t = t.or(first);
                    if let Some(t) = &t {
                        self.mark(path, i, t, true);
                    }
                    self.entry(
                        format!("{}- ", " ".repeat(dash)),
                        dash + 2,
                        k,
                        v,
                        &value,
                        &t,
                    )
                };
                if let Some(c) = after {
                    self.mark(&own, next_slot(entries, 0), &c, false);
                }
                self.map(entries, 1, dash + 2, &own);
            }
            Node::Seq(inner) => {
                if let Some(t) = &t {
                    self.mark(path, i, t, true);
                }
                self.line(dash, &format!("-{}", trailer(&t)));
                self.seq(inner, dash + 2, &own, false);
            }
            scalar => {
                if let Some(t) = &t {
                    self.mark(path, i, t, true);
                }
                let text = match scalar {
                    Node::Word(w) => w.as_str(),
                    Node::Tagged(tag) => tag,
                    Node::EmptyMap => "{}",
                    Node::EmptySeq => "[]",
                    _ => "null",
                };
                self.line(dash, &format!("- {text}{}", trailer(&t)));
            }
        }
    }
}

/// Where `c` emits among the comments of fields holding `fields`: at each level
/// the place its path takes in the value, then its slot.
fn emit_order(fields: &Map<String, Value>, c: &NestedComment) -> Vec<usize> {
    let mut order = Vec::new();
    let mut map = fields;
    let mut value: Option<&Value> = None;
    for segment in &c.container_path {
        let (place, next) = match (segment, value) {
            (PathSegment::Index(i), Some(Value::Array(items))) => (*i, &items[*i]),
            (PathSegment::Key(k), _) => {
                let place = map
                    .keys()
                    .position(|x| x == k)
                    .expect("a key the value holds");
                (place, &map[k])
            }
            _ => unreachable!("a path into the value"),
        };
        order.extend([place, 2]);
        value = Some(next);
        if let Value::Object(inner) = next {
            map = inner;
        }
    }
    order.extend([c.position, usize::from(c.inline)]);
    order
}

fn items_of(doc: &Document) -> Vec<Item> {
    doc.document_card()
        .payload()
        .items()
        .iter()
        .filter_map(|item| match item {
            PayloadItem::Field { key, .. } => Some(Item::Field(key.clone())),
            PayloadItem::Comment { text, inline } => Some(Item::Comment(text.clone(), *inline)),
            _ => None,
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Every comment reads back into the slot it was written at, under either
    /// sequence indentation, and the document round-trips through `to_markdown`.
    #[test]
    fn every_comment_reads_back_into_its_slot(
        entries in arb_entries(arb_node()),
        fill in arb_fill(),
    ) {
        let Value::Object(fields) = Node::Map(entries.clone()).json() else {
            unreachable!("a mapping reads as an object");
        };
        for zero in [false, true] {
            let mut render = Render::new(zero, fill.clone());
            render.map(&entries, 0, 0, &[]);
            let src = format!("~~~yaml\n$quill: q\n{}~~~\n", render.src);
            let doc = Document::parse(&src)
                .unwrap_or_else(|e| panic!("the rendering parses: {e}\n{src}"))
                .document;
            let payload = doc.document_card().payload();
            let mut items = render.items;
            items.sort_by_key(|&(position, kind, _)| (position, kind));
            let items: Vec<Item> = items.into_iter().map(|(.., item)| item).collect();
            prop_assert_eq!(items_of(&doc), items, "{}", src);
            let mut nested = render.nested;
            nested.sort_by_cached_key(|c| emit_order(&fields, c));
            prop_assert_eq!(payload.nested_comments(), &nested[..], "{}", src);
            for (k, v) in &fields {
                prop_assert_eq!(payload.get(k).map(QuillValue::as_json), Some(v), "{}", src);
            }

            let md = doc.to_markdown();
            let back = Document::parse(&md)
                .unwrap_or_else(|e| panic!("the emission parses: {e}\n{md}"))
                .document;
            prop_assert_eq!(&back, &doc, "Source:\n{}\nEmitted:\n{}", src, md);
        }
    }
}

/// One line of block YAML from the pieces that decide where a comment or tag
/// lands: indentation, dashes, a key, a value, a trailing comment.
fn arb_line() -> impl Strategy<Value = String> {
    let indent = prop::sample::select(&["", " ", "  ", "    ", "      "][..]);
    let dashes = prop::sample::select(&["", "", "- ", "- - ", "-"][..]);
    let key = prop::sample::select(
        &[
            "",
            "k: ",
            "j: ",
            "k:",
            "\"q k\": ",
            "? ",
            "!t m: ",
            "<<: ",
            "*a : ",
        ][..],
    );
    let value = prop::sample::select(
        &[
            "",
            "v",
            "w x",
            "[a, b]",
            "{a: 1}",
            "[]",
            "{}",
            "!t v",
            "&a v",
            "*a",
            "|",
            "null",
            "[a,",
            "'q",
            "!!str",
            "!",
            "{<<: *a}",
            "[*a]",
            "&a {x: 1}",
        ][..],
    );
    let comment = prop::sample::select(&["", "", " # c", "# own", " #"][..]);
    (indent, dashes, key, value, comment).prop_map(|(i, d, k, v, c)| format!("{i}{d}{k}{v}{c}"))
}

/// The error the prescan's parser meets in `body`, and whether it lies inside
/// the root node, which is all of `body` the value parse reads.
fn refusal(body: &str) -> Option<(ScanError, bool)> {
    let mut open = 0usize;
    let mut inside = true;
    for next in Parser::new_from_str_with_options(body, options()) {
        match next {
            Err(refusal) => return Some((refusal, inside)),
            Ok((Event::MappingStart { .. } | Event::SequenceStart { .. }, _)) => open += 1,
            Ok((Event::MappingEnd { .. } | Event::SequenceEnd { .. }, _)) => {
                open -= 1;
                inside &= open > 0;
            }
            Ok((Event::Scalar { .. } | Event::Alias { .. }, _)) => inside &= open > 0,
            Ok(_) => {}
        }
    }
    None
}

fn arb_body() -> impl Strategy<Value = String> {
    prop::collection::vec(arb_line(), 0..14).prop_map(|lines| lines.join("\n"))
}

/// A body with a run of up to 200 own-line comments at one of its lines: the
/// parser buffers such a run while it works out the entry after it.
fn arb_run() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(arb_line(), 1..14),
        any::<prop::sample::Index>(),
        0..200usize,
    )
        .prop_map(|(mut lines, at, run)| {
            let at = at.index(lines.len() + 1);
            lines.splice(at..at, std::iter::repeat_n("# r".to_string(), run));
            lines.join("\n")
        })
}

/// Any text, its lines ended by `\n`, `\r\n` or a lone `\r`, some of them
/// written from the pieces that decide where a comment lands.
fn arb_text() -> impl Strategy<Value = String> {
    let line = prop_oneof!["[\\PC\\t]{0,40}", arb_line()];
    let end = prop::sample::select(&["\n", "\r\n", "\r"][..]);
    prop::collection::vec((line, end), 0..12)
        .prop_map(|lines| lines.into_iter().map(|(line, end)| line + end).collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// The value parse reads the root node and the prescan the whole body, so
    /// the prescan's parser reads the root as the value parse does and refuses
    /// what follows it: text past the root would drop.
    #[test]
    fn the_prescan_parser_reads_what_the_value_parse_reads(
        body in prop_oneof![arb_body(), arb_run(), arb_text()],
    ) {
        if crate::value::parse_yaml::<Value>(&body).is_ok() {
            if let Some((refusal, inside)) = refusal(&body) {
                prop_assert!(!inside, "{:?}\n{}", refusal, body);
                prop_assert!(
                    matches!(
                        prescan_fence_content(&body),
                        Err(Refusal::PastRoot { .. } | Refusal::SharedKey { .. })
                    ),
                    "{:?}\n{}", refusal, body
                );
            }
        }
    }

    /// The parse refuses or reads a fence body, never panics, prescan included.
    #[test]
    fn a_document_parse_refuses_rather_than_panics(
        body in prop_oneof![arb_body(), arb_text()],
    ) {
        let _ = Document::parse(&format!("~~~\n$quill: q\n{body}\n~~~\n"));
    }
}
