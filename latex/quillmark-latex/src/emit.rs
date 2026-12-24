//! A content value as LaTeX.
//!
//! Every character a writer typed goes through [`escape`](crate::escape) or
//! [`math`](crate::math), so no document text is read as a command. Structure
//! is written as the commands `quillmark.sty` defines, which a plate may
//! redefine.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use quillmark_content::attrs::{RefForm, Reference, image_width, math_label};
use quillmark_content::model::{
    Content, HARD_BREAK, IMAGE_SRC, ISLAND_SLOT, Island, IslandType, MarkKind, NOTE_SLOT,
};
use quillmark_content::table::Layout;
use quillmark_content::view::{self, Level, LineKind, View};

use crate::{escape, math};

/// What the document around a field supplies to it.
#[derive(Default)]
pub(crate) struct Draw {
    /// Each drawable attachment's file in the job.
    pub images: BTreeMap<String, String>,
    /// Every label the document defines, by the command a reference to it
    /// prints with.
    pub labels: BTreeMap<String, &'static str>,
    /// The labels already placed: the first to claim one keeps it.
    placed: RefCell<BTreeSet<String>>,
    /// What this build prints as source or without its formatting.
    pub refused: RefCell<Refused>,
}

/// What one field holds that the page shows otherwise than it was written.
#[derive(Default)]
pub(crate) struct Refused {
    pub equations: Vec<String>,
    pub fonts: BTreeSet<String>,
}

impl Draw {
    /// Collect the labels `content` defines.
    pub(crate) fn index(&mut self, content: &Content) {
        for line in &View::of(content).lines {
            if let LineKind::Heading { label: Some(l), .. } = &line.kind {
                self.labels.entry(l.clone()).or_insert("nameref");
            }
            for level in &line.containers {
                if let Level::Figure { attrs, .. } = level
                    && let Some(l) = &attrs.label
                {
                    self.labels.entry(l.clone()).or_insert("ref");
                }
            }
        }
        for island in &content.islands {
            if let Some(l) = math_label(&island.props) {
                self.labels.entry(l.to_string()).or_insert("eqref");
            }
        }
    }

    fn label(&self, label: Option<&str>) -> String {
        match label {
            Some(l) if self.placed.borrow_mut().insert(l.to_string()) => {
                format!("\\label{{qm:{l}}}")
            }
            _ => String::new(),
        }
    }
}

/// `content` as LaTeX: blocks, each ending its paragraph, or where `inline`
/// its lines, with nothing after the last.
pub(crate) fn content(content: &Content, inline: bool, draw: &Draw) -> String {
    let view = View::of(content);
    let mut e = Emit::new(&view, draw);
    if inline {
        for i in 0..view.lines.len() {
            if i > 0 {
                e.out.push_str("\\newline{}");
            }
            e.inline(i, Place::Line);
        }
        return e.out;
    }
    e.blocks(0..view.lines.len(), 0);
    e.out
}

/// Where a run of text stands, which decides what may stand in it.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// A paragraph of the page.
    Page,
    /// A line, a heading, a caption, a note or a cell: a display equation is
    /// set inline.
    Line,
}

struct Emit<'a> {
    view: &'a View<'a>,
    draw: &'a Draw,
    chars: Vec<char>,
    lines: Vec<(usize, usize)>,
    out: String,
}

impl<'a> Emit<'a> {
    fn new(view: &'a View<'a>, draw: &'a Draw) -> Self {
        Emit {
            view,
            draw,
            chars: view.text.chars().collect(),
            lines: view::line_segments(view)
                .iter()
                .map(|s| (s.start, s.end))
                .collect(),
            out: String::new(),
        }
    }

