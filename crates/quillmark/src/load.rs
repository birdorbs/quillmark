//! Filesystem loading for quills, kept here so fs access stays out of the
//! fs-agnostic core.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::path::{Path, PathBuf};

use quillmark_core::{
    error::RenderError,
    quill::{
        BUNDLE_EXTENSION, FileTreeNode, MAX_BUNDLE_BYTES, MAX_BUNDLE_ENTRIES,
        MAX_BUNDLE_FILE_BYTES, Quill, QuillExclude,
    },
};

/// Load a quill from a filesystem directory, skipping what [`QuillExclude`]
/// leaves out, or from a `.quill` bundle file, read whole as
/// [`Quill::from_bundle`] reads it.
///
/// A pure config load: the declared backend is resolved later, at render time.
/// For an in-memory tree, call [`Quill::from_tree`]. Advisory diagnostics ride
/// the quill, readable from [`Quill::warnings`].
pub fn quill_from_path<P: AsRef<Path>>(path: P) -> Result<Quill, RenderError> {
    let path = path.as_ref();
    let load_failed = |e: &dyn std::fmt::Display| {
        RenderError::coded("quill::load_failed", format!("Failed to load quill: {e}"))
    };
    if is_bundle_file(path) {
        let bytes = std::fs::read(path).map_err(|e| load_failed(&e))?;
        return Quill::from_bundle(&bytes).map_err(RenderError::new);
    }
    let tree = tree_from_path(path).map_err(|e| load_failed(&e))?;
    Quill::from_tree(tree).map_err(RenderError::new)
}

fn is_bundle_file(path: &Path) -> bool {
    path.is_file() && path.extension().is_some_and(|e| e == BUNDLE_EXTENSION)
}

/// Walk a filesystem path into an in-memory [`FileTreeNode`], for a caller that
/// wants to edit the tree before [`Quill::from_tree`] reads it. Skips what
/// [`QuillExclude`] leaves out, by the root `Quill.yaml`'s `quill.exclude`, so an
/// excluded file is never read. Refuses a tree over the `.quill` bundle budget,
/// naming the file that crosses it: a quill on disk is what a bundle can carry.
pub fn tree_from_path<P: AsRef<Path>>(
    path: P,
) -> Result<FileTreeNode, Box<dyn StdError + Send + Sync>> {
    let path = path.as_ref();
    // The root is the one directory whose absence is the caller's mistake
    // rather than a walk detail: unchecked, a typo'd path walks to an empty
    // tree and fails as `Quill.yaml not found in file tree`.
    if !path.is_dir() {
        if path.is_file() {
            return Err(format!(
                "Quill path is a file, not a directory: {}. A quill is the directory \
                 holding Quill.yaml, or a .quill bundle of it.",
                path.display()
            )
            .into());
        }
        return Err(format!("Quill directory not found: {}", path.display()).into());
    }

    let exclude = std::fs::read_to_string(path.join("Quill.yaml"))
        .map(|yaml| QuillExclude::of_manifest(&yaml))
        .unwrap_or_default();
    let mut walk = Walk {
        root: path,
        exclude,
        entries: 0,
        bytes: 0,
    };
    walk.dir(path)
}

struct Walk<'a> {
    root: &'a Path,
    exclude: QuillExclude,
    entries: usize,
    bytes: u64,
}

