//! What a quill's directory holds that is not the quill: a fixed reserved set,
//! and the gitignore patterns `quill.exclude` lists.
use std::collections::HashMap;
use std::path::Path;

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use super::FileTreeNode;
use crate::error::{Diagnostic, Severity};

/// Where a tool run inside a quill writes what it makes from it, by default:
/// reserved, so a render or a pack there is never part of the quill.
pub const OUT_DIR: &str = "out";

/// Left out at the quill root, as a file or a directory with its subtree,
/// whatever `quill.exclude` says.
pub const RESERVED_ROOTS: [&str; 4] = [".git", "target", "node_modules", OUT_DIR];

/// Left out wherever it sits.
const RESERVED_NAME: &str = ".gitignore";

/// Never left out: the file that says what is.
const MANIFEST: &str = "Quill.yaml";

const EXCLUDE_HINT: &str = "List gitignore patterns, each a quoted string, such as \
                            exclude: [\"*.pdf\", \"drafts/\"].";

/// The paths a quill's directory holds that are not part of the quill.
///
/// Patterns read as a `.gitignore` at the quill root reads: `*.pdf` matches at
/// any depth, `/notes.md` at the root alone, `drafts/` a directory, and `!`
/// keeps what an earlier pattern dropped. A pattern cannot keep a reserved
/// path or drop `Quill.yaml`.
#[derive(Debug, Clone)]
pub struct QuillExclude {
    patterns: Gitignore,
}

impl Default for QuillExclude {
    /// The reserved set alone.
    fn default() -> Self {
        Self {
            patterns: Gitignore::empty(),
        }
    }
}

impl QuillExclude {
    /// The reserved set and `patterns`, or a diagnostic for each pattern the
    /// matcher refuses.
    pub fn new<S: AsRef<str>>(patterns: &[S]) -> Result<Self, Vec<Diagnostic>> {
        let mut builder = GitignoreBuilder::new("");
        let mut errors = Vec::new();
        for pattern in patterns {
            let pattern = pattern.as_ref();
            if let Err(reason) = check_pattern(pattern).and_then(|()| {
                builder
                    .add_line(None, pattern)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }) {
                errors.push(invalid_pattern(pattern, &reason));
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let patterns = builder
            .build()
            .map_err(|e| vec![invalid_pattern("", &e.to_string())])?;
        Ok(Self { patterns })
    }

    /// The exclusion a `Quill.yaml`'s text declares, read before the quill is
    /// loaded so a walk can skip what it would drop. Lenient: a manifest that
    /// does not parse, and a pattern that is not one, leave the rest to stand,
    /// and the load that follows reports them.
    pub fn of_manifest(yaml: &str) -> Self {
        let Ok(value) = serde_saphyr::from_str::<serde_json::Value>(yaml) else {
            return Self::default();
        };
        let mut builder = GitignoreBuilder::new("");
        for pattern in value
            .pointer("/quill/exclude")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            if check_pattern(pattern).is_ok() {
                let _ = builder.add_line(None, pattern);
            }
        }
        builder
            .build()
            .map(|patterns| Self { patterns })
            .unwrap_or_default()
    }

    /// Whether `path`, relative to the quill root and `/`-separated, is left
    /// out of the quill. A path under a directory left out is left out.
    pub fn excludes<P: AsRef<Path>>(&self, path: P, is_dir: bool) -> bool {
        let path = path.as_ref();
        if path == Path::new(MANIFEST) {
            return false;
        }
        is_reserved(path) || self.pattern_of(path, is_dir).is_some()
    }

    /// The `quill.exclude` pattern that leaves `path` out, `None` where none
    /// does or the path is reserved.
    pub fn pattern_excluding<P: AsRef<Path>>(&self, path: P, is_dir: bool) -> Option<&str> {
        let path = path.as_ref();
        if path == Path::new(MANIFEST) || is_reserved(path) {
            return None;
        }
        self.pattern_of(path, is_dir)
    }

    fn pattern_of(&self, path: &Path, is_dir: bool) -> Option<&str> {
        if path.as_os_str().is_empty() || path.has_root() {
            return None;
        }
        let matched = self.patterns.matched_path_or_any_parents(path, is_dir);
        matched
            .is_ignore()
            .then(|| matched.inner().map(|glob| glob.original()))
            .flatten()
    }

    /// `tree` without what this leaves out.
    pub(crate) fn apply(&self, tree: FileTreeNode) -> FileTreeNode {
        self.keep(tree, "")
    }

    fn keep(&self, node: FileTreeNode, at: &str) -> FileTreeNode {
        let FileTreeNode::Directory { files } = node else {
            return node;
        };
        let files: HashMap<String, FileTreeNode> = files
            .into_iter()
            .filter_map(|(name, child)| {
                let path = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}/{name}")
                };
                let is_dir = matches!(child, FileTreeNode::Directory { .. });
                (!self.excludes(&path, is_dir)).then(|| {
                    let child = self.keep(child, &path);
                    (name, child)
                })
            })
            .collect();
        FileTreeNode::Directory { files }
    }
}

