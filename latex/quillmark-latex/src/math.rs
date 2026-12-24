//! TeX math written in a document, checked before TeX reads it.
//!
//! An equation is the one place a writer's own TeX reaches the engine, and TeX
//! is a programming language that can loop forever and read files. So an
//! equation passes only as a tree of known commands with their arguments, its
//! groups balanced, and is written back from that tree. Any other is refused
//! whole, and the caller prints its source.

/// `tex` as math-mode TeX, or the first thing in it that is refused.
pub(crate) fn checked(tex: &str) -> Result<String, String> {
    let toks = tokens(tex)?;
    let mut p = Parser {
        toks: &toks,
        at: 0,
        depth: 0,
        out: String::with_capacity(tex.len() + 8),
    };
    p.sequence(&End::Input)?;
    Ok(p.out)
}

const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Command(String),
    Char(char),
    /// The argument of `\text`, held whole for its spaces.
    Text(String),
}

fn tokens(tex: &str) -> Result<Vec<Tok>, String> {
    let mut toks = Vec::new();
    let mut chars = tex.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let mut name = String::new();
                while let Some(l) = chars.next_if(char::is_ascii_alphabetic) {
                    name.push(l);
                }
                if name.is_empty() {
                    name.extend(chars.next());
                }
                if name == "text" {
                    toks.push(Tok::Text(words(&mut chars)?));
                    continue;
                }
                toks.push(Tok::Command(name));
            }
            c if c.is_whitespace() => {}
            '$' | '#' | '%' | '~' | '`' | '"' => return Err(c.to_string()),
            c if c.is_ascii_graphic() => toks.push(Tok::Char(c)),
            c => match unicode(c) {
                Some(name) => toks.push(Tok::Command(name.to_string())),
                None => return Err(c.to_string()),
            },
        }
    }
    Ok(toks)
}

/// The words of a `\text{…}`, which holds no TeX.
fn words(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<String, String> {
    while chars.next_if(|c| c.is_whitespace()).is_some() {}
    if chars.next() != Some('{') {
        return Err("a missing argument".to_string());
    }
    let mut words = String::new();
    loop {
        match chars.next() {
            Some('}') => return Ok(words),
            Some(c @ ('\\' | '$' | '{')) => return Err(c.to_string()),
            Some(c) => words.push(c),
            None => return Err("an unclosed group".to_string()),
        }
    }
}

#[derive(PartialEq)]
enum End {
    Input,
    Brace,
    Bracket,
    Right,
    Environment(String),
}

struct Parser<'t> {
    toks: &'t [Tok],
    at: usize,
    depth: usize,
    out: String,
}

