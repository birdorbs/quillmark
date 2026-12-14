# Changelog

## Unreleased

The first release on the crate's own version line, and the first to hold the Typst reader. From this release the crate follows semver for the contract its README names.

- **Typst to Word.** `from_typst::export` takes a compiled Typst document and the `World` it was compiled from, and returns an `Export`: the `.docx` bytes with a notice for each thing the Word file carries less of. `Options` and `Export` sit at the crate root, where a reader for another source can share them. `from_typst::HINTS_TYP` is the Typst module a document imports to mark structure Typst does not tag. The crate builds against Typst 0.15.
- **`qmdocx`.** A command that writes a `.typ` file as a `.docx`, with `typst compile`'s flags and package downloads. It is the `quillmark-docx-cli` crate, released with this one at the same version, with prebuilt binaries on the GitHub Release.

### Moving from 0.150

- The `typst` feature is on by default. A build of the writer alone sets `default-features = false`.
- `layout`, `lower`, `model`, `math`, `link`, `validate`, `notice::Tally` and `write_docx` are hidden from the documentation and outside the contract. They change in a minor release, so a caller that builds a `LayoutDoc` or a `model::Document` itself requires the crate by a tilde range, as `~1.0`.
- `layout::Notice` is `notice::Notice`, and is `#[non_exhaustive]`. The old path still names it.

## v0.150.0 and earlier

Released in lockstep with Quillmark, at its version. Their notes are in [Quillmark's changelog](../../CHANGELOG.md), under the `docx` scope.
