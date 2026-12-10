//! The rules of a [`Document`] its types do not hold: where a reference may
//! sit and what it may name.

use std::collections::HashSet;
use std::fmt;

use crate::model::{
    Block, Blocks, Border, Document, DrawingContent, Inline, Paragraph, Run, RunContent, Table,
};

/// One rule a [`Document`] breaks, which [`write_docx`](crate::write_docx)
/// would write as a part Word repairs or refuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// A picture, footnote, header or footer index names nothing.
    Dangling {
        what: &'static str,
        index: usize,
    },
    /// A footnote reference in a header, footer, footnote or text box.
    FootnoteRefOutsideBody,
    TextBoxInTextBox,
    /// A numbering level past Word's ninth.
    NumberingLevel(u8),
    /// A paragraph numbered by an instance the numbering does not define,
    /// or an instance of an abstract it does not define.
    UndefinedNumbering(u32),
    /// An `nsid` that is not eight hex digits.
    Nsid(String),
    TableWithoutRows,
    RowWithoutCells,
    /// Two bookmarks start under one id.
    BookmarkId(u32),
    /// A border thinner than a quarter point or thicker than twelve.
    BorderSize(u32),
    /// A paragraph border more than 31 points from its text.
    FrameSpace(u32),
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Violation::Dangling { what, index } => write!(f, "no {what} {index}"),
            Violation::FootnoteRefOutsideBody => {
                write!(f, "a footnote reference outside the body")
            }
            Violation::TextBoxInTextBox => write!(f, "a text box inside a text box"),
            Violation::NumberingLevel(l) => write!(f, "numbering level {l} is past 8"),
            Violation::UndefinedNumbering(n) => write!(f, "numbering {n} is not defined"),
            Violation::Nsid(s) => write!(f, "nsid {s:?} is not eight hex digits"),
            Violation::TableWithoutRows => write!(f, "a table has no rows"),
            Violation::RowWithoutCells => write!(f, "a table row has no cells"),
            Violation::BookmarkId(id) => write!(f, "two bookmarks have id {id}"),
            Violation::BorderSize(s) => write!(f, "a border of {s} eighths of a point"),
            Violation::FrameSpace(s) => write!(f, "a paragraph border {s} points out"),
        }
    }
}

#[derive(Clone, Copy)]
struct Scope {
    body: bool,
    text_box: bool,
}

struct Check<'a> {
    doc: &'a Document,
    bookmarks: HashSet<u32>,
    found: Vec<Violation>,
}

impl Document {
    /// Every [`Violation`] in the document, or `Ok` when it has none.
    pub fn validate(&self) -> Result<(), Vec<Violation>> {
        let mut check = Check {
            doc: self,
            bookmarks: HashSet::new(),
            found: Vec::new(),
        };
        let body = Scope {
            body: true,
            text_box: false,
        };
        let outside = Scope {
            body: false,
            text_box: false,
        };
        for s in &self.sections {
            check.blocks(&s.body, body);
            for (what, refs, len) in [
                ("header", s.props.header, self.headers.len()),
                ("footer", s.props.footer, self.footers.len()),
            ] {
                for index in [refs.default, refs.first, refs.even].into_iter().flatten() {
                    if index >= len {
                        check.found.push(Violation::Dangling { what, index });
                    }
                }
            }
        }
        for b in self.headers.iter().chain(&self.footers) {
            check.blocks(b, outside);
        }
        for n in &self.footnotes {
            check.blocks(&n.body, outside);
        }
        for a in &self.numbering.abstracts {
            if a.nsid.len() != 8 || !a.nsid.chars().all(|c| c.is_ascii_hexdigit()) {
                check.found.push(Violation::Nsid(a.nsid.clone()));
            }
        }
        for n in &self.numbering.nums {
            if !self
                .numbering
                .abstracts
                .iter()
                .any(|a| a.id == n.abstract_id)
            {
                check.found.push(Violation::UndefinedNumbering(n.id));
            }
        }
        if check.found.is_empty() {
            Ok(())
        } else {
            Err(check.found)
        }
    }
}