impl Parser<'_> {
    fn next(&mut self) -> Option<&Tok> {
        let tok = self.toks.get(self.at)?;
        self.at += 1;
        Some(tok)
    }

    fn command(&mut self, name: &str) {
        self.out.push('\\');
        self.out.push_str(name);
        if name.ends_with(|c: char| c.is_ascii_alphabetic()) {
            self.out.push(' ');
        }
    }

    fn sequence(&mut self, end: &End) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("nesting".to_string());
        }
        let grid = matches!(end, End::Environment(_));
        let (mut raised, mut lowered) = (false, false);
        loop {
            let Some(tok) = self.next().cloned() else {
                self.depth -= 1;
                return match end {
                    End::Input => Ok(()),
                    _ => Err("an unclosed group".to_string()),
                };
            };
            match &tok {
                Tok::Char('^') if !raised => {
                    raised = true;
                    self.out.push('^');
                    self.argument()?;
                    continue;
                }
                Tok::Char('_') if !lowered => {
                    lowered = true;
                    self.out.push('_');
                    self.argument()?;
                    continue;
                }
                // A prime is a superscript.
                Tok::Char('\'') if !raised => {
                    while self.toks.get(self.at) == Some(&Tok::Char('\'')) {
                        self.at += 1;
                        self.out.push('\'');
                    }
                    self.out.push('\'');
                    raised = self.toks.get(self.at) != Some(&Tok::Char('^'));
                    continue;
                }
                Tok::Char(c @ ('^' | '_' | '\'')) => return Err(c.to_string()),
                _ => (raised, lowered) = (false, false),
            }
            match tok {
                Tok::Char('}') if *end == End::Brace => break,
                Tok::Char(']') if *end == End::Bracket => break,
                Tok::Command(c) if c == "right" && *end == End::Right => break,
                Tok::Command(c) if c == "end" => {
                    let name = self.name()?;
                    match end {
                        End::Environment(open) if *open == name => break,
                        _ => return Err(format!("\\end{{{name}}}")),
                    }
                }
                Tok::Char('&') if grid => self.out.push_str(" & "),
                Tok::Command(c) if c == "\\" && grid => self.out.push_str("\\\\{}"),
                Tok::Char(c @ ('}' | '&')) => return Err(c.to_string()),
                tok => self.atom(tok)?,
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// One atom with its arguments, in braces.
    fn argument(&mut self) -> Result<(), String> {
        self.out.push('{');
        match self.next().cloned() {
            Some(Tok::Char('{')) => self.sequence(&End::Brace)?,
            Some(Tok::Char(c @ ('}' | '&' | '^' | '_' | '\''))) => return Err(c.to_string()),
            Some(tok) => self.atom(tok)?,
            None => return Err("a missing argument".to_string()),
        }
        self.out.push('}');
        Ok(())
    }

    fn atom(&mut self, tok: Tok) -> Result<(), String> {
        let name = match tok {
            Tok::Char('{') => {
                self.out.push('{');
                self.sequence(&End::Brace)?;
                self.out.push('}');
                return Ok(());
            }
            Tok::Char(c) => {
                self.out.push(c);
                return Ok(());
            }
            Tok::Text(words) => {
                self.out.push_str("\\text{");
                crate::escape::text(&mut self.out, &words, None);
                self.out.push('}');
                return Ok(());
            }
            Tok::Command(name) => name,
        };
        let refused = Err(format!("\\{name}"));
        match name.as_str() {
            "left" => {
                self.command("left");
                self.delimiter()?;
                self.sequence(&End::Right)?;
                self.command("right");
                self.delimiter()
            }
            "begin" => {
                let env = self.name()?;
                if !ENVIRONMENTS.contains(&env.as_str()) {
                    return Err(format!("\\begin{{{env}}}"));
                }
                self.out.push_str(&format!("\\begin{{{env}}}"));
                self.sequence(&End::Environment(env.clone()))?;
                self.out.push_str(&format!("\\end{{{env}}}"));
                Ok(())
            }
            "sqrt" => {
                self.command("sqrt");
                if self.toks.get(self.at) == Some(&Tok::Char('[')) {
                    self.at += 1;
                    self.out.push_str("[{");
                    self.sequence(&End::Bracket)?;
                    self.out.push_str("}]");
                }
                self.argument()
            }
            n if TWO.contains(&n) => {
                self.command(n);
                self.argument()?;
                self.argument()
            }
            n if ONE.contains(&n) => {
                self.command(n);
                self.argument()
            }
            n if SYMBOLS.contains(&n) => {
                self.command(n);
                Ok(())
            }
            _ => refused,
        }
    }

    fn delimiter(&mut self) -> Result<(), String> {
        match self.next().cloned() {
            Some(Tok::Char(c)) if "()[]|/.<>".contains(c) => {
                self.out.push(c);
                Ok(())
            }
            Some(Tok::Command(c)) if DELIMITERS.contains(&c.as_str()) => {
                self.command(&c);
                Ok(())
            }
            _ => Err("a missing delimiter".to_string()),
        }
    }

    fn name(&mut self) -> Result<String, String> {
        let mut name = String::new();
        if self.next() != Some(&Tok::Char('{')) {
            return Err("an unnamed environment".to_string());
        }
        loop {
            match self.next() {
                Some(Tok::Char('}')) => return Ok(name),
                Some(Tok::Char(c)) => name.push(*c),
                _ => return Err("an unnamed environment".to_string()),
            }
        }
    }
}

fn unicode(c: char) -> Option<&'static str> {
    Some(match c {
        '≤' => "leq",
        '≥' => "geq",
        '≠' => "neq",
        '≈' => "approx",
        '±' => "pm",
        '×' => "times",
        '·' => "cdot",
        '÷' => "div",
        '→' => "to",
        '∞' => "infty",
        '∈' => "in",
        '∑' => "sum",
        '∫' => "int",
        'π' => "pi",
        'α' => "alpha",
        'β' => "beta",
        'θ' => "theta",
        'λ' => "lambda",
        'μ' => "mu",
        'σ' => "sigma",
        'Δ' => "Delta",
        _ => return None,
    })
}

