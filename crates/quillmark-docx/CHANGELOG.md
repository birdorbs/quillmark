# Changelog

## v1.2.3 - 2026-12-30

- **A column sized to its content holds its figures on one line.** In a font whose figures are proportional, a value such as `$186,400` broke before its last digit in Word (#3177).
- **A drawing in a block above a table that opens the page stays on that page**, where a letterhead over a long table landed on page 2 (#3176).
- **A list marker set left of the text edge hangs there**, where a list with a negative indent lost its hang and the marker stuck to the text (#3175).
- **A table row whose filled cells each hold one unbreakable block is not split across pages** (#3174).

## v1.2.2 - 2026-12-27

- **Symbols such as ■ ▲ ● ✓ keep the document's font in LibreOffice** set to Japanese or Chinese, where they fell back to another font or printed as boxes. A run names its font for East Asian text too (#3144).

## v1.2.1 - 2026-12-26

Nothing to change on upgrade: the writer and its notices are as they were in 1.2.0.

- **The README is shorter**, and says which Typst each major builds against under Versions (#3029, #3035).

## v1.2.0 - 2026-12-23

- **`docx::font_weight_flattened` says when a weight is lost.** Word holds a regular and a bold of each font, so text in another weight, such as light or medium, is shown in one of them, and nothing said so (#3015).
- **Notices read plainly.** Each names the one thing it is about and says what Word shows for it, as "Page 1: `v(1fr)` has no Word equivalent, so what it pushed down moves up." `docx::rasterized` and `docx::picture_failed` are raised once for each kind of content. The codes are unchanged (#3015).
- **`qmdocx` prints `warning:`** where it printed `notice:`, and `-h` and `--help` print one short text (#3015).

### For a caller that builds the layout

- `layout::FontFace` has `weights`, the weights text is drawn in under the face, its own first.
- `notice::Code` has `FontWeightFlattened`.

## v1.1.0 - 2026-12-23

- **Footnotes count in Word as the document prints them.** A note set with `footnote(numbering: "*")` is counted in Word's `*`, `†`, `‡`, `§` format, and notes whose count restarts on each page restart in Word too, so a note added in Word takes the next mark. A note whose mark Word would not count for it, as one numbered apart from the rest, keeps its mark as printed text, Word numbers the others past it, and `docx::footnote_frozen` reports it. A document with no footnotes keeps Word's own count (#2995).
- **A footnote of more than one paragraph prints its number once**, where its first paragraph also carried the number as text beside Word's (#2980).
- **Every link target in a paragraph has its bookmark.** Two or more targets that fall in one paragraph each keep their own, where all but one link went nowhere, and the bookmarks are named in the order the links stand, so two exports of one document match (#2995).
- **A lettered list Word would count otherwise is printed.** Word counts `z, aa, bb` where Typst counts `z, aa, ab`, so a lettered list that reaches its 28th number keeps its numbers as text, under `docx::list_marker_replaced` (#2995).
- **Content aligned in a cell keeps the Word file's structure.** The pad a cell lays its inset out with no longer moves the document's ink, which dropped every probe, and with them margins, columns, alignment and tables. Where a document's own `pad` or `columns` alone in a taller box or cell moves it, the export drops the probes around blocks, then all but the page's, before it drops them all, and `docx::probes_disabled` names which were dropped. Each of those steps is one more compile, so a document whose probes move its ink compiles up to three times past its own (#2980).
- **`qmdocx a.typ b.typ` is refused** with exit code 2, where a shell's `*.typ` over two sources wrote the Word file over the second (#2977).

### For a caller that builds the layout or the model

- `layout::Node.bookmark` is `bookmarks`, a list.
- `model::Document` has `footnote_count`, a `model::FootnoteCount`, and `model::Footnote` has `mark`. `model::NumFormat` has `Chicago`.

## v1.0.5 - 2026-12-19

- **A list level names the font its number is printed in.** Each level of a list's numbering carries the face, size and colour of its label, so Word, Pages and LibreOffice print the number in the document's font, where each fell back to one of its own. A label Typst underlines is underlined under its number and not the spaces after it (#2952).
- **A label a twip off its level's indent takes its own.** A numbered paragraph sits where Typst set it, where a tolerance left one half a point off its level, and a tenth paragraph's wider number further (#2952).
- **Header and footer lines are paragraphs.** A header or footer that is nothing but lines of text within the side margins is written as Word paragraphs, at the distance from the page's edge that `w:header` and `w:footer` set, where each line was a text box. A paragraph in a block or a pad takes its edges as indents, as one in the body does. Any other header or footer is text boxes placed as before (#2952, #2954).
- **A page number printed in roman numerals or letters is a field in that format.** `counter(page).display("i")` in a header or footer is `PAGE \* roman`, and the page count beside it `NUMPAGES \* roman`, on one section, where each page kept its number as text in a section of its own (#2953).
- **A drawing in the top margin is anchored to the page.** A box placed above a page's first paragraph, such as a letterhead, keeps its place in an importer that drops one anchored to that paragraph, as Apple's does (#2952).
- **A sticky block stays whole with what follows it.** `block(sticky: true)` keeps its lines together and with the next paragraph, as Typst moves it whole to the next page (#2952).
- **A content-sized column takes room from a neighbour set to its far side**, so a line Typst fits beside it no longer wraps in Word (#2952).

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
