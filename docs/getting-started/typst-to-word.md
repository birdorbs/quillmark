---
title: "Convert Typst to Word"
description: "Turn a Typst file into a Word file you can keep editing, in one command: headings, lists, tables, footnotes, equations and page numbers as Word's own."
head:
  - tag: meta
    attrs:
      property: og:image
      content: https://quillmark.dev/assets/typst-to-word-og.png
  - tag: meta
    attrs:
      property: og:image:alt
      content: "Page 1 of Typst's charged-ieee paper template open as a .docx in Microsoft Word, with Typst, the Quillmark logo and Word across its abstract."
---

Typst has no Word export. `qmdocx` compiles a Typst file with Typst itself, then lays the compiled document out as a `.docx` that Word edits as its own: headings in heading styles, numbered lists Word counts, tables, footnotes, editable equations, cross-references as links, and page numbers as fields. Your project stays as you wrote it.

## One command

Install `qmdocx` on macOS or Linux with:

```sh
curl -fsSL https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.sh | sh
```

On Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.ps1 | iex"
```

Homebrew, Scoop and cargo work too, as the [README](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx-cli#installation) shows. Then, in your project:

```sh
qmdocx main.typ
```

It writes `main.docx` beside the source. It reads your installed fonts and downloads each `@preview` package as `typst compile` does, and its flags are `typst compile`'s: `--root`, `--input`, `--font-path` and the rest, which its [README](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx-cli) lists.

## What you get in Word

The Word file holds the PDF's text, and its structure as Word's own:

- paragraphs with their indents and spacing, headings in heading styles, and lists Word counts;
- tables, footnotes, links, and cross-references as links to their targets;
- headers and footers, page numbers as fields, sections and columns;
- a table of contents Word can update;
- equations in Word's equation editor.

Word decides where its own lines and pages break, as in any document typed in Word, so a page that is full in the PDF can spill onto the next. Placed content, a `place` or a drawn shape, stays where the PDF puts it, anchored to the page.

A face with a metric-compatible Word face is named as that face, so TeX Gyre Termes sets as Times New Roman and Carlito as Calibri on any machine. Any other face is embedded in the Word file.

## When something comes out wrong

What Word can hold only as a picture or as frozen text, or not at all, prints a notice naming it:

```
notice: 1 equation(s), curve(s), gradient(s), vector image(s), or rotated, mirrored or clipped group(s) are carried as pictures (docx::rasterized)
```

The [`docx::` codes](../reference/diagnostic-codes.md#docx) say what each one leaves out and what to change.

Word structure comes from the tags Typst leaves in the document. A list a template draws itself, with no `list` or `enum`, has none, and comes out as plain paragraphs. A hint marks it: `#import "hints.typ"` beside your main file, and the [hints](https://docs.rs/quillmark-docx/latest/quillmark_docx/#hints) say which one fits.

A file that still comes out wrong is worth an issue from the [Word export form](https://github.com/birdorbs/quillmark/issues/new?template=word-export.yml), with the `.typ` that shows it.

## Other converters

Pandoc's Typst reader, Typlite and typ2docx also turn Typst into Word, each with its own aims. [typst-to-word-bench](https://github.com/birdorbs/typst-to-word-bench) runs them all on the same Typst projects and says what each keeps. It is maintained by Quillmark's authors, and its README says how it keeps that fair.

## Next

- A Rust program that compiles Typst itself gets the same Word file from the [`quillmark-docx`](https://docs.rs/quillmark-docx) crate.
- If other people fill in your template, [Wrap a Typst Template](../quills/wrapping-typst-templates.md) turns its arguments into a form beside a live page, and each document they fill in renders to PDF or Word.
