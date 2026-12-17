---
title: "Why Quillmark"
description: "What Quillmark is for, what it gives you over a Typst template, a Word template, HTML to PDF or a PDF library, and when it is the wrong tool."
---

Quillmark is for documents with a set format and many writers: memos, letters, invoices, certificates, government forms. The quill holds the format; documents hold only content.

## What you get

- **Writers never touch layout.** A document is a few named fields and its body, written in Markdown, JSON or the editor. The quill owns the fonts, the margins and the numbering.
- **One set of fields does three jobs.** The fields a quill declares check a document, draw the form an editor shows, and feed the page.
- **The same page everywhere.** One engine sits behind the command line, Python, and JavaScript in the browser or on a server. A quill carries its own fonts, and a render reads no network and no installed font.
- **A live editor.** `@quillmark/svelte` puts the form beside the page, and a click on a word in the page lands in its field.
- **Versioned documents.** A stored document carries a version, so a later release can migrate it forward, and a quill is versioned too, so a document keeps rendering as the version it names. The stored format is guaranteed from 1.0.
- **Existing PDF forms.** The same documents fill the fields of a form you already have.

## In production

Quillmark powers [TongueToQuill](https://tonguetoquill.com): 150K+ documents exported for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Compared with

| Instead of | The difference |
|---|---|
| A Typst template alone | Quillmark's layout is plain Typst. It adds what goes around a template: typed fields, checks, defaults, an editor, and documents a writer fills in without knowing Typst. |
| A Word template or mail merge | Documents are text files that diff, validate and render with no Word installed. A quill still exports a Word file for someone who has to keep editing there, and so does a plain [Typst project](https://quillmark.dev/typst-to-word/). |
| HTML to PDF | Pages are typeset, with real page breaks, footnotes and tagged PDF, and there is no browser to run. |
| A PDF library | Layout lives in a template and content in a document, where a PDF library puts both in code. |

## When it is the wrong tool

- A one-off document with a free layout is quicker in a word processor, or in Typst itself.
- A paper, a thesis, or any document that needs citations, figure cross-references and numbered equations stays a Typst project. A quill's body is Markdown, which has no citations and no labels to cross-reference ([Wrap a Typst Template](../quills/wrapping-typst-templates.md#when-to-wrap-and-when-not-to)). To get such a project as a Word file, run `npx quillmark adopt main.typ` and then `npx quillmark render -f docx` in its folder, or use [Typst to Word](https://quillmark.dev/typst-to-word/).
- A project that cannot absorb breaking changes yet: Quillmark is pre-1.0. Its [stability statement](https://github.com/birdorbs/quillmark#status) says what a release can change, and each breaking release ships a migration guide.

[Quickstart](quickstart.mdx) has a form on screen in two commands.
