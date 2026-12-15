---
title: "Convert Typst to Word"
description: "Turn a Typst project into a Word file you can keep editing: two commands, with headings, lists, tables, footnotes, equations and page numbers as Word's own."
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

Typst has no Word export. Quillmark compiles a Typst project with Typst itself, then lays the compiled document out as a `.docx` that Word edits as its own: headings in heading styles, numbered lists Word counts, tables, footnotes, editable equations, cross-references as links, and page numbers as fields. The Typst project stays as you wrote it.

## Two commands

From the directory holding your project's main file, with Node.js 22 or later:

```sh
npx quillmark adopt main.typ
npx quillmark render -f docx
```

The Word file is `out/<name>.docx`, named after the directory. Leave out `-f docx` for the PDF, drawn by the same compile. After you edit the Typst, run `render` again; `adopt` is needed once.

## One command, without Node.js

`qmdocx` runs the same export as a single program, with no quill and nothing written beside your project. Install it on macOS or Linux with:

```sh
curl -fsSL https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.sh | sh
```

On Windows, run `powershell -ExecutionPolicy ByPass -c "irm https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.ps1 | iex"`. Homebrew, Scoop and cargo work too, as the [README](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx-cli#installation) shows. Then:

```sh
qmdocx main.typ
```

It writes `main.docx` beside the source. It reads your installed fonts and downloads each `@preview` package as `typst compile` does, and its flags follow `typst compile`'s: `--root`, `--input`, `--font-path`. Its [README](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx-cli) lists each one.

## A template from Typst Universe

Name a template on [Typst Universe](https://typst.app/universe/) and `adopt` lays its example project in a new directory:

```sh
npx quillmark adopt @preview/charged-ieee
npx quillmark render charged_ieee -f docx
```

## What adopt does

`adopt` turns the directory into a quill, Quillmark's unit of a document format, with no fields: it writes a `Quill.yaml` naming your main file, and nothing in the project changes. A render reads no network and no installed font, so `adopt` gathers what the project needs beside it:

- each `@preview` package the project imports, and each of theirs, into `packages/`, printing each package's licence;
- the fonts the Typst CLI carries, where the project sets text in them, into `assets/fonts/` with their licence texts.

A font of your own, one installed on your system, is not read: `adopt` names the family, and its files go in `assets/fonts/`. Run `npx quillmark adopt` again, with no file, after the project imports another package or sets text in another Typst face; it fetches only what is missing.

## What carries over

The Word file holds the PDF's text, and its structure as Word's own: paragraphs and their indents and spacing, headings, lists, tables, links, footnotes, headers and footers, page numbers, sections, columns, a table of contents Word can update, and equations in Word's equation editor. Word decides where its own lines and pages break, as in any document typed in Word, so a page that is full in the PDF can spill onto the next.

Placed content, a `place` or a drawn shape, stays where the PDF puts it, anchored to the page. [Word](../quills/typst-backend.md#word) on the Typst backend page lists everything that carries over and what is known to differ.

## Read the warnings

What Word can hold only as a picture or as frozen text, or not at all, prints a `docx::` warning naming it:

```
[WARN] 1 equation(s), curve(s), gradient(s), vector image(s), or rotated, mirrored or clipped group(s) are carried as pictures (docx::rasterized)
```

So the warnings say where the Word file carries less than the PDF shows. `qmdocx` prints the same ones as `notice:` lines. The [`docx::` codes](../reference/diagnostic-codes.md#docx) say what each one leaves out and what to change. Add `--json` to `render` for every warning with the pages it touches.

## Fonts in Word

A face with a metric-compatible Word face is named as that face, so it sets at the PDF's widths on any machine: TeX Gyre Termes as Times New Roman, TeX Gyre Heros as Arial, Carlito as Calibri, and the others [Word](../quills/typst-backend.md#word) lists. Any other face is embedded in the Word file, so Word sets it where it is not installed. Word for Mac draws bold and italic from an embedded regular face until the font is installed.

## Next

- If other people fill in your template, [Wrap a Typst Template](../quills/wrapping-typst-templates.md) turns its arguments into a form beside a live page, and each document they fill in renders to PDF or Word.
- A Rust project that compiles Typst itself gets the same Word file from the [`quillmark-docx`](https://docs.rs/quillmark-docx) crate, without Quillmark.
- The [quillmark CLI README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#adopting-a-typst-project) has every option of `adopt` and `render`.