impl Walk<'_> {
    fn dir(&mut self, dir: &Path) -> Result<FileTreeNode, Box<dyn StdError + Send + Sync>> {
        let mut files = HashMap::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let relative: PathBuf = path
                .strip_prefix(self.root)
                .map_err(|e| format!("Failed to get relative path: {}", e))?
                .to_path_buf();

            let filename = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| format!("Invalid filename: {}", path.display()))?
                .to_string();

            // symlink_metadata, so a crafted bundle cannot point a symlink at a
            // sensitive host file and pull it into the tree the backend reads.
            let meta = std::fs::symlink_metadata(&path)
                .map_err(|e| format!("Failed to stat '{}': {}", path.display(), e))?;
            let file_type = meta.file_type();
            if file_type.is_symlink() || self.exclude.excludes(&relative, file_type.is_dir()) {
                continue;
            }

            if file_type.is_file() {
                self.entries += 1;
                self.bytes += meta.len();
                let over = if meta.len() > MAX_BUNDLE_FILE_BYTES {
                    Some(format!(
                        "over the {} MiB one file may be",
                        MAX_BUNDLE_FILE_BYTES >> 20
                    ))
                } else if self.bytes > MAX_BUNDLE_BYTES {
                    Some(format!(
                        "past the {} MiB a quill may hold in all",
                        MAX_BUNDLE_BYTES >> 20
                    ))
                } else if self.entries > MAX_BUNDLE_ENTRIES {
                    Some(format!(
                        "past the {MAX_BUNDLE_ENTRIES} files a quill may hold"
                    ))
                } else {
                    None
                };
                if let Some(over) = over {
                    return Err(format!(
                        "'{}' is {} MiB, {over}: if it is not part of the quill, list it under \
                         quill.exclude in Quill.yaml",
                        relative.display(),
                        meta.len().div_ceil(1 << 20)
                    )
                    .into());
                }
                let contents = std::fs::read(&path)
                    .map_err(|e| format!("Failed to read file '{}': {}", path.display(), e))?;
                files.insert(filename, FileTreeNode::File { contents });
            } else if file_type.is_dir() {
                files.insert(filename, self.dir(&path)?);
            }
        }
        Ok(FileTreeNode::Directory { files })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn load_dir_skips_symlinks() {
        use std::io::Write;

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        let mut f = std::fs::File::create(root.join("real.txt")).unwrap();
        f.write_all(b"ok").unwrap();

        let secret = dir.path().join("secret.txt");
        std::fs::write(&secret, b"TOPSECRET").unwrap();
        std::os::unix::fs::symlink(&secret, root.join("leak.txt")).unwrap();

        let tree = tree_from_path(root).unwrap();
        assert!(tree.get_file("leak.txt").is_none());
        assert_eq!(tree.get_file("real.txt"), Some(&b"ok"[..]));
    }

    #[test]
    fn the_walk_skips_what_the_quill_excludes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        std::fs::write(root.join("Quill.yaml"), b"quill:\n  exclude: [\"*.mp4\"]\n").unwrap();
        // Sparse, so the test writes no 600 MiB: the walk must never read it.
        std::fs::File::create(root.join("clip.mp4"))
            .unwrap()
            .set_len(600 << 20)
            .unwrap();
        std::fs::create_dir(root.join("out")).unwrap();
        std::fs::write(root.join("out/paper.pdf"), b"drop").unwrap();
        std::fs::write(root.join(".gitignore"), b"drop").unwrap();
        std::fs::create_dir_all(root.join("target/debug")).unwrap();
        std::fs::write(root.join("target/debug/build.log"), b"drop").unwrap();
        std::fs::create_dir(root.join("nested")).unwrap();
        std::fs::write(root.join("nested/plate.typ"), b"keep").unwrap();

        let tree = tree_from_path(root).unwrap();
        assert!(tree.get_file(".gitignore").is_none());
        assert!(tree.get_file("clip.mp4").is_none());
        assert!(tree.get_file("out/paper.pdf").is_none());
        assert!(tree.get_file("target/debug/build.log").is_none());
        assert_eq!(tree.get_file("nested/plate.typ"), Some(&b"keep"[..]));
    }

    #[test]
    fn a_file_over_the_bundle_budget_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("media")).unwrap();
        std::fs::File::create(root.join("media/clip.mp4"))
            .unwrap()
            .set_len(600 << 20)
            .unwrap();

        let refused = tree_from_path(root).unwrap_err().to_string();
        assert!(refused.contains("media/clip.mp4"), "{refused}");
        assert!(refused.contains("quill.exclude"), "{refused}");
    }

    #[test]
    fn a_quill_file_loads_the_quill_its_directory_does() {
        let from_dir = quill_from_path(quillmark_fixtures::quills_path("probity_memo")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("probity_memo.quill");
        std::fs::write(&file, from_dir.to_bundle().unwrap()).unwrap();

        assert_eq!(
            quill_from_path(&file).unwrap().to_tree(),
            from_dir.to_tree()
        );

        let zip = dir.path().join("probity_memo.zip");
        std::fs::rename(&file, &zip).unwrap();
        let refused = quill_from_path(&zip).unwrap_err();
        assert_eq!(
            refused.diagnostics()[0].code.as_deref(),
            Some("quill::load_failed")
        );
    }
}