    fn blocks(&mut self, range: Range<usize>, depth: usize) {
        let mut i = range.start;
        while i < range.end {
            let lines = &self.view.lines;
            if lines[i].containers.len() > depth {
                let (level, run) = view::run(lines, i..range.end, depth);
                i = run.end;
                match level {
                    Level::ListItem { ordered, start, .. } => {
                        self.list(run, depth, *ordered, *start)
                    }
                    Level::Quote { .. } => {
                        self.out.push_str("\\begin{quote}\n");
                        self.blocks(run, depth + 1);
                        self.out.push_str("\\end{quote}\n\n");
                    }
                    Level::Figure { attrs, .. } => {
                        self.figure(run, depth + 1, attrs.label.as_deref())
                    }
                }
                continue;
            }
            let part = view::segment(lines, i..range.end, depth);
            i = part.end;
            self.block(part);
        }
    }

    fn list(&mut self, range: Range<usize>, depth: usize, ordered: bool, start: u64) {
        let name = if ordered { "qmenumerate" } else { "qmitemize" };
        self.out.push_str(&format!("\\begin{{{name}}}"));
        if ordered && start != 1 {
            // TeX's integers end here.
            self.out.push_str(&format!(
                "[start={}]",
                start.min(i32::MAX as u64 - 1_000_000)
            ));
        }
        self.out.push('\n');
        let mut at = range.start;
        while at < range.end {
            let (level, item) = view::item(&self.view.lines, at..range.end, depth);
            at = item.end;
            self.out.push_str(match level {
                Level::ListItem {
                    checked: Some(true),
                    ..
                } => "\\item[\\qmtaskdone]",
                Level::ListItem {
                    checked: Some(false),
                    ..
                } => "\\item[\\qmtaskopen]",
                _ => "\\item",
            });
            // Keeps a `[` of the text from reading as the item's label.
            self.out.push_str("{} ");
            self.blocks(item, depth + 1);
        }
        self.out.push_str(&format!("\\end{{{name}}}\n\n"));
    }

    fn figure(&mut self, range: Range<usize>, depth: usize, label: Option<&str>) {
        let label = self.draw.label(label);
        let mut kind = "figure";
        let mut caption = None;
        self.out.push_str("\\begin{qmfigure}\n");
        let mut i = range.start;
        while i < range.end {
            let part = view::segment(&self.view.lines, i..range.end, depth);
            i = part.end;
            if self.view.lines[part.start].kind == LineKind::Caption {
                caption = Some(part.start);
                continue;
            }
            if self.lone(part.start) == Some(&IslandType::Table) {
                kind = "table";
            }
            self.block(part);
        }
        if let Some(line) = caption {
            self.out.push_str(&format!("\\captionof{{{kind}}}{{"));
            self.inline(line, Place::Line);
            self.out.push_str(&format!("}}{label}\n"));
        }
        self.out.push_str("\\end{qmfigure}\n\n");
    }