const ENVIRONMENTS: &[&str] = &[
    "matrix", "pmatrix", "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "cases", "aligned", "gathered",
];
const TWO: &[&str] = &[
    "frac", "dfrac", "tfrac", "binom", "overset", "underset", "stackrel",
];
const ONE: &[&str] = &[
    "mathrm",
    "operatorname",
    "mathbf",
    "mathit",
    "mathsf",
    "mathtt",
    "mathcal",
    "mathbb",
    "mathfrak",
    "boldsymbol",
    "hat",
    "widehat",
    "bar",
    "overline",
    "underline",
    "tilde",
    "widetilde",
    "vec",
    "dot",
    "ddot",
    "acute",
    "grave",
    "check",
    "breve",
    "overbrace",
    "underbrace",
    "overrightarrow",
    "boxed",
];
const DELIMITERS: &[&str] = &[
    "{", "}", "|", "langle", "rangle", "lfloor", "rfloor", "lceil", "rceil", "lvert", "rvert",
    "lVert", "rVert",
];
const SYMBOLS: &[&str] = &[
    // Spacing and escapes.
    ",",
    ":",
    ";",
    "!",
    " ",
    "quad",
    "qquad",
    "{",
    "}",
    "|",
    "%",
    "$",
    "&",
    "#",
    "_",
    // Greek.
    "alpha",
    "beta",
    "gamma",
    "delta",
    "epsilon",
    "varepsilon",
    "zeta",
    "eta",
    "theta",
    "vartheta",
    "iota",
    "kappa",
    "lambda",
    "mu",
    "nu",
    "xi",
    "pi",
    "varpi",
    "rho",
    "varrho",
    "sigma",
    "varsigma",
    "tau",
    "upsilon",
    "phi",
    "varphi",
    "chi",
    "psi",
    "omega",
    "Gamma",
    "Delta",
    "Theta",
    "Lambda",
    "Xi",
    "Pi",
    "Sigma",
    "Upsilon",
    "Phi",
    "Psi",
    "Omega",
    // Large operators and functions.
    "sum",
    "prod",
    "coprod",
    "int",
    "iint",
    "iiint",
    "oint",
    "bigcup",
    "bigcap",
    "bigoplus",
    "bigotimes",
    "lim",
    "limsup",
    "liminf",
    "max",
    "min",
    "sup",
    "inf",
    "sin",
    "cos",
    "tan",
    "cot",
    "sec",
    "csc",
    "arcsin",
    "arccos",
    "arctan",
    "sinh",
    "cosh",
    "tanh",
    "log",
    "ln",
    "exp",
    "det",
    "dim",
    "ker",
    "gcd",
    "deg",
    "arg",
    "Pr",
    // Relations and operators.
    "leq",
    "le",
    "geq",
    "ge",
    "neq",
    "ne",
    "approx",
    "equiv",
    "sim",
    "simeq",
    "cong",
    "propto",
    "ll",
    "gg",
    "in",
    "notin",
    "ni",
    "subset",
    "supset",
    "subseteq",
    "supseteq",
    "mid",
    "parallel",
    "perp",
    "pm",
    "mp",
    "times",
    "div",
    "cdot",
    "ast",
    "star",
    "circ",
    "bullet",
    "oplus",
    "ominus",
    "otimes",
    "cup",
    "cap",
    "setminus",
    "wedge",
    "land",
    "vee",
    "lor",
    "neg",
    "lnot",
    "models",
    "vdash",
    // Arrows.
    "to",
    "rightarrow",
    "leftarrow",
    "gets",
    "leftrightarrow",
    "Rightarrow",
    "Leftarrow",
    "Leftrightarrow",
    "implies",
    "iff",
    "mapsto",
    "uparrow",
    "downarrow",
    "longrightarrow",
    "longleftarrow",
    "hookrightarrow",
    // The rest.
    "infty",
    "partial",
    "nabla",
    "forall",
    "exists",
    "nexists",
    "emptyset",
    "varnothing",
    "ell",
    "hbar",
    "Re",
    "Im",
    "aleph",
    "angle",
    "prime",
    "ldots",
    "cdots",
    "vdots",
    "ddots",
    "dots",
    "therefore",
    "because",
    "langle",
    "rangle",
    "lfloor",
    "rfloor",
    "lceil",
    "rceil",
    "lvert",
    "rvert",
    "lVert",
    "rVert",
    "displaystyle",
    "textstyle",
];

#[cfg(test)]
mod tests {
    use super::checked;

    #[test]
    fn what_could_run_code_or_leave_the_equation_is_refused() {
        for tex in [
            r"\input{/etc/passwd}",
            r"\def\x{\x}\x",
            r"\csname input\endcsname",
            "^^5cinput",
            r"a}b",
            r"{a",
            r"x$ text",
            r"a & b",
            r"\left( a",
            r"a \right)",
            r"\end{document}",
            r"\begin{verbatim}a\end{verbatim}",
            r"\begin{matrix}a\end{cases}",
            "x^a^b",
            r"\frac{a}",
            "x_",
        ] {
            assert!(checked(tex).is_err(), "{tex}");
        }
        assert!(checked(&"{".repeat(5000)).is_err());
    }

    #[test]
    fn an_equation_is_written_back_with_its_arguments_grouped() {
        assert_eq!(checked(r"\frac12 x_i^2").unwrap(), r"\frac {1}{2}x_{i}^{2}");
        assert_eq!(checked(r"\text{if 5% off}").unwrap(), r"\text{if 5\% off}");
        assert_eq!(checked("f'(x) ≤ 1").unwrap(), r"f'(x)\leq 1");
    }
}
