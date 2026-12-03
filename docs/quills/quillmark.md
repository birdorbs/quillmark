---
title: "quillmark & studio"
description: "quillmark lays, checks and packs Quillmark quills, studio shows a quill's form beside its rendered page while you edit, and the Claude Code plugin builds a quill from example PDFs or a Typst template."
---

`quillmark` is the tool for writing quills. It lays a new quill, checks it, packs it into a `.quill` file, and opens **studio**, a browser page that puts a quill's form beside its rendered page.

quillmark is the full CLI. The native [`quillmark-cli`](../cli/reference.md) carries its `render` and `check` for CI scripts that don't run Node, and quillmark accepts every `quillmark-cli` invocation with the same result.

## Start

```sh
npx quillmark@latest init letter
cd letter
npx quillmark studio --open
```

`init` lays one starter quill, `letter/Quill.yaml` and `letter/plate.typ`, and installs nothing. [Creating Quills](creating-quills.md) walks through both files. quillmark needs Node.js 22 or later.

`@latest` asks for the newest release. Without it, `npx` may pick an older release that supports your Node version.

## The verbs

| Verb | What it does |
| --- | --- |
| `quillmark init [<dir>]` | lay a new quill, a letter, as `Quill.yaml` and `plate.typ` |
| `quillmark adopt <main.typ>` | make a Typst project, or a Typst Universe template with `-o`, a quill |
| `quillmark check [<quill>] [docs…]` | render each quill's empty, blank and example documents, or check documents against a quill, and fail on an error or on a warning the example draws |
| `quillmark render [<quill>] [doc.md]` | render one quill's example, its blank form or a document to a PDF, a Word file or PNGs, with no browser |
| `quillmark studio [target]` | open studio on the target, and repaint whenever a file in it is saved |
| `quillmark pack [target] [-o <file\|dir>]` | pack one quill into `<name>-<version>.quill` beside its directory, or a directory holding `quills/` into its packed set and index in the directory `-o` names |
| `quillmark build [target] [-o <dir>]` | write the studio site for the target into `dist/`, or into the directory `-o` names, which for a lone quill sits outside the quill |
| `quillmark preview` | serve the build in `dist/` the way a static host will |
| `quillmark docs [page]` | print the reference pages an agent reads while it writes a quill |

A target is a quill's directory, a `.quill` file, or a directory holding `quills/`. Studio watches a directory and shows a `.quill` file as it is. With no target, a verb acts on the quill or the `quills/` directory the working directory is in.

## Several quills

Several quills, or several versions of one, sit in one directory as `quills/<name>/<version>/`, where the name and version match what each `Quill.yaml` declares. The layout has no name and no file of its own. `check`, `studio`, `pack` and `build` take the directory holding `quills/` as their target and act on every quill under it. [Quill Versioning](versioning.md) says when a change needs a new version directory.

## The loop

1. Run `npx quillmark studio --open` in the quill's directory. Studio opens on the quill.
2. Edit `Quill.yaml` or `plate.typ`, and save. Studio reloads the quill and repaints the document you have open.
3. Run `npx quillmark check` before you commit, and in CI.

Studio is for looking: how the form reads, how the page looks, and where a click on the page lands. It shows errors but fails nothing. `quillmark check` is the check that passes or fails, and CI should run it.

Studio opens each quill on its example document: the quill filled in with every field's [`example:`](quill-yaml-reference.md#example). Its **Examples** switch shows the blank document a new author starts from instead. It can download the page as a PDF, and its **Edit source** view shows the document's Markdown.

`quillmark render` is the same look without a browser, for a script:

```sh
npx quillmark render -f png          # the example, one PNG per page
npx quillmark render --blank -f png  # the blank document
npx quillmark render draft.md        # a document of your own, as draft.pdf
```

## Prettier

Prettier rewrites a card's `~~~` fence as a backtick fence, and a backtick fence opens no card, so a formatted document no longer parses. In a project that runs prettier, add a `.prettierignore` line for each directory holding quills or Quillmark documents:

```
quills/
```

## Build a quill with Claude Code

The `quillmark` plugin for [Claude Code](https://claude.com/claude-code) builds a Typst quill from documents you already have. Hand it one to three examples as PDFs and it writes the `Quill.yaml` and the plate, then renders and compares until the page matches.

```
/plugin marketplace add birdorbs/quillmark-js
/plugin install quillmark@quillmark
```

Then ask for a quill and attach the examples, or run `/quillmark:make-quill`. The plugin measures each example, sorts its content into fixed text, fields and repeating parts, asks once for what no example shows, and stops when the render is inside 1 pt of the example or after five rounds. It finishes with `quillmark check --strict` and reports what matches, what it substituted and what it guessed.

The plugin also wraps a Typst template you already have. Hand it the template's sources and example file, or run `/quillmark:wrap-typst`. The template is vendored into the quill unchanged and its arguments become the form's fields: [Wrap a Typst Template](wrapping-typst-templates.md) is the method it follows.

## More

The [quillmark README](https://github.com/birdorbs/quillmark-js/blob/main/packages/quillmark/README.md) covers every flag and deploying to Vercel, Netlify or GitHub Pages.
