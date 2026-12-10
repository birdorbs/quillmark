//! Office Math to OMML, each property element in the order ECMA-376 gives
//! it.

use super::xml::Xml;
use crate::math::{ColumnAlign, FracKind, Math, Style, unstyle};
use crate::model::{Align, HalfPoints, OfficeMath};

/// The selectors a math engine follows a letter with to pick a script
/// letter's chancery or roundhand form, which OMML has no style for.
const VARIATION_SELECTORS: std::ops::RangeInclusive<char> = '\u{FE00}'..='\u{FE0F}';

/// How much larger than its equation's text a display equation sets a
/// large operator written as an ordinary run.
const DISPLAY_OPERATOR: f64 = 1.6;

/// `m` as OMML. A large operator whose glyph `default_face`, the embedded
/// face of the document's default font, lacks is written as an ordinary
/// run with scripts, since Word for Mac draws an `m:nary` character from
/// that face whatever font the math names, and prints a blank.
pub(super) fn write_office_math(x: &mut Xml, m: &OfficeMath, default_face: Option<&[u8]>) {
    let mut w = Writer {
        x,
        size: m.size,
        default_face,
        display: m.display.is_some(),
    };
    match m.display {
        Some(align) => {
            w.x.open("m:oMathPara", &[]);
            w.x.open("m:oMathParaPr", &[]);
            let jc = match align {
                Align::Start => "left",
                Align::End => "right",
                Align::Center | Align::Both => "center",
            };
            w.val("m:jc", jc);
            w.x.close("m:oMathParaPr");
            w.x.open("m:oMath", &[]);
            match &m.number {
                Some(number) => {
                    w.x.open("m:eqArr", &[]);
                    w.x.open("m:eqArrPr", &[]);
                    w.val("m:maxDist", "1");
                    w.x.close("m:eqArrPr");
                    w.x.open("m:e", &[]);
                    w.row(&m.body);
                    w.runs("#");
                    w.run(number, None);
                    w.x.close("m:e");
                    w.x.close("m:eqArr");
                }
                None => w.row(&m.body),
            }
            w.x.close("m:oMath");
            w.x.close("m:oMathPara");
        }
        None => {
            w.x.open("m:oMath", &[]);
            w.row(&m.body);
            w.x.close("m:oMath");
        }
    }
}

struct Writer<'a> {
    x: &'a mut Xml,
    size: Option<HalfPoints>,
    default_face: Option<&'a [u8]>,
    display: bool,
}