    fn lone(&self, line: usize) -> Option<&'a IslandType> {
        let (lo, hi) = self.lines[line];
        (hi == lo + 1).then(|| self.island(lo).map(|i| &i.island_type))?
    }

    fn block(&mut self, part: Range<usize>) {
        match &self.view.lines[part.start].kind {
            LineKind::Rule => self.out.push_str("\\qmrule\n\n"),
            LineKind::Code { .. } => {
                self.out.push_str("\\begin{qmcode}%\n");
                for (n, i) in part.enumerate() {
                    if n > 0 {
                        self.out.push_str("\\newline{}%\n");
                    }
                    let (lo, hi) = self.lines[i];
                    let line: String = self.chars[lo..hi].iter().collect();
                    // TeX drops the spaces a line opens with unless a box is
                    // before them.
                    self.out.push_str("\\strut{}");
                    escape::code(&mut self.out, &line);
                }
                self.out.push_str("\n\\end{qmcode}\n\n");
            }
            LineKind::Heading { level, label, .. } => {
                self.out.push_str(&format!("\\qmheading{{{level}}}{{"));
                self.inline(part.start, Place::Line);
                let label = self.draw.label(label.as_deref());
                self.out.push_str(&format!("}}{label}\n\n"));
            }
            LineKind::Para | LineKind::Caption => {
                let (lo, _) = self.lines[part.start];
                let (_, hi) = self.lines[part.end - 1];
                if self.chars[lo..hi].iter().all(|c| c.is_whitespace()) {
                    return;
                }
                self.out.push_str("\\leavevmode{}");
                for (n, i) in part.enumerate() {
                    if n > 0 {
                        self.out.push_str("\\newline{}");
                    }
                    self.inline(i, Place::Page);
                }
                self.out.push_str("\\par\n\n");
            }
        }
    }

    /// Line `i`'s text. Each stretch between two mark edges is wrapped whole,
    /// so marks that overlap still close in order.
    fn inline(&mut self, i: usize, place: Place) {
        let (lo, hi) = self.lines[i];
        let mut edges: BTreeSet<usize> = [lo, hi].into();
        for m in self
            .view
            .marks
            .iter()
            .filter(|m| m.start < hi && m.end > lo)
        {
            edges.extend([m.start.max(lo), m.end.min(hi)]);
        }
        for p in lo..hi {
            if self.chars[p] == ISLAND_SLOT {
                edges.extend([p, p + 1]);
            }
        }
        let edges: Vec<usize> = edges.into_iter().collect();
        for w in edges.windows(2) {
            self.run(w[0], w[1], lo, place);
        }
    }

    fn run(&mut self, from: usize, to: usize, line: usize, place: Place) {
        let mut wraps: Vec<(u8, String)> = Vec::new();
        let mut code = false;
        for m in &self.view.marks {
            if m.start > from || m.end < to {
                continue;
            }
            wraps.push(match &m.kind {
                MarkKind::Link { url } => match escape::url(url) {
                    Some(url) => (0, format!("\\href{{{url}}}{{")),
                    None => continue,
                },
                MarkKind::Superscript => (1, "\\textsuperscript{".to_string()),
                MarkKind::Subscript => (1, "\\textsubscript{".to_string()),
                MarkKind::Strong => (2, "\\textbf{".to_string()),
                MarkKind::Emph => (3, "\\emph{".to_string()),
                MarkKind::Code => {
                    code = true;
                    (4, "\\texttt{".to_string())
                }
                MarkKind::Underline => (5, "\\uline{".to_string()),
                MarkKind::Strike => (6, "\\sout{".to_string()),
                MarkKind::FontFamily { name } => {
                    self.draw.refused.borrow_mut().fonts.insert(name.clone());
                    continue;
                }
                MarkKind::Ext { .. } => continue,
            });
        }
        wraps.sort();
        for (_, open) in &wraps {
            self.out.push_str(open);
        }
        if to == from + 1 && self.chars[from] == ISLAND_SLOT {
            self.draw_island(from, place);
        } else {
            let text: String = self.chars[from..to].iter().collect();
            if code {
                escape::code(&mut self.out, &text);
            } else {
                let before = (from > line).then(|| self.chars[from - 1]);
                escape::text(&mut self.out, &text, before);
            }
        }
        self.out.extend(std::iter::repeat_n('}', wraps.len()));
    }

    fn island(&self, pos: usize) -> Option<&'a Island> {
        let nth = self.chars[..pos]
            .iter()
            .filter(|&&c| c == ISLAND_SLOT)
            .count();
        self.view.islands.get(nth)
    }

    fn draw_island(&mut self, pos: usize, place: Place) {
        let Some(isl) = self.island(pos) else {
            return;
        };
        match &isl.island_type {
            IslandType::Math => {
                let markup = self.equation(isl, place);
                self.out.push_str(&markup);
            }
            IslandType::Image => self.image(isl, pos, place),
            IslandType::Footnote => {
                let mut note = String::new();
                if let Some(slot) = isl.slots.get(NOTE_SLOT) {
                    note = self.slot(slot);
                }
                self.out.push_str(&format!("\\footnote{{{note}}}"));
            }
            IslandType::Table => {
                if let Some(layout) = Layout::of(isl) {
                    self.table(isl, &layout);
                }
            }
            IslandType::Ref => {
                let markup = self.reference(isl);
                self.out.push_str(&markup);
            }
            IslandType::Ext(_) => {}
        }
    }

    /// A cell's or a note's text, its lines parted by breaks.
    fn slot(&self, slot: &Content) -> String {
        let view = View::of(slot);
        let mut e = Emit::new(&view, self.draw);
        for i in 0..view.lines.len() {
            if i > 0 {
                e.out.push_str("\\newline{}");
            }
            e.inline(i, Place::Line);
        }
        e.out
    }

    fn equation(&self, isl: &Island, place: Place) -> String {
        let tex = isl.props.get("tex").and_then(|t| t.as_str()).unwrap_or("");
        let math = match math::checked(tex) {
            Ok(math) => math,
            Err(why) => {
                self.draw.refused.borrow_mut().equations.push(why);
                let mut source = String::from("\\texttt{");
                escape::code(&mut source, tex);
                source.push('}');
                return source;
            }
        };
        let display = isl.props.get("display") == Some(&true.into());
        match (display, place, math_label(&isl.props)) {
            (true, Place::Page, Some(l)) => {
                let label = self.draw.label(Some(l));
                format!("\\begin{{equation}}{label}{math}\\end{{equation}}")
            }
            (true, Place::Page, None) => format!("\\[{math}\\]"),
            (true, _, _) => format!("\\(\\displaystyle {math}\\)"),
            (false, _, _) => format!("\\({math}\\)"),
        }
    }

    fn image(&mut self, isl: &Island, pos: usize, place: Place) {
        let src = isl.props.get(IMAGE_SRC).and_then(|s| s.as_str());
        let Some(file) = src.and_then(|s| self.draw.images.get(s)) else {
            return;
        };
        let alone = place == Place::Page && self.lines.contains(&(pos, pos + 1));
        self.out.push_str(&match image_width(&isl.props) {
            Some(w) => {
                format!(
                    "\\includegraphics[width={}.{:02}\\linewidth]{{{file}}}",
                    w / 100,
                    w % 100
                )
            }
            None if alone => format!("\\qmimage{{{file}}}"),
            None => format!("\\includegraphics[height=1em]{{{file}}}"),
        });
    }

    fn reference(&self, isl: &Island) -> String {
        let Some(whole) = Reference::read(&isl.props) else {
            return String::new();
        };
        let mut out = String::new();
        let resolves = |key: &str| self.draw.labels.get(key);
        if whole.items.iter().all(|i| resolves(&i.key).is_none()) {
            let typed = match whole.stands_bare() || whole.form == Some(RefForm::Prose) {
                true => format!("@{}", whole.items[0].key),
                false => whole.spelled(str::to_string, str::to_string),
            };
            escape::text(&mut out, &typed, None);
            return out;
        }
        for (n, item) in whole.items.iter().enumerate() {
            if n > 0 {
                out.push_str(", ");
            }
            match resolves(&item.key) {
                Some(command) => out.push_str(&format!("\\{command}{{qm:{}}}", item.key)),
                None => escape::text(&mut out, &format!("[@{}]", item.key), None),
            }
            if let Some(suffix) = &item.suffix {
                out.push_str(", ");
                escape::text(&mut out, suffix, None);
            }
        }
        out
    }

    fn table(&mut self, isl: &Island, layout: &Layout) {
        let columns = layout.aligns.len();
        let shares = shares(isl, layout);
        let align = |a: Option<&str>| match a {
            Some("center") => ("c", "\\centering"),
            Some("right") => ("r", "\\raggedleft"),
            _ => ("l", "\\raggedright"),
        };
        // `n` columns from `c`, as the preamble of one.
        let spec = |c: usize, n: usize, a: Option<&str>| {
            let (letter, justify) = align(a);
            match &shares {
                None => letter.to_string(),
                Some(shares) => {
                    let share: f64 = shares[c..c + n].iter().sum();
                    format!(
                        ">{{{justify}\\arraybackslash}}p{{\\dimexpr {share:.4}\\linewidth-2\\tabcolsep\\relax}}"
                    )
                }
            }
        };
        let preamble: String = (0..columns).map(|c| spec(c, 1, layout.aligns[c])).collect();
        self.out.push_str(match layout.align {
            Some("center") => "{\\centering",
            Some("right") => "{\\raggedleft",
            _ => "{\\raggedright",
        });
        self.out
            .push_str(&format!("\\begin{{tabular}}{{{preamble}}}\\hline\n"));
        // The cell a covered one lies under, per column, and the rows it has
        // left to cover.
        let mut under = vec![0usize; columns];
        for (r, row) in layout.rows.iter().enumerate() {
            let mut first = true;
            let mut c = 0;
            while c < columns {
                if !std::mem::take(&mut first) {
                    self.out.push_str(" & ");
                }
                let cell = &row[c];
                let Some((wide, tall)) = cell.span else {
                    c += 1;
                    continue;
                };
                let mut text = match isl.slots.get(&cell.slot) {
                    Some(slot) => self.slot(slot),
                    None => String::new(),
                };
                if r < layout.head {
                    text = format!("\\qmtablehead{{{text}}}");
                }
                if tall > 1 {
                    let width = if shares.is_some() { "=" } else { "*" };
                    text = format!("\\multirow{{{tall}}}{{{width}}}{{{text}}}");
                    under[c..c + wide].fill(tall);
                }
                let own = cell.align.or(layout.aligns[c]);
                if wide > 1 || cell.align.is_some() {
                    text = format!(
                        "\\multicolumn{{{wide}}}{{{}}}{{{text}}}",
                        spec(c, wide, own)
                    );
                }
                // Keeps a `[` of the text from reading as the row's skip.
                if !text.starts_with("\\multicolumn") {
                    self.out.push_str("{}");
                }
                self.out.push_str(&text);
                c += wide;
            }
            self.out.push_str(" \\\\");
            for u in &mut under {
                *u = u.saturating_sub(1);
            }
            // A rule under the header, clear of a cell that spans past it.
            if r + 1 == layout.head && r + 1 < layout.rows.len() && under.iter().all(|&u| u == 0) {
                self.out.push_str("\\hline");
            }
            self.out.push('\n');
        }
        self.out.push_str("\\hline\\end{tabular}\\par}");
    }
}

/// Each column's share of the line, or `None` for a table whose columns fit
/// their text on one.
fn shares(isl: &Island, layout: &Layout) -> Option<Vec<f64>> {
    const LINE: usize = 80;
    let columns = layout.aligns.len();
    let mut widest = vec![1usize; columns];
    let mut breaks = false;
    for row in &layout.rows {
        for (c, cell) in row.iter().enumerate() {
            let Some(slot) = isl.slots.get(&cell.slot) else {
                continue;
            };
            breaks |= slot.text.contains(['\n', HARD_BREAK]);
            if cell.span.is_some_and(|(wide, _)| wide == 1) {
                widest[c] = widest[c].max(slot.text.chars().count());
            }
        }
    }
    let weights: Vec<f64> = match &layout.widths {
        Some(widths) => widths.iter().map(|w| w.unwrap_or(1) as f64).collect(),
        None if !breaks && widest.iter().sum::<usize>() + 4 * columns <= LINE => return None,
        None => widest
            .iter()
            .map(|&w| (w as f64).clamp(8.0, 60.0))
            .collect(),
    };
    let total: f64 = weights.iter().sum();
    Some(weights.iter().map(|w| w / total).collect())
}
