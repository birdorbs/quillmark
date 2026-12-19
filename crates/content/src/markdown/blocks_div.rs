//! A quill-declared block in markdown: a `::: kind` line opens one, a tight
//! `~~~` fence first inside holds its scalar fields, and a bare `:::` closes
//! it. The import reads it as a quote opened by a sentinel paragraph and
//! retypes that quote; nothing inside a code fence opens one.

use crate::model::{Content, ContainerKind};
use serde_json::{Map, Value};

const SENTINEL: &str = "QMDIVSENTINEL";

pub(crate) struct Opened {
    pub kind: String,
    pub fields: Map<String, Value>,
}

fn opener(line: &str) -> Option<String> {
    let rest = line.strip_prefix("::: ")?.trim();
    crate::model::is_label(rest).then(|| rest.to_string())
}

/// `markdown` with each block spelled as a quote, and each block's kind and
/// fields in order.
pub(crate) fn lower(markdown: &str) -> (String, Vec<Opened>) {
    if !markdown.contains(":::") {
        return (markdown.to_string(), Vec::new());
    }
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut opened = Vec::new();
    let mut fence: Option<String> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if let Some(f) = &fence {
            if t.starts_with(f.as_str()) {
                fence = None;
            }
            out.push(line.to_string());
            i += 1;
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(t[..3].to_string());
            out.push(line.to_string());
            i += 1;
            continue;
        }
        let Some(kind) = opener(line) else {
            out.push(line.to_string());
            i += 1;
            continue;
        };
        i += 1;
        let mut fields = Map::new();
        if lines.get(i).is_some_and(|l| l.trim_end() == "~~~") {
            i += 1;
            while i < lines.len() && lines[i].trim_end() != "~~~" {
                if let Some((k, v)) = lines[i].split_once(':') {
                    fields.insert(k.trim().to_string(), Value::String(v.trim().to_string()));
                }
                i += 1;
            }
            i += 1;
        }
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push(format!("> {SENTINEL}{}", opened.len()));
        out.push(">".to_string());
        opened.push(Opened { kind, fields });
        let mut inner_fence: Option<String> = None;
        while i < lines.len() {
            let l = lines[i];
            let lt = l.trim_start();
            if inner_fence.is_none() && l.trim_end() == ":::" {
                i += 1;
                break;
            }
            if let Some(f) = &inner_fence {
                if lt.starts_with(f.as_str()) {
                    inner_fence = None;
                }
            } else if lt.starts_with("```") || lt.starts_with("~~~") {
                inner_fence = Some(lt[..3].to_string());
            }
            out.push(if l.is_empty() { ">".to_string() } else { format!("> {l}") });
            i += 1;
        }
        out.push(String::new());
    }
    (out.join("\n"), opened)
}

/// Retype each quote a sentinel opens as the block it stands for, the
/// sentinel paragraph cut.
pub(crate) fn raise(c: &mut Content, opened: &[Opened], pins: &mut [crate::carry::Pin]) {
    if opened.is_empty() {
        return;
    }
    loop {
        let ranges = c.block_ranges();
        let chars: Vec<char> = c.text.chars().collect();
        let found = c.blocks.iter().enumerate().find_map(|(k, b)| {
            let (s, e) = ranges[k];
            let text: String = chars[s..e].iter().collect();
            let n: usize = text.strip_prefix(SENTINEL)?.parse().ok()?;
            Some((k, n, s, e, b.path.first()?.clone()))
        });
        let Some((k, n, s, e, quote)) = found else { break };
        if let Some(container) = c.containers.iter_mut().find(|x| x.id == quote) {
            container.kind = ContainerKind::Block {
                kind: opened[n].kind.clone(),
                fields: opened[n].fields.clone(),
            };
        }
        let more = c.blocks.get(k + 1).is_some_and(|b| b.path.first() == Some(&quote));
        let mut text: String = chars[..s].iter().collect();
        if more {
            text.extend(&chars[e + 1..]);
            c.blocks.remove(k);
        } else {
            text.extend(&chars[e..]);
        }
        let cut = if more { e + 1 - s } else { e - s };
        for m in &mut c.marks {
            if m.start >= e {
                m.start -= cut;
                m.end -= cut;
            }
        }
        for pin in pins.iter_mut() {
            if pin.at >= s + cut {
                pin.at -= cut;
            } else if pin.at > s {
                pin.at = s;
            }
        }
        c.text = text;
    }
    for (n, block) in c.blocks.iter_mut().enumerate() {
        block.id = format!("{}{n}", crate::ids::prefix::BLOCK);
    }
    c.normalize();
}
