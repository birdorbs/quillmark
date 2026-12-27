use crate::layout::{Child, HintLevel, ItemKind, Marker, NodeId, NodeKind, NumberFormat};
use crate::model::{
    AbstractNum, Align, FirstLine, Indent, Level, LevelSuffix, Num, NumFormat, NumRef, ParProps,
    RunProps, Style, TabKind, TabLeader, TabStop,
};

use super::space::Entry;
use super::{Ctx, Lower, tw};

/// A numbering scheme a `list` hint names: its levels and its first `w:num`.
pub(super) struct Scheme {
    pub(super) name: String,
    /// The stem of its level styles' ids.
    pub(super) style: String,
    pub(super) abstract_id: u32,
    pub(super) levels: Vec<HintLevel>,
    /// The levels whose label's face is one printed at them.
    pub(super) faced: [bool; 9],
}

/// The first paragraph of a nested list that opens its parent item: it
/// carries the parent item's number and prints its own label as text.
pub(super) struct Opening {
    pub(super) numbering: NumRef,
    pub(super) label: String,
    pub(super) indent: Indent,
    pub(super) tabs: Vec<TabStop>,
}

/// A paragraph indent whose first line starts `at` from the column's edge.
pub(super) fn first_line(at: f64) -> Indent {
    Indent {
        left: Some(0),
        right: None,
        first: Some(if at >= 0.0 {
            FirstLine::Indent(tw(at))
        } else {
            FirstLine::Hanging(tw(-at))
        }),
    }
}

pub(super) fn num_format(f: NumberFormat) -> NumFormat {
    match f {
        NumberFormat::Decimal => NumFormat::Decimal,
        NumberFormat::LowerLetter => NumFormat::LowerLetter,
        NumberFormat::UpperLetter => NumFormat::UpperLetter,
        NumberFormat::LowerRoman => NumFormat::LowerRoman,
        NumberFormat::UpperRoman => NumFormat::UpperRoman,
    }
}

/// A list level's format, `lvlText` and start from the list's marker.
pub(super) fn level_of(marker: &Marker, level: u8, path: &[u64]) -> (NumFormat, String, u32) {
    match marker {
        Marker::Bullet(glyph) => (NumFormat::Bullet, glyph.clone(), 1),
        Marker::Numbered {
            counters,
            suffix,
            start,
        } => {
            let outer = counters.len() - 1;
            let values = &path[path.len().saturating_sub(outer)..];
            let mut text = String::new();
            for (i, (prefix, f)) in counters.iter().enumerate() {
                text.push_str(prefix);
                if i == outer {
                    text.push_str(&format!("%{}", level + 1));
                } else {
                    let v = values.get(i).copied().unwrap_or(1);
                    text.push_str(
                        &super::sections::word_number(v, num_format(*f))
                            .unwrap_or_else(|| v.to_string()),
                    );
                }
            }
            text.push_str(suffix);
            let format = counters
                .last()
                .map_or(NumFormat::Decimal, |c| num_format(c.1));
            (format, text, (*start).clamp(0, u32::MAX as u64) as u32)
        }
        Marker::Printed => (NumFormat::None, String::new(), 1),
    }
}

