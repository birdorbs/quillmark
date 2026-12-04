---
title: "Why Quillmark"
description: "What Quillmark is for, what it gives you over a Typst template, a Word template, HTML to PDF or a PDF library, and when it is the wrong tool."
---

Quillmark is for documents with a set format and many writers: memos, letters, invoices, certificates, government forms. The format lives in a quill, and every document is its content alone.

## What you get

- **Writers never touch layout.** A document is a few named fields and its body, written in Markdown, JSON or the editor. The quill owns the fonts, the margins and the numbering.
- **One set of fields does four jobs.** The fields a quill declares check a document, draw the form an editor shows, give a model the JSON Schema it writes against, and feed the page.
- **The same page everywhere.** One engine sits behind the command line, Python, and JavaScript in the browser or on a server. A quill carries its own fonts, and a render reads no network and no installed font.
- **A live editor.** `@quillmark/svelte` puts the form beside the page, and a click on a word in the page lands in its field.
- **Documents that last.** A stored document carries a version and later releases read it. A quill is versioned too, so a document keeps rendering as the version it names.
- **Existing PDF forms.** The same documents fill the fields of a form you already have.

## Compared with

| Instead of | The difference |
|---|---|
| A Typst template alone | Quillmark's layout is plain Typst. It adds what goes around a template: typed fields, checks, defaults, an editor, and documents a writer fills in without knowing Typst. |
| A Word template or mail merge | Documents are text files that diff, validate and render with no Word installed. A quill still exports a Word file for someone who has to keep editing there. |
| HTML to PDF | Pages are typeset, with real page breaks, footnotes and tagged PDF, and there is no browser to run. |
| A PDF library | Layout lives in a template and content in a document, where a PDF library puts both in code. |

## When it is the wrong tool

- A one-off document with a free layout is quicker in a word processor, or in Typst itself.
- Quillmark's [stability statement](https://github.com/birdorbs/quillmark#status) says what a release can change, and each breaking release ships a migration guide.

[Quickstart](quickstart.mdx) renders a first PDF in a few minutes.
