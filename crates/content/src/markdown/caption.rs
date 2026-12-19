//! A figure's caption and label, read off the paragraph under it: an image
//! alone in its paragraph, or a table, followed by a paragraph opening `: `.
//! A trailing `{#name}` on that paragraph is the island's label.

use crate::model::{
    Block, BlockKind, CAPTION_SLOT, Codec, Content, ISLAND_SLOT, IslandType, Mark, is_label,
};
use serde_json::Value;

/// Split a trailing ` {#name}` off `s`: the rest and the name.
pub(crate) fn split_label(s: &str) -> (&str, Option<&str>) {
    let t = s.trim_end();
    if let Some(open) = t.rfind("{#")
        && t.ends_with('}')
    {
        let name = &t[open + 2..t.len() - 1];
        if is_label(name) {
            return (t[..open].trim_end(), Some(name));
        }
    }
    (s, None)
}

/// Move each caption paragraph into the island above it.
pub(crate) fn attach(c: &mut Content, pins: &mut [crate::carry::Pin]) {
    let mut b = 0;
    while b + 1 < c.blocks.len() {
        let ranges = c.block_ranges();
        let chars: Vec<char> = c.text.chars().collect();
        let (s0, e0) = ranges[b];
        let (s1, e1) = ranges[b + 1];
        let fig = &c.blocks[b];
        let cap = &c.blocks[b + 1];
        let alone = e0 == s0 + 1 && chars[s0] == ISLAND_SLOT;
        let opens = chars[s1..e1].starts_with(&[':', ' ']);
        if !(alone
            && opens
            && fig.kind == BlockKind::Para
            && cap.kind == BlockKind::Para
            && fig.path == cap.path)
        {
            b += 1;
            continue;
        }
        let slot_index = chars[..s0].iter().filter(|&&ch| ch == ISLAND_SLOT).count();
        if !matches!(
            c.islands[slot_index].island_type,
            IslandType::Image | IslandType::Table
        ) || crate::model::caption_slot(&c.islands[slot_index].props).is_some()
        {
            b += 1;
            continue;
        }
        let body: String = chars[s1 + 2..e1].iter().collect();
        let (kept, label) = split_label(&body);
        let kept_len = kept.chars().count();
        let (cs, ce) = (s1 + 2, s1 + 2 + kept_len);
        let caption_text: String = chars[cs..ce].iter().collect();
        let before = chars[..s1].iter().filter(|&&ch| ch == ISLAND_SLOT).count();
        let inner = caption_text.chars().filter(|&ch| ch == ISLAND_SLOT).count();
        if !c.islands[before..before + inner]
            .iter()
            .all(crate::model::Island::is_inline_atom)
        {
            b += 1;
            continue;
        }
        let moved: Vec<_> = c.islands.drain(before..before + inner).collect();
        let marks: Vec<Mark> = c
            .marks
            .iter()
            .filter(|m| m.start < ce && m.end > cs)
            .map(|m| Mark::new(m.start.max(cs) - cs, m.end.min(ce) - cs, m.kind.clone()))
            .filter(|m| m.start < m.end)
            .collect();
        let mut caption = Content {
            text: caption_text,
            blocks: vec![Block::new("b0", BlockKind::Para)],
            containers: Vec::new(),
            marks,
            anchors: Vec::new(),
            islands: moved,
            codec: Codec::Rich,
        };
        caption.normalize();
        let island = &mut c.islands[slot_index];
        if let Some(props) = island.props.as_object_mut() {
            if !caption.text.is_empty() {
                props.insert("caption".into(), Value::String(CAPTION_SLOT.to_string()));
                island.slots.insert(CAPTION_SLOT.to_string(), caption);
            }
            if let Some(name) = label {
                props.insert("label".into(), Value::String(name.to_string()));
            }
        }
        // Cut the caption block and the `\n` opening it: [e0, e1).
        let cut = e1 - e0;
        let mut text: String = chars[..e0].iter().collect();
        text.extend(&chars[e1..]);
        c.text = text;
        c.marks.retain(|m| m.end <= e0 || m.start >= e1);
        for m in &mut c.marks {
            if m.start >= e1 {
                m.start -= cut;
                m.end -= cut;
            }
        }
        for pin in pins.iter_mut() {
            if pin.at >= e1 {
                pin.at -= cut;
            } else if pin.at > e0 {
                pin.at = e0;
            }
        }
        c.blocks.remove(b + 1);
        for (n, block) in c.blocks.iter_mut().enumerate() {
            block.id = format!("{}{n}", crate::ids::prefix::BLOCK);
        }
        b += 1;
    }
    c.normalize();
}