impl<'a> Lower<'a> {
    /// The `w:num` for one instance of the scheme a `list` hint names: the
    /// scheme's own on its first instance, else a new one restarting at 1.
    pub(super) fn scheme(&mut self, name: &str, levels: &[HintLevel]) -> (usize, u32, bool) {
        let num = self.numbering.nums.len() as u32 + 1;
        if let Some(i) = self.schemes.iter().position(|s| s.name == name) {
            let abstract_id = self.schemes[i].abstract_id;
            self.numbering.nums.push(Num {
                id: num,
                abstract_id,
                starts: vec![(0, 1)],
            });
            return (i, num, false);
        }
        let abstract_id = self.numbering.abstracts.len() as u32;
        let levels: Vec<HintLevel> = (0..9)
            .map(|i| {
                levels
                    .get(i)
                    .or(levels.last())
                    .cloned()
                    .unwrap_or(HintLevel {
                        format: NumberFormat::Decimal,
                        prefix: String::new(),
                        suffix: ".".into(),
                        underline: false,
                        visible: true,
                        indent: None,
                    })
            })
            .collect();
        let (id, display) = self.style_names.scheme(name);
        let mut word = Vec::new();
        for (i, l) in levels.iter().enumerate() {
            let indent = first_line(l.indent.unwrap_or(0.0));
            let style = format!("{id}{}", i + 1);
            word.push(Level {
                start: 1,
                format: if l.visible {
                    num_format(l.format)
                } else {
                    NumFormat::None
                },
                style: Some(style.clone()),
                suffix: LevelSuffix::Nothing,
                text: if l.visible {
                    format!("{}%{}{}", l.prefix, i + 1, l.suffix)
                } else {
                    String::new()
                },
                align: Align::Start,
                indent: indent.clone(),
                tabs: Vec::new(),
                // Word underlines a level's whole text, the spaces its
                // suffix ends with among it, or its words alone.
                run: RunProps {
                    underline: l.underline.then_some(crate::model::Underline::Words),
                    ..RunProps::default()
                },
            });
            self.extra_styles.push(Style {
                based_on: Some("Normal".into()),
                quick: i < 4,
                par: ParProps {
                    numbering: Some(NumRef {
                        level: i as u8,
                        num,
                    }),
                    indent: Some(indent),
                    ..ParProps::default()
                },
                ..Style::paragraph(style, format!("{display} {}", i + 1), false)
            });
        }
        self.numbering.abstracts.push(AbstractNum {
            id: abstract_id,
            nsid: format!("{:08X}", 0x5153_0000 + abstract_id),
            levels: word,
        });
        self.numbering.nums.push(Num {
            id: num,
            abstract_id,
            starts: vec![(0, 1)],
        });
        self.schemes.push(Scheme {
            name: name.to_string(),
            style: id,
            abstract_id,
            levels,
            faced: [false; 9],
        });
        (self.schemes.len() - 1, num, true)
    }

