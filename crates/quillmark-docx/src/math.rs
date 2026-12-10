//! An equation as Office Math holds it: a tree Word edits as math, built of
//! the structures OMML names. A run's characters carry their style as
//! Unicode mathematical alphanumerics, as a math engine sets them; the writer
//! turns them back into letters and OMML's own style.

/// One piece of an equation. A `Vec<Math>` is a row read left to right.
#[derive(Debug, Clone, PartialEq)]
pub enum Math {
    /// Math text, each character in the style its code point carries.
    Run(String),
    /// Ordinary text inside math, which Word sets as text, not as math.
    Text(String),
    Frac {
        num: Vec<Math>,
        den: Vec<Math>,
        kind: FracKind,
    },
    /// A base with scripts on its right.
    Scripts {
        base: Vec<Math>,
        sub: Option<Vec<Math>>,
        sup: Option<Vec<Math>>,
    },
    /// A base with scripts on its left.
    PreScripts {
        base: Vec<Math>,
        sub: Vec<Math>,
        sup: Vec<Math>,
    },
    /// A base with limits set under and over it.
    Limits {
        base: Vec<Math>,
        under: Option<Vec<Math>>,
        over: Option<Vec<Math>>,
    },
    /// A function name, such as `sin`, applied to `body`.
    Func { name: Vec<Math>, body: Vec<Math> },
    /// A large operator, `chr`, applied to `body`, with its limits under and
    /// over it or, where `beside`, as scripts.
    Nary {
        chr: String,
        sub: Option<Vec<Math>>,
        sup: Option<Vec<Math>>,
        beside: bool,
        body: Vec<Math>,
    },
    Radical {
        index: Option<Vec<Math>>,
        body: Vec<Math>,
    },
    /// `body` between delimiters that grow with it; an empty one is absent.
    Delim {
        open: String,
        close: String,
        body: Vec<Math>,
    },
    /// A combining accent over `base`.
    Accent { chr: String, base: Vec<Math> },
    /// A brace or other character stretched over or under `base`.
    GroupChr {
        chr: String,
        over: bool,
        base: Vec<Math>,
    },
    /// A line over or under `base`.
    Bar { over: bool, base: Vec<Math> },
    /// `base` struck through: rising, falling, or both.
    Strike {
        base: Vec<Math>,
        up: bool,
        down: bool,
    },
    /// A grid of cells, row by row, with each column's alignment.
    Matrix {
        rows: Vec<Vec<Vec<Math>>>,
        columns: Vec<ColumnAlign>,
    },
    /// Lines stacked one under another, as a multiline equation sets them.
    Lines(Vec<Vec<Math>>),
    /// Lines stacked one under another and aligned at one point: each line's
    /// part before it set flush against it from the left, the part after it
    /// from the right.
    Aligned(Vec<[Vec<Math>; 2]>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FracKind {
    Bar,
    /// Stacked with no line, as a binomial is.
    NoBar,
    /// Numerator and denominator side by side across a slash.
    Skewed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlign {
    Left,
    Center,
    Right,
}

/// The style OMML gives a run: `m:sty` and `m:scr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Style {
    pub sty: &'static str,
    pub scr: Option<&'static str>,
}

const PLAIN: Style = Style {
    sty: "p",
    scr: None,
};

/// `c` as a plain character and its style, where it is a mathematical
/// alphanumeric; else `c` itself, set upright.
pub(crate) fn unstyle(c: char) -> (char, Style) {
    let cp = c as u32;
    let style = |sty, scr| Style { sty, scr };
    if let Some((base, s)) = letterlike(c) {
        return (base, s);
    }
    match cp {
        0x1D400..=0x1D6A3 => {
            let (block, at) = ((cp - 0x1D400) / 52, (cp - 0x1D400) % 52);
            let base = if at < 26 {
                b'A' + at as u8
            } else {
                b'a' + (at - 26) as u8
            } as char;
            let s = match block {
                0 => style("b", None),
                1 => style("i", None),
                2 => style("bi", None),
                3 => style("p", Some("script")),
                4 => style("b", Some("script")),
                5 => style("p", Some("fraktur")),
                6 => style("p", Some("double-struck")),
                7 => style("b", Some("fraktur")),
                8 => style("p", Some("sans-serif")),
                9 => style("b", Some("sans-serif")),
                10 => style("i", Some("sans-serif")),
                11 => style("bi", Some("sans-serif")),
                _ => style("p", Some("monospace")),
            };
            (base, s)
        }
        0x1D6A4 => ('ı', style("i", None)),
        0x1D6A5 => ('ȷ', style("i", None)),
        0x1D6A8..=0x1D7C9 => {
            let (block, at) = ((cp - 0x1D6A8) / 58, (cp - 0x1D6A8) % 58);
            let base = match at {
                17 => 'ϴ',
                0..=24 => char::from_u32(0x391 + at).unwrap_or(c),
                25 => '∇',
                26..=50 => char::from_u32(0x3B1 + at - 26).unwrap_or(c),
                _ => ['∂', 'ϵ', 'ϑ', 'ϰ', 'ϕ', 'ϱ', 'ϖ'][(at - 51) as usize],
            };
            let s = match block {
                0 => style("b", None),
                1 => style("i", None),
                2 => style("bi", None),
                3 => style("b", Some("sans-serif")),
                _ => style("bi", Some("sans-serif")),
            };
            (base, s)
        }
        0x1D7CE..=0x1D7FF => {
            let (block, at) = ((cp - 0x1D7CE) / 10, (cp - 0x1D7CE) % 10);
            let base = (b'0' + at as u8) as char;
            let s = match block {
                0 => style("b", None),
                1 => style("p", Some("double-struck")),
                2 => style("p", Some("sans-serif")),
                3 => style("b", Some("sans-serif")),
                _ => style("p", Some("monospace")),
            };
            (base, s)
        }
        _ => (c, PLAIN),
    }
}

/// The letters the alphanumeric block leaves to the Letterlike Symbols
/// block.
fn letterlike(c: char) -> Option<(char, Style)> {
    let (base, sty, scr) = match c {
        'ℎ' => ('h', "i", None),
        'ℬ' => ('B', "p", Some("script")),
        'ℰ' => ('E', "p", Some("script")),
        'ℱ' => ('F', "p", Some("script")),
        'ℋ' => ('H', "p", Some("script")),
        'ℐ' => ('I', "p", Some("script")),
        'ℒ' => ('L', "p", Some("script")),
        'ℳ' => ('M', "p", Some("script")),
        'ℛ' => ('R', "p", Some("script")),
        'ℯ' => ('e', "p", Some("script")),
        'ℊ' => ('g', "p", Some("script")),
        'ℴ' => ('o', "p", Some("script")),
        'ℭ' => ('C', "p", Some("fraktur")),
        'ℌ' => ('H', "p", Some("fraktur")),
        'ℑ' => ('I', "p", Some("fraktur")),
        'ℜ' => ('R', "p", Some("fraktur")),
        'ℨ' => ('Z', "p", Some("fraktur")),
        'ℂ' => ('C', "p", Some("double-struck")),
        'ℍ' => ('H', "p", Some("double-struck")),
        'ℕ' => ('N', "p", Some("double-struck")),
        'ℙ' => ('P', "p", Some("double-struck")),
        'ℚ' => ('Q', "p", Some("double-struck")),
        'ℝ' => ('R', "p", Some("double-struck")),
        'ℤ' => ('Z', "p", Some("double-struck")),
        _ => return None,
    };
    Some((base, Style { sty, scr }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alphanumerics_unstyle_to_their_letter() {
        assert_eq!(
            unstyle('𝑥'),
            (
                'x',
                Style {
                    sty: "i",
                    scr: None
                }
            )
        );
        assert_eq!(
            unstyle('ℎ'),
            (
                'h',
                Style {
                    sty: "i",
                    scr: None
                }
            )
        );
        assert_eq!(
            unstyle('𝐀'),
            (
                'A',
                Style {
                    sty: "b",
                    scr: None
                }
            )
        );
        assert_eq!(
            unstyle('𝛼'),
            (
                'α',
                Style {
                    sty: "i",
                    scr: None
                }
            )
        );
        assert_eq!(
            unstyle('𝛳'),
            (
                'ϴ',
                Style {
                    sty: "i",
                    scr: None
                }
            )
        );
        assert_eq!(
            unstyle('𝜕'),
            (
                '∂',
                Style {
                    sty: "i",
                    scr: None
                }
            )
        );
        assert_eq!(
            unstyle('𝔸'),
            (
                'A',
                Style {
                    sty: "p",
                    scr: Some("double-struck")
                }
            )
        );
        assert_eq!(
            unstyle('𝟙'),
            (
                '1',
                Style {
                    sty: "p",
                    scr: Some("double-struck")
                }
            )
        );
        assert_eq!(
            unstyle('𝚣'),
            (
                'z',
                Style {
                    sty: "p",
                    scr: Some("monospace")
                }
            )
        );
        assert_eq!(unstyle('+'), ('+', PLAIN));
    }
}