impl Writer<'_> {
    fn val(&mut self, tag: &str, val: &str) {
        self.x.empty(tag, &[("m:val", val)]);
    }

    fn on(&mut self, tag: &str, on: bool) {
        if on {
            self.val(tag, "1");
        }
    }

    /// `row` inside the argument element `tag`.
    fn arg(&mut self, tag: &str, row: &[Math]) {
        self.x.open(tag, &[]);
        self.row(row);
        self.x.close(tag);
    }

    fn row(&mut self, row: &[Math]) {
        for m in row {
            self.math(m);
        }
    }

    fn math(&mut self, m: &Math) {
        match m {
            Math::Run(text) => self.runs(text),
            Math::Text(text) => self.run(text, None),
            Math::Frac { num, den, kind } => {
                self.x.open("m:f", &[]);
                let kind = match kind {
                    FracKind::Bar => None,
                    FracKind::NoBar => Some("noBar"),
                    FracKind::Skewed => Some("skw"),
                };
                if let Some(kind) = kind {
                    self.x.open("m:fPr", &[]);
                    self.val("m:type", kind);
                    self.x.close("m:fPr");
                }
                self.arg("m:num", num);
                self.arg("m:den", den);
                self.x.close("m:f");
            }
            Math::Scripts { base, sub, sup } => {
                let tag = match (sub, sup) {
                    (Some(_), Some(_)) => "m:sSubSup",
                    (Some(_), None) => "m:sSub",
                    (None, Some(_)) => "m:sSup",
                    (None, None) => return self.row(base),
                };
                self.x.open(tag, &[]);
                self.arg("m:e", base);
                if let Some(sub) = sub {
                    self.arg("m:sub", sub);
                }
                if let Some(sup) = sup {
                    self.arg("m:sup", sup);
                }
                self.x.close(tag);
            }
            Math::PreScripts { base, sub, sup } => {
                self.x.open("m:sPre", &[]);
                self.arg("m:sub", sub);
                self.arg("m:sup", sup);
                self.arg("m:e", base);
                self.x.close("m:sPre");
            }
            Math::Limits { base, under, over } => match over {
                Some(over) => {
                    self.x.open("m:limUpp", &[]);
                    self.x.open("m:e", &[]);
                    self.limit_under(base, under.as_deref());
                    self.x.close("m:e");
                    self.arg("m:lim", over);
                    self.x.close("m:limUpp");
                }
                None => self.limit_under(base, under.as_deref()),
            },
            Math::Func { name, body } => {
                self.x.open("m:func", &[]);
                self.arg("m:fName", name);
                self.arg("m:e", body);
                self.x.close("m:func");
            }
            Math::Nary {
                chr,
                sub,
                sup,
                beside,
                body,
            } if self
                .default_face
                .is_some_and(|f| chr.chars().any(|c| !crate::font::has_glyph(f, c))) =>
            {
                self.operator_run(chr, sub.as_deref(), sup.as_deref(), *beside);
                self.row(body);
            }
            Math::Nary {
                chr,
                sub,
                sup,
                beside,
                body,
            } => {
                self.x.open("m:nary", &[]);
                self.x.open("m:naryPr", &[]);
                self.val("m:chr", chr);
                self.val("m:limLoc", if *beside { "subSup" } else { "undOvr" });
                self.on("m:subHide", sub.is_none());
                self.on("m:supHide", sup.is_none());
                self.x.close("m:naryPr");
                self.arg("m:sub", sub.as_deref().unwrap_or_default());
                self.arg("m:sup", sup.as_deref().unwrap_or_default());
                self.arg("m:e", body);
                self.x.close("m:nary");
            }
            Math::Radical { index, body } => {
                self.x.open("m:rad", &[]);
                if index.is_none() {
                    self.x.open("m:radPr", &[]);
                    self.val("m:degHide", "1");
                    self.x.close("m:radPr");
                }
                self.arg("m:deg", index.as_deref().unwrap_or_default());
                self.arg("m:e", body);
                self.x.close("m:rad");
            }
            Math::Delim { open, close, body } => {
                self.x.open("m:d", &[]);
                self.x.open("m:dPr", &[]);
                if open != "(" {
                    self.val("m:begChr", open);
                }
                if close != ")" {
                    self.val("m:endChr", close);
                }
                self.x.close("m:dPr");
                self.arg("m:e", body);
                self.x.close("m:d");
            }
            Math::Accent { chr, base } => {
                self.x.open("m:acc", &[]);
                self.x.open("m:accPr", &[]);
                self.val("m:chr", chr);
                self.x.close("m:accPr");
                self.arg("m:e", base);
                self.x.close("m:acc");
            }
            Math::GroupChr { chr, over, base } => {
                self.x.open("m:groupChr", &[]);
                self.x.open("m:groupChrPr", &[]);
                self.val("m:chr", chr);
                self.val("m:pos", if *over { "top" } else { "bot" });
                self.val("m:vertJc", if *over { "bot" } else { "top" });
                self.x.close("m:groupChrPr");
                self.arg("m:e", base);
                self.x.close("m:groupChr");
            }
            Math::Bar { over, base } => {
                self.x.open("m:bar", &[]);
                self.x.open("m:barPr", &[]);
                self.val("m:pos", if *over { "top" } else { "bot" });
                self.x.close("m:barPr");
                self.arg("m:e", base);
                self.x.close("m:bar");
            }
            Math::Strike { base, up, down } => {
                self.x.open("m:borderBox", &[]);
                self.x.open("m:borderBoxPr", &[]);
                for side in ["m:hideTop", "m:hideBot", "m:hideLeft", "m:hideRight"] {
                    self.val(side, "1");
                }
                self.on("m:strikeBLTR", *up);
                self.on("m:strikeTLBR", *down);
                self.x.close("m:borderBoxPr");
                self.arg("m:e", base);
                self.x.close("m:borderBox");
            }
            Math::Matrix { rows, columns } => {
                self.x.open("m:m", &[]);
                self.x.open("m:mPr", &[]);
                self.val("m:baseJc", "center");
                self.val("m:plcHide", "1");
                self.x.open("m:mcs", &[]);
                for align in columns {
                    self.x.open("m:mc", &[]);
                    self.x.open("m:mcPr", &[]);
                    self.val("m:count", "1");
                    let jc = match align {
                        ColumnAlign::Left => "left",
                        ColumnAlign::Center => "center",
                        ColumnAlign::Right => "right",
                    };
                    self.val("m:mcJc", jc);
                    self.x.close("m:mcPr");
                    self.x.close("m:mc");
                }
                self.x.close("m:mcs");
                self.x.close("m:mPr");
                for row in rows {
                    self.x.open("m:mr", &[]);
                    for cell in row {
                        self.arg("m:e", cell);
                    }
                    self.x.close("m:mr");
                }
                self.x.close("m:m");
            }
            Math::Lines(lines) => {
                self.x.open("m:eqArr", &[]);
                for line in lines {
                    self.arg("m:e", line);
                }
                self.x.close("m:eqArr");
            }
            Math::Aligned(lines) => {
                self.x.open("m:eqArr", &[]);
                for [before, after] in lines {
                    self.x.open("m:e", &[]);
                    self.row(before);
                    self.runs("&");
                    self.row(after);
                    self.x.close("m:e");
                }
                self.x.close("m:eqArr");
            }
        }
    }

    fn limit_under(&mut self, base: &[Math], under: Option<&[Math]>) {
        match under {
            Some(under) => {
                self.x.open("m:limLow", &[]);
                self.arg("m:e", base);
                self.arg("m:lim", under);
                self.x.close("m:limLow");
            }
            None => self.row(base),
        }
    }

    /// The large operator `chr` as an ordinary run, at display size in a
    /// display equation, with its limits beside it or under and over it.
    fn operator_run(
        &mut self,
        chr: &str,
        sub: Option<&[Math]>,
        sup: Option<&[Math]>,
        beside: bool,
    ) {
        let operator = |w: &mut Self| {
            let size = w.size;
            if w.display {
                w.size = size.map(|s| (s as f64 * DISPLAY_OPERATOR).round() as HalfPoints);
            }
            w.run(chr, Some(unstyle(chr.chars().next().unwrap_or('∫')).1));
            w.size = size;
        };
        match (beside, sub, sup) {
            (_, None, None) => operator(self),
            (true, Some(sub), Some(sup)) => {
                self.x.open("m:sSubSup", &[]);
                self.x.open("m:e", &[]);
                operator(self);
                self.x.close("m:e");
                self.arg("m:sub", sub);
                self.arg("m:sup", sup);
                self.x.close("m:sSubSup");
            }
            (true, Some(sub), None) => {
                self.x.open("m:sSub", &[]);
                self.x.open("m:e", &[]);
                operator(self);
                self.x.close("m:e");
                self.arg("m:sub", sub);
                self.x.close("m:sSub");
            }
            (true, None, Some(sup)) => {
                self.x.open("m:sSup", &[]);
                self.x.open("m:e", &[]);
                operator(self);
                self.x.close("m:e");
                self.arg("m:sup", sup);
                self.x.close("m:sSup");
            }
            (false, sub, sup) => {
                if sup.is_some() {
                    self.x.open("m:limUpp", &[]);
                    self.x.open("m:e", &[]);
                }
                if let Some(sub) = sub {
                    self.x.open("m:limLow", &[]);
                    self.x.open("m:e", &[]);
                    operator(self);
                    self.x.close("m:e");
                    self.arg("m:lim", sub);
                    self.x.close("m:limLow");
                } else {
                    operator(self);
                }
                if let Some(sup) = sup {
                    self.x.close("m:e");
                    self.arg("m:lim", sup);
                    self.x.close("m:limUpp");
                }
            }
        }
    }

    /// `text` as runs of one style each.
    fn runs(&mut self, text: &str) {
        let mut run = String::new();
        let mut style = None;
        for c in text.chars().filter(|c| !VARIATION_SELECTORS.contains(c)) {
            let (c, s) = unstyle(c);
            if style.is_some_and(|t| t != s) {
                self.run(&run, style);
                run.clear();
            }
            style = Some(s);
            run.push(c);
        }
        if !run.is_empty() {
            self.run(&run, style);
        }
    }

    /// One `m:r`: math text in `style`, or ordinary text where it is `None`.
    fn run(&mut self, text: &str, style: Option<Style>) {
        self.x.open("m:r", &[]);
        self.x.open("m:rPr", &[]);
        match style {
            Some(s) => {
                if let Some(scr) = s.scr {
                    self.val("m:scr", scr);
                }
                self.val("m:sty", s.sty);
            }
            None => self.x.empty("m:nor", &[]),
        }
        self.x.close("m:rPr");
        if let Some(size) = self.size {
            self.x.open("w:rPr", &[]);
            self.x.val("w:sz", &size.to_string());
            self.x.val("w:szCs", &size.to_string());
            self.x.close("w:rPr");
        }
        let preserve = text.starts_with(' ') || text.ends_with(' ');
        let attrs: &[(&str, &str)] = if preserve {
            &[("xml:space", "preserve")]
        } else {
            &[]
        };
        self.x.leaf("m:t", attrs, text);
        self.x.close("m:r");
    }
}