    pub(super) fn list(&mut self, n: NodeId, ctx: &Ctx) -> Vec<Entry> {
        let level = ctx.list.map_or(0, |(_, l)| (l + 1).min(8));
        let (marker, label_end) = match self.kind(n) {
            NodeKind::List { marker, label_end } => (marker.clone(), *label_end),
            _ => (Marker::Printed, false),
        };
        let counted = !matches!(marker, Marker::Bullet(_));
        if marker == Marker::Printed {
            self.carry = None;
            let kids = self.doc.nodes[n].children.clone();
            let inner = Ctx {
                list: None,
                ..ctx.clone()
            };
            let mut out = Vec::new();
            self.enum_path.push(0);
            for c in &kids {
                out.extend(self.printed_child(c, &inner));
            }
            self.enum_path.pop();
            out.extend(self.flush_label(&inner));
            return out;
        }
        let (labels, bodies) = self.list_parts(n);
        let label_frame = labels
            .first()
            .and_then(|&l| self.doc.nodes[l].frames.first())
            .map(|f| f.1);
        let body_x = bodies
            .first()
            .and_then(|&b| self.doc.nodes[b].frames.first())
            .map(|f| f.1.x0);
        let (format, text, start) = level_of(&marker, level, &self.enum_path);
        let label_run = labels
            .first()
            .and_then(|&l| self.label_face(l))
            .unwrap_or_default();
        let left = body_x.map_or(18.0 * (level as f64 + 1.0), |x| x - ctx.left);
        let label_at = label_frame.map(|f| if label_end { f.x1 } else { f.x0 } - ctx.left);
        let outer_hanging = ctx.list.and_then(|(outer, _)| {
            let abs = self.abstract_of(outer);
            match self.numbering.abstracts[abs]
                .levels
                .get((level as usize).checked_sub(1)?)?
                .indent
                .first
            {
                Some(FirstLine::Hanging(h)) => Some(h as f64 / 20.0),
                _ => None,
            }
        });
        let hanging = match label_at {
            Some(l) => left - l,
            None => outer_hanging.unwrap_or(18.0).min(left),
        };
        let def = Level {
            start,
            format,
            style: None,
            suffix: LevelSuffix::Tab,
            text: text.clone(),
            align: if label_end { Align::End } else { Align::Start },
            indent: Indent {
                left: Some(tw(left)),
                right: None,
                first: Some(FirstLine::Hanging(tw(hanging.max(0.0)))),
            },
            tabs: vec![TabStop {
                kind: TabKind::Left,
                pos: tw(left),
                leader: TabLeader::None,
            }],
            run: label_run,
        };
        let mut levels: Vec<Level> = match ctx.list {
            Some((outer, _)) => {
                let abs = self.abstract_of(outer);
                self.numbering.abstracts[abs].levels.clone()
            }
            None => Vec::new(),
        };
        levels.truncate(level as usize);
        while levels.len() < level as usize {
            let i = levels.len() as u8;
            levels.push(Level {
                start: 1,
                format: NumFormat::Decimal,
                style: None,
                suffix: LevelSuffix::Tab,
                text: format!("%{}.", i + 1),
                align: Align::Start,
                indent: Indent {
                    left: Some(tw(18.0 * (i as f64 + 1.0))),
                    right: None,
                    first: Some(FirstLine::Hanging(tw(18.0))),
                },
                tabs: Vec::new(),
                run: RunProps::default(),
            });
        }
        levels.push(def);
        let abstract_id = match self.numbering.abstracts.iter().find(|a| a.levels == levels) {
            Some(a) => a.id,
            None => {
                let id = self.numbering.abstracts.len() as u32;
                self.numbering.abstracts.push(AbstractNum {
                    id,
                    nsid: format!("{:08X}", 0x5153_0000 + id),
                    levels,
                });
                id
            }
        };
        let carry = self.carry.take();
        let num = self.numbering.nums.len() as u32 + 1;
        self.numbering.nums.push(Num {
            id: num,
            abstract_id,
            starts: vec![(level, start + u32::from(carry.is_some() && counted))],
        });
        if let Some(outer) = carry {
            let outer_abs = self.abstract_of(outer.num);
            let o = &self.numbering.abstracts[outer_abs].levels[outer.level as usize];
            let o_left = o.indent.left.unwrap_or(0);
            let o_hang = match o.indent.first {
                Some(FirstLine::Hanging(h)) => h,
                _ => 0,
            };
            let own = match &marker {
                Marker::Bullet(g) => g.clone(),
                _ => text.replace(
                    &format!("%{}", level + 1),
                    &super::sections::word_number(start as u64, format)
                        .unwrap_or_else(|| start.to_string()),
                ),
            };
            let stop = |pos| TabStop {
                kind: TabKind::Left,
                pos,
                leader: TabLeader::None,
            };
            self.opening = Some(Opening {
                numbering: outer,
                label: own,
                indent: Indent {
                    left: Some(tw(left)),
                    right: None,
                    first: Some(FirstLine::Hanging(tw(left) - (o_left - o_hang))),
                },
                tabs: vec![stop(o_left), stop(tw(left))],
            });
        }
        let inner = Ctx {
            list: Some((num, level)),
            ..ctx.clone()
        };
        if counted {
            self.enum_path.push(start.saturating_sub(1) as u64);
        }
        let kids = self.doc.nodes[n].children.clone();
        let mut out = Vec::new();
        for c in &kids {
            out.extend(self.list_child(c, &inner, counted));
        }
        if counted {
            self.enum_path.pop();
        }
        self.opening = None;
        out
    }

    pub(super) fn abstract_of(&self, num: u32) -> usize {
        self.numbering
            .nums
            .iter()
            .find(|m| m.id == num)
            .map_or(0, |m| m.abstract_id as usize)
    }

