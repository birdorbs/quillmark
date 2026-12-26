//! From the line form to the content model. [`from_lines`] is the v1
//! migration, the last step of every v1 decode: a line run joined by
//! hard breaks becomes one block, container runs become containers by id, and
//! anchor marks become anchors, every id minted deterministically; an anchor
//! id held twice keeps its first holder, and a block-only island sharing its
//! line takes a block of its own. Nothing lowers the model to the line form.

use crate::ids::{Minter, prefix};
use crate::lines::model::{self as line, Container as LineContainer, Line, LineKind};
use crate::model::{
    Anchor, Block, BlockKind, Codec, Container, ContainerKind, Content, HARD_BREAK, Island, Mark,
};
use std::collections::HashSet;

/// A line-form value as content, ids minted in reading order.
pub fn from_lines(rt: &line::Content) -> Content {
    let mut split;
    let rt = if line::inline_block_islands(&rt.text.chars().collect::<Vec<_>>(), &rt.islands)
        .next()
        .is_some()
    {
        split = rt.clone();
        split.split_block_islands();
        &split
    } else {
        rt
    };
    let mut text = String::with_capacity(rt.text.len());
    let mut lines = rt.lines.iter();
    let mut segs = rt.text.split('\n');
    let mut starts: Vec<&Line> = Vec::new();
    if let (Some(first), Some(seg)) = (lines.next(), segs.next()) {
        text.push_str(seg);
        starts.push(first);
    }
    for (l, seg) in lines.zip(segs) {
        if l.continues {
            text.push(HARD_BREAK);
        } else {
            text.push('\n');
            starts.push(l);
        }
        text.push_str(seg);
    }
    let mut blocks: Vec<Block> = Vec::with_capacity(starts.len());
    let mut containers: Vec<Container> = Vec::new();
    let mut minter = Minter::default();
    let mut open: Vec<Open> = Vec::new();
    let mut prev: Option<&[LineContainer]> = None;
    for (n, l) in starts.iter().enumerate() {
        let mut path = Vec::new();
        let mut opened = false;
        for (d, here) in l.containers.iter().enumerate() {
            let before = prev.and_then(|p| p.get(d));
            let same_run = !opened
                && before.is_some_and(|b| b.same_run(here) && b.instance() == here.instance());
            if !same_run {
                open.truncate(d);
                opened = true;
                let open_here = match here {
                    LineContainer::ListItem {
                        ordered,
                        start,
                        checked,
                        ..
                    } => {
                        let list = minter.mint(prefix::LIST);
                        let item = minter.mint(prefix::ITEM);
                        containers.push(Container::new(
                            &list,
                            ContainerKind::List {
                                ordered: *ordered,
                                start: *start,
                            },
                        ));
                        containers.push(Container::new(
                            &item,
                            ContainerKind::Item { checked: *checked },
                        ));
                        Open::List { list, item }
                    }
                    LineContainer::Quote { .. } => {
                        let quote = minter.mint(prefix::QUOTE);
                        containers.push(Container::new(&quote, ContainerKind::Quote));
                        Open::Quote(quote)
                    }
                };
                open.push(open_here);
            } else if let (LineContainer::ListItem { checked, .. }, Some(b)) = (here, before)
                && b != here
            {
                open.truncate(d + 1);
                opened = true;
                let item = minter.mint(prefix::ITEM);
                containers.push(Container::new(
                    &item,
                    ContainerKind::Item { checked: *checked },
                ));
                if let Some(Open::List { item: held, .. }) = open.get_mut(d) {
                    *held = item;
                }
            }
            match &open[d] {
                Open::List { list, item } => {
                    path.push(list.clone());
                    path.push(item.clone());
                }
                Open::Quote(q) => path.push(q.clone()),
            }
        }
        open.truncate(l.containers.len());
        prev = Some(&l.containers);
        let kind = match &l.kind {
            LineKind::Para => BlockKind::Para,
            LineKind::Heading { level } => BlockKind::heading(*level),
            LineKind::Code { lang } => BlockKind::Code {
                lang: lang.clone().filter(|l| !l.is_empty()),
            },
            LineKind::Rule => BlockKind::Rule,
        };
        blocks.push(Block::new(format!("{}{n}", prefix::BLOCK), kind).with_path(path));
    }
    let mut marks = Vec::new();
    let mut anchors = Vec::new();
    for m in &rt.marks {
        match &m.kind {
            line::MarkKind::Anchor { id } => anchors.push(Anchor::new(id.clone(), m.start, m.end)),
            kind => {
                if let Some(kind) = kind.to_model() {
                    marks.push(Mark::new(m.start, m.end, kind));
                }
            }
        }
    }
    let mut island_ids = Minter::default();
    let islands = rt
        .islands
        .iter()
        .map(|i| {
            let id = island_ids.keep_or_mint(&i.id, prefix::ISLAND);
            let (props, slots) =
                crate::table::from_line_props(&i.island_type, &i.props, &mut Minter::default());
            Island {
                id,
                island_type: i.island_type.clone(),
                props: object(props),
                slots,
            }
        })
        .collect();
    let mut out = Content {
        text,
        blocks,
        containers,
        marks,
        anchors,
        islands,
        codec: Codec::Rich,
    };
    keep_first_holder(&mut out, &mut HashSet::new());
    out.settle_heading_levels();
    out.normalize();
    out
}

/// The line form lets two anchors hold one id; the model keeps the first, in
/// the order its validation reads them.
fn keep_first_holder(content: &mut Content, seen: &mut HashSet<String>) {
    content.anchors.retain(|a| seen.insert(a.id.clone()));
    for island in &mut content.islands {
        for slot in island.slots.values_mut() {
            keep_first_holder(slot, seen);
        }
    }
}

enum Open {
    List { list: String, item: String },
    Quote(String),
}

fn object(v: serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(_) => v,
        _ => serde_json::Value::Object(Default::default()),
    }
}
