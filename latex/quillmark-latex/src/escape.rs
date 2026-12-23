//! Document text as TeX that prints it.

/// Append `text` so that it prints as written, with quotes curled by the
/// character before them, as the Typst backend's do. `before` is that
/// character for the first of `text`.
pub(crate) fn text(out: &mut String, text: &str, before: Option<char>) {
    let mut prev = before;
    for c in text.chars() {
        let opens = prev.is_none_or(|p| {
            p.is_whitespace() || "([{\u{2018}\u{201C}-\u{2013}\u{2014}/".contains(p)
        });
        let drawn = match c {
            '"' if opens => '\u{201C}',
            '"' => '\u{201D}',
            '\'' if opens => '\u{2018}',
            '\'' => '\u{2019}',
            c => c,
        };
        literal(out, drawn, prev);
        prev = Some(drawn);
    }
}

/// Append `text` with nothing curled, for code.
pub(crate) fn code(out: &mut String, text: &str) {
    let mut prev = None;
    for c in text.chars() {
        match c {
            ' ' => out.push_str("\\ "),
            '\t' => out.push_str("\\ \\ \\ \\ "),
            c => literal(out, c, prev),
        }
        prev = Some(c);
    }
}

fn literal(out: &mut String, c: char, prev: Option<char>) {
    match c {
        '\\' => out.push_str("\\textbackslash{}"),
        '^' => out.push_str("\\textasciicircum{}"),
        '~' => out.push_str("\\textasciitilde{}"),
        '`' => out.push_str("\\textasciigrave{}"),
        '\'' => out.push_str("\\textquotesingle{}"),
        '"' => out.push_str("\\textquotedbl{}"),
        '{' | '}' | '$' | '&' | '#' | '%' | '_' => {
            out.push('\\');
            out.push(c);
        }
        // The font mapping joins a repeat of one of these into another
        // character.
        '-' | ',' | '<' | '>' if prev == Some(c) => {
            out.push_str("{\\kern0pt}");
            out.push(c);
        }
        ' ' if prev == Some(' ') => out.push_str("\\ "),
        '\t' | '\u{2028}' | '\u{2029}' | '\u{85}' => out.push(' '),
        c if c.is_control() => {}
        c => out.push(c),
    }
}

/// `url` as the argument of `\href`, or `None` for a scheme a document may not
/// link to. What TeX reads as syntax is percent-encoded, so the address opens
/// the same page.
pub(crate) fn url(url: &str) -> Option<String> {
    let scheme = url.split_once(':')?.0.to_ascii_lowercase();
    if !["http", "https", "mailto", "tel"].contains(&scheme.as_str()) {
        return None;
    }
    let mut out = String::with_capacity(url.len());
    for b in url.bytes() {
        match b {
            b'%' | b'#' | b'&' | b'_' => {
                out.push('\\');
                out.push(b as char);
            }
            b if b.is_ascii_alphanumeric() || b"-.:/?=+,;@!*()[]'".contains(&b) => {
                out.push(b as char)
            }
            b => out.push_str(&format!("\\%{b:02X}")),
        }
    }
    Some(out)
}