    /// A printed label whose item had no body, as its own paragraph.
    fn flush_label(&mut self, ctx: &Ctx) -> Vec<Entry> {
        match self.label_prefix.take() {
            Some((_, node)) => {
                let mut lines = self.doc.nodes[node].lines.clone();
                if lines.is_empty() {
                    let page = self.doc.nodes[node].frames.first().map_or(0, |f| f.0);
                    let mut items: Vec<_> = self
                        .doc
                        .subtree(node)
                        .into_iter()
                        .flat_map(|m| self.doc.nodes[m].children.clone())
                        .filter_map(|c| match c {
                            Child::Item(r) => match &self.doc.item(r).kind {
                                ItemKind::Text(t) => Some((r, t.origin, t.width)),
                                _ => None,
                            },
                            Child::Node(_) => None,
                        })
                        .collect();
                    items.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
                    if let (Some(f), Some(l)) = (items.first(), items.last()) {
                        lines.push(crate::layout::Line {
                            page,
                            baseline: f.1[1],
                            x0: f.1[0],
                            x1: l.1[0] + l.2,
                            items: items.iter().map(|i| i.0).collect(),
                            end: crate::layout::LineEnd::Last,
                            rtl: false,
                        });
                    }
                }
                self.paragraph_of(node, lines, ctx)
            }
            None => Vec::new(),
        }
    }

    pub(super) fn list_child(&mut self, c: &Child, ctx: &Ctx, counted: bool) -> Vec<Entry> {
        let Child::Node(m) = c else {
            return self.child(c, ctx);
        };
        let m = *m;
        match self.kind(m) {
            NodeKind::ListBody if self.doc.nodes[m].lines.is_empty() => {
                let mut blocks = Vec::new();
                let kids = self.doc.nodes[m].children.clone();
                let mut numbered = false;
                for k in &kids {
                    let is_list = matches!(k, Child::Node(x) if matches!(self.kind(*x), NodeKind::List { .. }));
                    let inner = if numbered && !is_list {
                        Ctx {
                            list: None,
                            ..ctx.clone()
                        }
                    } else {
                        ctx.clone()
                    };
                    if is_list && !numbered {
                        self.carry = ctx.list.map(|(num, level)| NumRef { level, num });
                    }
                    let produced = self.child(k, &inner);
                    numbered |= produced.iter().any(|e| matches!(e, Entry::Par(..)));
                    blocks.extend(produced);
                }
                blocks
            }
            NodeKind::ListLabel => {
                if counted {
                    if let Some(top) = self.enum_path.last_mut() {
                        *top += 1;
                    }
                }
                self.node(m, ctx)
            }
            NodeKind::ListBody | NodeKind::List { .. } => self.node(m, ctx),
            _ => {
                let kids = self.doc.nodes[m].children.clone();
                if matches!(
                    self.kind(m),
                    NodeKind::Block { .. } | NodeKind::Align { .. }
                ) {
                    let mut out = Vec::new();
                    for k in &kids {
                        out.extend(self.list_child(k, ctx, counted));
                    }
                    out
                } else {
                    self.node(m, ctx)
                }
            }
        }
    }

    /// A child of a list whose numbers stay as printed: each label's text
    /// opens the paragraph of the body after it, with a tab between.
    pub(super) fn printed_child(&mut self, c: &Child, ctx: &Ctx) -> Vec<Entry> {
        let Child::Node(m) = c else {
            return self.child(c, ctx);
        };
        match self.kind(*m) {
            NodeKind::ListLabel => {
                let out = self.flush_label(ctx);
                self.consume_subtree(*m);
                let text = self.text_of(*m);
                self.label_prefix = Some((text.trim().to_string(), *m));
                if let Some(top) = self.enum_path.last_mut() {
                    *top += 1;
                }
                out
            }
            NodeKind::Block { .. } | NodeKind::Align { .. } => {
                let kids = self.doc.nodes[*m].children.clone();
                let mut out = Vec::new();
                for k in &kids {
                    out.extend(self.printed_child(k, ctx));
                }
                out
            }
            _ => self.child(c, ctx),
        }
    }

