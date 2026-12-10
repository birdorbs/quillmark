use std::collections::{BTreeMap, HashMap, HashSet};

use crate::layout::ItemKind;
use crate::model::{Block, ParProps, RunProps, Spacing, Style, Styles};

use super::Lower;
use super::paragraph::word_font;

fn style_id(name: &str) -> String {
    let id: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if id.is_empty() { "Role".into() } else { id }
}

/// The style ids and names a document's styles take. Word matches both
/// without regard to case and keeps one style per id and per name, so a
/// role or a scheme whose name would clash with a style already taken,
/// Word's own included, takes a counter.
pub(super) struct StyleNames {
    ids: HashSet<String>,
    names: HashSet<String>,
    roles: HashMap<String, String>,
    /// Role style id to its name.
    pub(super) role_names: BTreeMap<String, String>,
}

impl Default for StyleNames {
    fn default() -> Self {
        let mut ids: HashSet<String> = ["normal", "caption", "quote"].map(String::from).into();
        let mut names = ids.clone();
        for l in 1..=9 {
            ids.extend([
                format!("heading{l}"),
                format!("unlistedheading{l}"),
                format!("toc{l}"),
            ]);
            names.extend([
                format!("heading {l}"),
                format!("unlisted heading {l}"),
                format!("toc {l}"),
            ]);
        }
        StyleNames {
            ids,
            names,
            roles: HashMap::new(),
            role_names: BTreeMap::new(),
        }
    }
}

/// The first of `base`, `base2`, `base3`, ... none of whose `each` is
/// taken, taking them.
fn take(taken: &mut HashSet<String>, base: &str, each: impl Fn(&str) -> Vec<String>) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while each(&candidate)
        .iter()
        .any(|v| taken.contains(&v.to_lowercase()))
    {
        candidate = format!("{base}{n}");
        n += 1;
    }
    taken.extend(each(&candidate).iter().map(|v| v.to_lowercase()));
    candidate
}

impl StyleNames {
    /// The style id of the role `name`, taken on its first use.
    pub(super) fn role(&mut self, name: &str) -> String {
        if let Some(id) = self.roles.get(name) {
            return id.clone();
        }
        let id = take(&mut self.ids, &style_id(name), |c| vec![c.to_string()]);
        let display = take(&mut self.names, name, |c| vec![c.to_string()]);
        self.roles.insert(name.to_string(), id.clone());
        self.role_names.insert(id.clone(), display);
        id
    }

    /// The stems of a scheme's level style ids and names, which append the
    /// level from 1 to 9.
    pub(super) fn scheme(&mut self, name: &str) -> (String, String) {
        let levels = |c: &str, sep: &str| (1..=9).map(|l| format!("{c}{sep}{l}")).collect();
        let id = take(&mut self.ids, &style_id(name), |c| levels(c, ""));
        let display = take(&mut self.names, name, |c| levels(c, " "));
        (id, display)
    }
}

impl<'a> Lower<'a> {
    /// The style id of the role `name`, which a paragraph of it takes.
    pub(super) fn role_style(&mut self, name: &str, next: Option<&str>) -> String {
        let id = self.style_names.role(name);
        let next = next.map(|n| self.style_names.role(n));
        self.roles.entry(id.clone()).or_insert(next);
        id
    }

