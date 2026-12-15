---
title: "The quillmark CLI"
description: "Create, check and pack quills with the quillmark CLI, watch a quill's form and page repaint as you edit, and build a quill from example PDFs with Claude Code."
sidebar:
  label: "The quillmark CLI"
---

`quillmark` makes quills and runs [Quillmark App](../app/index.md) over them. It creates a new quill, checks it, and packs it into a `.quill` file. `serve` runs the app, for the people who fill the quill in and, under `--watch`, for its author, and `build` writes it as a static site.

quillmark is the full CLI. The native [`qmcli`](../cli/reference.md) carries its `render` and `check` for CI scripts that don't run Node, and quillmark accepts every `qmcli` invocation with the same result.

The [quillmark README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#readme) is the reference for its verbs and their flags, and [Deploy](../app/deploy.mdx) puts the app where people reach it. [Creating Quills](creating-quills.md) walks through a first quill.

## Several quills

Several quills, or several versions of one, sit in one directory as `quills/<name>/<version>/`, where the name and version match what each `Quill.yaml` declares. quillmark's verbs take the directory holding `quills/` and act on every quill under it, and packed, the folder is a **quiver**: one index and a `.quill` per quill, which an app loads its quills from. [Quill Versioning](versioning.md) says when a change needs a new version directory.

## Watching as you edit

```sh
npx quillmark serve --watch --open
```

`serve --watch` is Quillmark App with the author's controls: it repaints whenever a file in the quill is saved, and includes drafts. It shows errors but fails nothing: `quillmark check` is the gate, and CI should run it.

It opens each quill on its example document: the quill filled in with every field's [`example:`](quill-yaml-reference.md#example). It also shows the blank document a new author starts from, downloads the page as a PDF, and shows the document's Markdown.

## Prettier

Prettier rewrites a card's `~~~` fence as a backtick fence, and a backtick fence opens no card, so a formatted document no longer parses. In a project that runs prettier, add a `.prettierignore` line for each directory holding quills or Quillmark documents:

```
quills/
```

## Build a quill with Claude Code

[Claude Code](https://claude.com/claude-code) is Anthropic's coding assistant, which runs in a terminal and needs a Claude account. Its `quillmark` plugin builds a Typst quill from documents you already have. Hand it one to three examples as PDFs and it writes the `Quill.yaml` and the plate, then renders and compares until the page matches.

```
/plugin marketplace add birdorbs/quillmark-js
/plugin install quillmark@quillmark
```

Then ask for a quill and attach the examples, or run `/quillmark:make-quill`. The plugin measures each example, sorts its content into fixed text, fields and repeating parts, asks once for what no example shows, and stops when the render is inside 1 pt of the example or after five rounds. It finishes with a strict `quillmark check` and reports what matches, what it substituted and what it guessed.

The plugin also wraps a Typst template you already have. Hand it the template's sources and example file, or run `/quillmark:wrap-typst`. The template is vendored into the quill unchanged and its arguments become the form's fields: [Wrap a Typst Template](wrapping-typst-templates.md) is the method it follows.