    /// The labels and bodies of `n`'s own items, not of a list nested in it.
    pub(super) fn list_parts(&self, n: NodeId) -> (Vec<NodeId>, Vec<NodeId>) {
        let mut labels = Vec::new();
        let mut bodies = Vec::new();
        let mut stack: Vec<NodeId> = vec![n];
        let mut order = Vec::new();
        while let Some(at) = stack.pop() {
            order.push(at);
            for c in self.doc.nodes[at].children.iter().rev() {
                if let Child::Node(m) = c {
                    match self.kind(*m) {
                        NodeKind::List { .. } => {}
                        NodeKind::ListLabel => labels.push(*m),
                        NodeKind::ListBody => bodies.push(*m),
                        _ => stack.push(*m),
                    }
                }
            }
        }
        labels.sort();
        bodies.sort();
        (labels, bodies)
    }

    /// The face a list's number is printed in, from the first text of its
    /// label `n`. A number in Word takes its paragraph's face, and in a
    /// reader that gives it another the label would be set in a face and
    /// size the document never used, so each level names its own.
    pub(super) fn label_face(&mut self, n: NodeId) -> Option<RunProps> {
        let text = self.doc.subtree(n).into_iter().find_map(|m| {
            self.doc.nodes[m].children.iter().find_map(|c| match c {
                Child::Item(r) => match &self.doc.item(*r).kind {
                    ItemKind::Text(t) => Some(t.clone()),
                    _ => None,
                },
                Child::Node(_) => None,
            })
        })?;
        let props = self.run_props(&text, &[]);
        Some(RunProps {
            font: props.font,
            bold: props.bold,
            italic: props.italic,
            color: props.color,
            size: props.size,
            ..RunProps::default()
        })
    }

    /// Gives level `l` of `scheme` the face of `label`, a number printed at
    /// it, and so each level no label has given one yet.
    pub(super) fn face_level(&mut self, scheme: usize, l: usize, label: NodeId) {
        if self.schemes[scheme].faced[l] {
            return;
        }
        let Some(face) = self.label_face(label) else {
            return;
        };
        let s = &mut self.schemes[scheme];
        s.faced[l] = true;
        let levels = &mut self.numbering.abstracts[s.abstract_id as usize].levels;
        for (i, level) in levels.iter_mut().enumerate() {
            if i == l || level.run.font.is_none() {
                level.run = RunProps {
                    underline: level.run.underline,
                    ..face.clone()
                };
            }
        }
    }

    /// Level `l`'s indent in `scheme`; a level with none takes `at`, the
    /// first label printed at it, for its level and style.
    pub(super) fn level_indent(&mut self, scheme: usize, l: usize, at: f64) -> f64 {
        let s = &mut self.schemes[scheme];
        if let Some(indent) = s.levels[l].indent {
            return indent;
        }
        s.levels[l].indent = Some(at);
        let style = format!("{}{}", s.style, l + 1);
        let abstract_id = s.abstract_id as usize;
        self.numbering.abstracts[abstract_id].levels[l].indent = first_line(at);
        if let Some(st) = self.extra_styles.iter_mut().find(|st| st.id == style) {
            st.par.indent = Some(first_line(at));
        }
        at
    }

    pub(super) fn text_of(&self, n: NodeId) -> String {
        self.doc
            .subtree(n)
            .into_iter()
            .flat_map(|m| self.doc.nodes[m].children.clone())
            .filter_map(|c| match c {
                Child::Item(r) => match &self.doc.item(r).kind {
                    ItemKind::Text(t) => Some(t.text.clone()),
                    _ => None,
                },
                Child::Node(_) => None,
            })
            .collect()
    }
}
