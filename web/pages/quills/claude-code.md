---
title: Build a Quill with Claude Code
description: 'Turn one to three example documents into a quillmark quill with the quillmark plugin for Claude Code, which measures the examples and compares each render against them.'
---

The `quillmark` plugin for [Claude Code](https://claude.com/claude-code) builds a quill from documents you already have. Hand it one to three examples as PDFs, and an optional style guide, and it writes the `Quill.yaml` and the Typst plate, then renders and compares until the page matches.

It builds Typst quills. A fillable PDF form is the [PDF form backend](/quills/acroform-backend/)'s, which the plugin does not cover.

## Install

```
/plugin install quillmark --marketplace birdorbs/quillmark-js
```

Then ask for a quill and attach the examples, or run `/quillmark:create-quill`.

## What it does

1. Works in a quiver, and starts one with `npx quillkit@latest init` where there is none.
2. Measures each example: fonts, margins, and every line and image in points.
3. Sorts the content into fixed text, fields, repeating parts and the body. What differs between two examples is a field.
4. Asks once, for what no example shows: which parts are optional, which values are the same for every document from your office, and how a writer enters what could be typed two ways.
5. Writes the schema, then the plate, and loops: render, compare with the first example, fix. It stops inside 1 pt, or after five rounds.
6. Renders the blank document, a minimal one, one that runs to a second page, and each further example.
7. Runs `quillkit check --strict`, and reports what matches, what it substituted and what it guessed.

After that it stays for changes: each one is edited, rendered and compared again before it is called done.

## Where its instructions live

The plugin holds the method. The commands, two reference pages and the PDF-measuring scripts it follows ship inside `quillkit` under `skill/`, so they match the quillkit your quiver pins. Upgrading quillkit upgrades them.

[quillkit & studio](/quills/quillkit/) covers the tool the plugin drives, and [Creating Quills](/quills/creating-quills/) the files it writes.