fn is_reserved(path: &Path) -> bool {
    let mut components = path.components().map(|c| c.as_os_str());
    let Some(root) = components.next() else {
        return false;
    };
    RESERVED_ROOTS.iter().any(|reserved| root == *reserved)
        || components.next_back().unwrap_or(root) == RESERVED_NAME
}

fn check_pattern(pattern: &str) -> Result<(), String> {
    if pattern.trim().is_empty() {
        return Err("empty".to_string());
    }
    if pattern.contains(['\n', '\r']) {
        return Err("a line break".to_string());
    }
    Ok(())
}

fn invalid_pattern(pattern: &str, reason: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Error,
        format!("Invalid 'exclude' pattern '{pattern}' in 'quill' section: {reason}"),
    )
    .with_code("quill::invalid_exclude".to_string())
    .with_hint(EXCLUDE_HINT.to_string())
}

/// `quill.exclude`: absent is none, else a list of patterns
/// [`QuillExclude::new`] takes.
pub(super) fn parse_exclude(
    quill_section: &serde_json::Value,
    errors: &mut Vec<Diagnostic>,
) -> Vec<String> {
    let Some(value) = quill_section.get("exclude") else {
        return Vec::new();
    };
    let patterns: Option<Vec<String>> = value.as_array().and_then(|items| {
        items
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect()
    });
    let Some(patterns) = patterns else {
        errors.push(
            Diagnostic::new(
                Severity::Error,
                format!(
                    "Invalid 'exclude' value {value} in 'quill' section: not a list of strings"
                ),
            )
            .with_code("quill::invalid_exclude".to_string())
            .with_hint(EXCLUDE_HINT.to_string()),
        );
        return Vec::new();
    };
    match QuillExclude::new(&patterns) {
        Ok(_) => patterns,
        Err(refused) => {
            errors.extend(refused);
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reserved_set_anchors_directories_and_not_names() {
        let exclude = QuillExclude::default();

        assert!(exclude.excludes("target", true));
        assert!(exclude.excludes("target/debug/deps", false));
        assert!(exclude.excludes(".git/HEAD", false));
        assert!(exclude.excludes("out", true));
        assert!(exclude.excludes("out/paper.docx", false));
        assert!(!exclude.excludes("src/target.rs", false));
        assert!(!exclude.excludes("assets/out/logo.png", false));
        assert!(!exclude.excludes("packages/vendor/node_modules", true));
        assert!(!exclude.excludes("my_node_modules", true));

        assert!(exclude.excludes(".gitignore", false));
        assert!(exclude.excludes("packages/vendor/.gitignore", false));
        assert!(!exclude.excludes("plate.typ", false));
    }

    #[test]
    fn patterns_read_as_a_root_gitignore() {
        let exclude = QuillExclude::new(&[
            "*.pdf",
            "/notes.md",
            "drafts/",
            "!keep.pdf",
            "Quill.yaml",
            "!out",
        ])
        .unwrap();

        assert_eq!(exclude.pattern_excluding("paper.pdf", false), Some("*.pdf"));
        assert!(exclude.excludes("assets/deep/paper.pdf", false));
        assert!(!exclude.excludes("keep.pdf", false));
        assert!(exclude.excludes("notes.md", false));
        assert!(!exclude.excludes("docs/notes.md", false));
        assert!(exclude.excludes("drafts", true));
        assert!(exclude.excludes("drafts/one.typ", false));
        assert!(!exclude.excludes("drafts", false));

        assert!(!exclude.excludes("Quill.yaml", false));
        assert!(exclude.excludes("out/paper.pdf", false));
        assert_eq!(exclude.pattern_excluding("out/x.typ", false), None);
    }

    #[test]
    fn a_pattern_the_matcher_refuses_names_itself() {
        let refused = QuillExclude::new(&["*.pdf", "a{b", " "]).unwrap_err();
        assert_eq!(refused.len(), 2);
        assert!(
            refused
                .iter()
                .all(|d| d.code.as_deref() == Some("quill::invalid_exclude"))
        );
    }

    #[test]
    fn a_manifest_is_read_leniently() {
        let exclude =
            QuillExclude::of_manifest("quill:\n  exclude: [\"*.mp4\", 3, \"a{b\"]\nschema: [");
        assert!(!exclude.excludes("clip.mp4", false));

        let exclude = QuillExclude::of_manifest("quill:\n  exclude: [\"*.mp4\", 3, \"a{b\"]\n");
        assert!(exclude.excludes("clip.mp4", false));
        assert!(!exclude.excludes("plate.typ", false));
    }
}
