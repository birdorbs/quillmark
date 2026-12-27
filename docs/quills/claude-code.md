---
title: "Build a quill with Claude Code"
description: "Turn an idea, example PDFs or a Typst template into a quill with the quillmark plugin for Claude Code, which renders and looks until the page is right."
sidebar:
  label: "With Claude Code"
---

The `quillmark` plugin for [Claude Code](https://claude.com/claude-code), Anthropic's coding assistant, builds a quill from documents you already have, or designs a new one with you. Install it from inside Claude Code, which needs a Claude account:

```
/plugin marketplace add birdorbs/quillmark-js
/plugin install quillmark@quillmark
```

## From example PDFs

Run `/quillmark:make-quill`, or ask for a quill, and attach one to three examples as PDFs. The plugin writes `Quill.yaml` and the plate, then renders and compares until the page matches.

It asks you once for what no example shows, such as which parts are optional. At the end it reports what matches, what it substituted and what it guessed.

## From an idea

Run `/quillmark:design-quill` and say what the document is for. The plugin asks once about who fills it in and who reads it, then shows you two or three rough designs of the same example document. Pick one, and it refines the page with you.

## From a Typst template

Run `/quillmark:wrap-typst`, and hand it the template's sources and example file. The plugin adopts the template into the quill unchanged, and the template's arguments become the editor's fields. It follows [Wrap a Typst template](wrapping-typst-templates.md), and reports which fields are not click-to-edit, what the blank page prints, and any edit it made to the adopted copy.

## From a PDF form

Run `/quillmark:make-quill` and attach the form. The plugin keeps the form's own pages, makes a field for each of its boxes, and writes a [PDF form quill](acroform-backend.md).

## Next

The plugin's quill is an ordinary quill. Open it with `npx quillmark serve --watch --open`, change it as [Create a quill](creating-quills.md) does, and [run the app](../app/index.md) over it.
