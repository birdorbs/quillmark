# Changelog

## v1.0.5 - 2026-12-19

- fix(docx): a header or footer paragraph takes the edges of the block around it (#2954)
- feat(docx): a page number printed in roman numerals or letters is a field in that format (#2953)
- fix(docx): a content-sized column takes room from a neighbour set to its far side
- fix(docx): a sticky block stays whole with what follows it
- feat(docx): header and footer lines are paragraphs
- fix(docx): a drawing in the top margin is anchored to the page
- fix(docx): a label a twip off its level's indent takes its own
- fix(docx): a list level names the face its number is printed in

## v1.0.4 - 2026-12-19

- **A page number the source prints from the page counter is a `PAGE` field, with no tag.** A header or footer number made by `counter(page).display()`, `here().page()`, `numbering(.., ..counter(page).get())` or a function of the same file that returns one counts in Word on every page, and `counter(page).final()` beside it is the page count. Other digits in that run, such as a date's, stay text, so `Page 1 · 1 Jul 2026` on a one-page document now has a field. A number reached another way, such as through a package's function that returns the bare value, still takes `pdf.artifact(kind: "page-number", ..)` or the text matching it had before (#2942).

## v1.0.3 - 2026-12-17

- **The Word file's properties come from the document.** Its title, author, description and keywords are the ones Typst's `document` sets (#2901).
- **`title()` takes Word's built-in `Title` style**, so Word's navigation and style gallery see it as the title; its direct formatting stays as it is (#2902).
- **A GIF keeps its own bytes, and an image the export redraws keeps its alt text** (#2903).
- **`qmdocx -` reads the Typst source from stdin.** An output path is required then, and `-` writes the `.docx` to stdout; the main file sits at the top of the project root, which is the current directory unless `--root` names another (#2904).
- **`docx::font_not_embedded` says how to embed the face**: a TrueType `.ttf` file of the family whose licence allows embedding, put before any other copy of it, or a Word font named for it with a `font` hint (#2910).

## v1.0.2 - 2026-12-17

- **A frozen page number is reported only where the export finds a page number.** `docx::page_number_frozen` fires where the export finds the page's number in a header or footer, as it does to write a `PAGE` field, and Word cannot count it. A date that holds the page's number, such as `1 Jul 2026 - 30 Sep 2026` on a one-page document, is no longer reported, and a number `pdf.artifact(kind: "page-number")` tags on a lone page is a field rather than a notice.

### Commits since quillmark-docx-v1.0.1

- fix(docx): report a frozen page number only where the export finds one (#2896)
- docs(site): the converter's drop hint and the star line read plainly (#2865)

## v1.0.1 - 2026-12-15

- **Installing `qmdocx` without cargo.** One-line install scripts for macOS, Linux and Windows, a Homebrew formula and a Scoop manifest in `birdorbs/homebrew-tap` and a `.sha256` beside each release archive.

### Commits since quillmark-docx-v1.0.0

- docs: show Typst to Word on the README's first screen
- ci(release): no Intel Mac build for qmdocx or qmcli
- docs(site): Convert Typst to Word leads with qmdocx
- feat(docx): install qmdocx without cargo

## v1.0.0 - 2026-12-14

The first release on the crate's own version line, and the first to hold the Typst reader. From this release the crate follows semver for the contract its README names.

- **Typst to Word.** `from_typst::export` takes a compiled Typst document and the `World` it was compiled from, and returns an `Export`: the `.docx` bytes with a notice for each thing the Word file carries less of. `Options` and `Export` sit at the crate root, where a reader for another source can share them. `from_typst::HINTS_TYP` is the Typst module a document imports to mark structure Typst does not tag. The crate builds against Typst 0.15.
- **`qmdocx`.** A command that writes a `.typ` file as a `.docx`, with `typst compile`'s flags and package downloads. It is the `quillmark-docx-cli` crate, released with this one at the same version, with prebuilt binaries on the GitHub Release.

### Moving from 0.150

- The `typst` feature is on by default. A build of the writer alone sets `default-features = false`.
- `layout`, `lower`, `model`, `math`, `link`, `validate`, `notice::Tally` and `write_docx` are hidden from the documentation and outside the contract. They change in a minor release, so a caller that builds a `LayoutDoc` or a `model::Document` itself requires the crate by a tilde range, as `~1.0`.
- `layout::Notice` is `notice::Notice`, and is `#[non_exhaustive]`. The old path still names it.

### Commits since v0.150.0

- fix(docx): qmdocx release safety and review fixes
- refactor(docx): Options and Export at the crate root; qmdocx reads only .typ
- feat(docx): qmdocx, the Typst-to-Word command, released with the writer
- feat(docx)!: the crate's contract is the Typst export, on by default, and the writer is hidden
- ci(release): quillmark-docx is released on its own version line
- refactor(docx): the probes module is private, and the probe check compiles through one hidden function
- refactor(docx): the standalone crate speaks of documents, not quills, and the backend drops two unused dependencies
- feat(docx): quillmark-docx exports a compiled Typst document to Word without Quillmark, behind its typst feature

## v0.150.0 and earlier

Released in lockstep with Quillmark, at its version. Their notes are in [Quillmark's changelog](../../CHANGELOG.md), under the `docx` scope.
