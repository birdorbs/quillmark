---
title: "Build a quill with Claude Code"
description: "Turn example PDFs or a Typst template into a quill with the quillmark plugin for Claude Code, which renders and compares until the page matches."
sidebar:
  label: "With Claude Code"
---

Hand [Claude Code](https://claude.com/claude-code) a few documents you already have, and its `quillmark` plugin builds a quill, a document template, that prints them. Claude Code is Anthropic's coding assistant. It runs in a terminal and needs a Claude account.

Install the plugin from inside Claude Code:

```
/plugin marketplace add birdorbs/quillmark-js
/plugin install quillmark@quillmark
```

## From example PDFs

Run `/quillmark:make-quill`, or ask for a quill, and attach one to three examples as PDFs. The plugin writes `Quill.yaml` and the plate, then renders and compares until the page matches.

It measures each example and sorts its content into fixed text, fields and repeating parts. It asks once for what no example shows. It stops when the render is within 1 pt of the example, or after five rounds. Then it runs a strict `quillmark check` and reports what matches, what it substituted and what it guessed.

## From a Typst template

Run `/quillmark:wrap-typst`, and hand it the template's sources and example file. The plugin adopts the template into the quill unchanged, and the template's arguments become the form's fields. It follows [Wrap a Typst Template](wrapping-typst-templates.md): it renders the template as it is, writes the schema and the plate, and compares the two renders. It reports which fields are not click-to-edit, what the blank page prints, and any edit it made to the adopted copy.

## From a PDF form

Run `/quillmark:make-quill` and attach the form. The plugin keeps the form's own pages, makes a field for each of its boxes, and writes a [PDF form quill](acroform-backend.md).

## Next

The plugin's quill is an ordinary quill. Open it with `npx quillmark serve --watch --open`, change it as [Creating Quills](creating-quills.md) does, and [run the app](../app/index.md) over it.
