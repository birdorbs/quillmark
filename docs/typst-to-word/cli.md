---
title: "Typst to Word on the command line"
description: "qmdocx converts Typst to Word from a terminal: a .docx with headings, lists, tables, footnotes, equations and page numbers as Word's own, for macOS, Linux and Windows."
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

To convert one file without installing anything, use the [online Typst to Word converter](https://quillmark.dev/typst-to-word/), which runs the same export in your browser.

`qmdocx` compiles a Typst document with Typst and writes a `.docx` that Word edits as its own: heading styles, numbered lists, tables, footnotes, editable equations, cross-references as links, and page numbers as fields.

![Left: page 1 of Typst's charged-ieee paper template as the PDF Typst compiles. Right: the same page open in Microsoft Word as the .docx qmdocx writes, in the same two columns with its headings, equation and figure.](../assets/gallery/typst-to-word.png)

## Install

macOS or Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.sh | sh
```

Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.ps1 | iex"
```

With Homebrew:

```sh
brew install birdorbs/tap/qmdocx
```

Scoop and cargo: see the [README](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx-cli#installation).

## Convert

```sh
qmdocx main.typ
```

It writes `main.docx`, and takes `typst compile`'s flags.

## What to expect

Word breaks its own lines and pages, so a full page in the PDF can spill onto the next. Placed content stays anchored to the page.

What Word can hold only as a picture or fixed text prints a notice; its [`docx::` code](../reference/diagnostic-codes.md#docx) says what to change. A list drawn by hand needs a [hint](https://docs.rs/quillmark-docx/latest/quillmark_docx/#hints) to become a Word list. Anything else that comes out wrong is worth an [issue](https://github.com/birdorbs/quillmark/issues/new?template=word-export.yml).

## Other converters

Pandoc, Typlite and typ2docx also convert Typst to Word. [typst-to-word-bench](https://github.com/birdorbs/typst-to-word-bench), which Quillmark's authors maintain, compares them on the same projects.

If other people fill in your template, [Quillmark](../quills/wrapping-typst-templates.md) turns it into a form that renders to PDF or Word.

Give us a star if this was useful: [birdorbs/quillmark](https://github.com/birdorbs/quillmark)
