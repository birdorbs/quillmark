---
title: "Why Quillmark"
description: "What Quillmark is for, what it gives you over a Typst template, a Word template, HTML to PDF or a PDF library, what skills it takes, when it is the wrong tool, and how stable it is."
---

Quillmark is for documents with a set format and many writers: memos, letters, invoices, certificates, government forms. A quill, a document template, holds the format. Each document holds only content.

## What you get

- **Writers never touch layout.** A document is a few named fields and a body. The quill owns the fonts, the margins and the standard wording, and changing those means editing its Typst file.
- **One set of fields does three jobs.** The fields a quill declares check a document, draw the form and feed the page.
- **A form beside a live page.** [Quillmark App](../app/index.md) repaints the page as someone types, and a click on a word in the page lands in its field. [`@quillmark/svelte`](/embed/editor/) puts the same editor inside your own app.
- **The same page everywhere.** One engine renders in Rust, Python, JavaScript and the command line, in the browser or on a server. A quill carries its own fonts, and a render uses no network and no installed font.
- **Documents that keep rendering.** A document can pin the quill version it was written for, as in `letter@1.2`, so you can change the quill and keep the pages already written.
- **Your existing PDF forms.** A quill can fill in a [PDF form you already have](../quills/acroform-backend.md). Such a quill produces PDF only, and holds no formatted text.

## Compared with

| Instead of | The difference |
|---|---|
| A Typst template alone | Quillmark's layout is plain Typst. It adds what goes around a template: typed fields, checks, defaults, a form, and documents a writer fills in without knowing Typst. |
| A Word template or mail merge | Documents are text files that diff, validate and render with no Word installed. A quill with a Typst layout also exports a Word file, for someone who has to edit there. Edits made in Word do not come back into the document. |
| HTML to PDF | Pages are typeset, with real page breaks, footnotes and tagged PDF, and there is no browser to run. |
| A PDF library | Layout lives in a template and content in a document, where a PDF library puts both in code. |

## What it takes

| To | You need |
|---|---|
| Fill in a document | A browser. No code and no account |
| Make a template, or change its wording or layout | Someone who edits text files: YAML for the fields, [Typst](https://typst.app) for the page. There is no drag-and-drop designer. [Claude Code](../quills/claude-code.md) can build one from example PDFs |
| Fill in a PDF form you already have | YAML and no Typst. [A script](../quills/acroform-backend.md) makes the first version from a fillable PDF |
| Give a team the form | Node.js 22 to build it, and [any host that serves files](../app/deploy.mdx). Sign-in is your own proxy's job |
| Render from code | [Python, JavaScript or Rust](../integration/index.mdx), or any language over HTTP from a Node.js server you run |
| Put the form in your own app | A Svelte 5 developer. In another framework, you build the form yourself |

There is no licence fee.

## When it is the wrong tool

- A one-off document with a free layout is quicker in a word processor, or in Typst itself.
- A document whose body needs a template's own functions, theorems or drawings should stay a Typst project. A quill's body is Markdown, which has figures, citations and cross-references but none of these ([When to wrap, and when not to](../quills/wrapping-typst-templates.md#when-to-wrap-and-when-not-to)). [Typst to Word](https://quillmark.dev/typst-to-word/) still converts such a project.
- An app that needs accounts, approvals or electronic signatures built in. Quillmark has none: you add them around it.
- A project that cannot absorb breaking changes yet.

## Stability

Quillmark is pre-1.0: `Quill.yaml`, the document Markdown and every API can change in any release.

- A breaking release ships a [migration guide](https://github.com/birdorbs/quillmark/blob/main/docs/migrations/index.md).
- A released quill version never changes, and a document pinned to `1.2` keeps rendering on every `1.2.x` patch ([Quill Versioning](../quills/versioning.md)).
- Documents stored as [versioned JSON](../integration/index.mdx#store-documents) migrate forward on read. That format is guaranteed only from 1.0.

## In production

[TongueToQuill](https://tonguetoquill.com) runs on Quillmark: 150K+ documents exported for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

Quillmark is open source under Apache-2.0, maintained by [birdorbs](https://birdorbs.com/). The [Quickstart](quickstart.mdx) has a form on screen in two commands.