impl Check<'_> {
    fn blocks(&mut self, blocks: &Blocks, scope: Scope) {
        for b in &blocks.blocks {
            match b {
                Block::Paragraph(p) => self.paragraph(p, scope),
                Block::Table(t) => self.table(t, scope),
                Block::Toc(toc) => {
                    for p in &toc.entries {
                        self.paragraph(p, scope);
                    }
                }
            }
        }
        self.paragraph(&blocks.last, scope);
    }

    fn table(&mut self, t: &Table, scope: Scope) {
        if t.rows.is_empty() {
            self.found.push(Violation::TableWithoutRows);
        }
        for row in &t.rows {
            if row.cells.is_empty() {
                self.found.push(Violation::RowWithoutCells);
            }
            for cell in &row.cells {
                self.blocks(&cell.body, scope);
            }
        }
    }

    fn border(&mut self, b: Option<&Border>) {
        if let Some(b) = b.filter(|b| !(2..=96).contains(&b.size)) {
            self.found.push(Violation::BorderSize(b.size));
        }
    }

    fn paragraph(&mut self, p: &Paragraph, scope: Scope) {
        if let Some(n) = p.props.numbering {
            if n.level > 8 {
                self.found.push(Violation::NumberingLevel(n.level));
            }
            if !self.doc.numbering.nums.iter().any(|d| d.id == n.num) {
                self.found.push(Violation::UndefinedNumbering(n.num));
            }
        }
        self.border(p.props.bottom_border.as_ref());
        if let Some(f) = &p.props.frame {
            for line in &f.lines {
                self.border(line.as_ref());
            }
            for space in [f.top, f.right, f.bottom, f.left] {
                if space > 31 {
                    self.found.push(Violation::FrameSpace(space));
                }
            }
        }
        self.inlines(&p.content, scope);
    }

    fn inlines(&mut self, inlines: &[Inline], scope: Scope) {
        for i in inlines {
            match i {
                Inline::Run(r) => self.run(r, scope),
                Inline::Hyperlink(h) => h.runs.iter().for_each(|r| self.run(r, scope)),
                Inline::Field(f) => f.result.iter().for_each(|r| self.run(r, scope)),
                Inline::Control(c) => self.inlines(&c.content, scope),
                Inline::BookmarkStart { id, .. } => {
                    if !self.bookmarks.insert(*id) {
                        self.found.push(Violation::BookmarkId(*id));
                    }
                }
                Inline::BookmarkEnd { .. } | Inline::Math(_) => {}
            }
        }
    }

    fn run(&mut self, r: &Run, scope: Scope) {
        self.border(r.props.border.as_ref());
        for c in &r.content {
            match c {
                RunContent::FootnoteRef(_) if !scope.body => {
                    self.found.push(Violation::FootnoteRefOutsideBody);
                }
                RunContent::FootnoteRef(index) if *index >= self.doc.footnotes.len() => {
                    self.found.push(Violation::Dangling {
                        what: "footnote",
                        index: *index,
                    });
                }
                RunContent::Drawing(d) => match &d.content {
                    DrawingContent::Picture(index, _) if *index >= self.doc.media.len() => {
                        self.found.push(Violation::Dangling {
                            what: "picture",
                            index: *index,
                        });
                    }
                    DrawingContent::Shape(crate::model::Shape {
                        texture: Some(t), ..
                    }) if t.media >= self.doc.media.len() => {
                        self.found.push(Violation::Dangling {
                            what: "picture",
                            index: t.media,
                        });
                    }
                    DrawingContent::TextBox(_) if scope.text_box => {
                        self.found.push(Violation::TextBoxInTextBox);
                    }
                    DrawingContent::TextBox(t) => self.blocks(
                        &t.body,
                        Scope {
                            body: false,
                            text_box: true,
                        },
                    ),
                    _ => {}
                },
                _ => {}
            }
        }
    }
}
