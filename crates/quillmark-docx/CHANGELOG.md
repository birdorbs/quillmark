# Changelog

## v1.0.0 - 2026-12-14

The first release on the crate's own version line, and the first to hold the Typst reader. From this release the crate follows semver for the contract its README names.

- **Typst to Word.** `from_typst::export` takes a compiled Typst document and the `World` it was compiled from, and returns the `.docx` bytes with a notice for each thing the Word file carries less of. `from_typst::HINTS_TYP` is the Typst module a document imports to mark structure Typst does not tag. The crate builds against Typst 0.15.
- **`typst2docx` example.** A `.typ` file written as a `.docx`, with a `World` over a directory.

### Moving from 0.150

- The `typst` feature is on by default. A build of the writer alone sets `default-features = false`.
- `layout`, `lower`, `model`, `math`, `link`, `validate`, `notice::Tally` and `write_docx` are hidden from the documentation and outside the contract. They change in a minor release, so a caller that builds a `LayoutDoc` or a `model::Document` itself requires the crate by a tilde range, as `~1.0`.
- `layout::Notice` is `notice::Notice`, and is `#[non_exhaustive]`. The old path still names it.

### Commits since v0.150.0

- feat(docx)!: the crate's contract is the Typst export, on by default, and the writer is hidden
- ci(release): quillmark-docx is released on its own version line
- refactor(docx): the probes module is private, and the probe check compiles through one hidden function
- refactor(docx): the standalone crate speaks of documents, not quills, and the backend drops two unused dependencies
- feat(docx): quillmark-docx exports a compiled Typst document to Word without Quillmark, behind its typst feature

## v0.150.0 and earlier

Released in lockstep with Quillmark, at its version. Their notes are in [Quillmark's changelog](../../CHANGELOG.md), under the `docx` scope.