    /// One style per role holding what every paragraph of the role shares,
    /// over two or more paragraphs and leaving out the first one's space
    /// before and every keep; what a style holds leaves the paragraphs.
    pub(super) fn role_styles(&self, bodies: &mut [Vec<Block>]) -> Vec<Style> {
        let mut out = Vec::new();
        for (id, next) in &self.roles {
            let name = &self.style_names.role_names[id];
            let mut pars: Vec<&mut ParProps> = bodies
                .iter_mut()
                .flatten()
                .filter_map(|b| match b {
                    Block::Paragraph(p) if p.props.style.as_deref() == Some(id) => {
                        Some(&mut p.props)
                    }
                    _ => None,
                })
                .collect();
            let mut par = ParProps::default();
            if pars.len() >= 2 {
                fn shared<T: Clone + PartialEq>(v: &[T]) -> Option<T> {
                    v.first().filter(|f| v.iter().all(|x| x == *f)).cloned()
                }
                let align: Vec<_> = pars.iter().map(|p| p.align).collect();
                if let Some(a) = shared(&align).flatten() {
                    par.align = Some(a);
                    pars.iter_mut().for_each(|p| p.align = None);
                }
                let indent: Vec<_> = pars.iter().map(|p| p.indent.clone()).collect();
                if let Some(i) = shared(&indent).flatten() {
                    par.indent = Some(i);
                    pars.iter_mut().for_each(|p| p.indent = None);
                }
                let tabs: Vec<_> = pars.iter().map(|p| p.tabs.clone()).collect();
                if let Some(t) = shared(&tabs).filter(|t| !t.is_empty()) {
                    par.tabs = t;
                    pars.iter_mut().for_each(|p| p.tabs.clear());
                }
                let line: Vec<_> = pars
                    .iter()
                    .map(|p| p.spacing.as_ref().and_then(|s| s.line))
                    .collect();
                let before: Vec<_> = pars[1..]
                    .iter()
                    .map(|p| p.spacing.as_ref().and_then(|s| s.before))
                    .collect();
                let line = shared(&line).flatten();
                let before = (before.len() >= 2)
                    .then(|| shared(&before).flatten())
                    .flatten();
                if line.is_some() || before.is_some() {
                    par.spacing = Some(Spacing {
                        before,
                        after: None,
                        line,
                    });
                    for (i, p) in pars.iter_mut().enumerate() {
                        if let Some(sp) = p.spacing.as_mut() {
                            if line.is_some() {
                                sp.line = None;
                            }
                            if before.is_some() && (i > 0 || sp.before == before) {
                                sp.before = None;
                            }
                        }
                    }
                }
            }
            out.push(Style {
                based_on: Some("Normal".into()),
                next: Some(next.clone().unwrap_or_else(|| "Normal".into())),
                quick: true,
                par,
                ..Style::paragraph(id.clone(), name.clone(), false)
            });
        }
        for (id, name) in &self.style_names.role_names {
            if !self.roles.contains_key(id) {
                out.push(Style {
                    based_on: Some("Normal".into()),
                    next: Some(id.clone()),
                    quick: true,
                    ..Style::paragraph(id.clone(), name.clone(), false)
                });
            }
        }
        out
    }

    pub(super) fn styles(&self) -> Styles {
        let mut styles = vec![Style {
            quick: true,
            ..Style::paragraph("Normal", "Normal", true)
        }];
        styles.extend(self.extra_styles.iter().cloned());
        for &level in &self.headings {
            styles.push(Style {
                based_on: Some("Normal".into()),
                next: Some("Normal".into()),
                quick: true,
                ui_priority: Some(9),
                par: ParProps {
                    keep_next: Some(true),
                    outline_level: Some(level - 1),
                    ..ParProps::default()
                },
                ..Style::paragraph(format!("Heading{level}"), format!("heading {level}"), true)
            });
        }
        for &level in &self.unlisted {
            styles.push(Style {
                based_on: Some("Normal".into()),
                next: Some("Normal".into()),
                quick: true,
                par: ParProps {
                    keep_next: Some(true),
                    outline_level: self
                        .toc_depth
                        .is_none_or(|d| level > d)
                        .then_some(level - 1),
                    ..ParProps::default()
                },
                ..Style::paragraph(
                    format!("UnlistedHeading{level}"),
                    format!("Unlisted Heading {level}"),
                    false,
                )
            });
        }
        for &(id, name) in &self.builtin {
            styles.push(Style {
                based_on: Some("Normal".into()),
                next: Some("Normal".into()),
                quick: true,
                ..Style::paragraph(id, name, true)
            });
        }
        for &level in &self.toc_levels {
            styles.push(Style {
                based_on: Some("Normal".into()),
                next: Some("Normal".into()),
                ui_priority: Some(39),
                ..Style::paragraph(format!("TOC{level}"), format!("toc {level}"), true)
            });
        }
        let mut sizes: HashMap<u32, usize> = HashMap::new();
        let mut families: HashMap<String, usize> = HashMap::new();
        for page in &self.doc.pages {
            for item in &page.items {
                if let ItemKind::Text(t) = &item.kind {
                    *sizes.entry((t.size * 2.0).round() as u32).or_default() += t.text.len();
                    let f = word_font(&self.doc.fonts[t.font].family, &self.alt_names);
                    *families.entry(f).or_default() += t.text.len();
                }
            }
        }
        fn top<K: Clone + Ord>(m: &HashMap<K, usize>) -> Option<K> {
            let mut v: Vec<(&K, &usize)> = m.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            v.first().map(|e| e.0.clone())
        }
        Styles {
            default_run: RunProps {
                font: top(&families),
                size: top(&sizes),
                kern: Some(1),
                lang: self.language.clone(),
                ..RunProps::default()
            },
            default_par: ParProps {
                spacing: Some(Spacing {
                    before: None,
                    after: Some(0),
                    line: None,
                }),
                widow_control: Some(true),
                suppress_auto_hyphens: self.hyphenates.then_some(true),
                ..ParProps::default()
            },
            styles,
        }
    }
}
