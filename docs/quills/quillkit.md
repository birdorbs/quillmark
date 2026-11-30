---
description: "quillkit keeps a quiver of quillmark quills as an npm project, and studio shows a quill's form beside its rendered page while you edit."
---

# quillkit & studio

`quillkit` is the tool for writing quills. It keeps a **quiver**, a collection of quills kept as an npm project, and it serves **studio**, a browser page that puts a quill's form beside its rendered page.

quillkit is the authoring loop. The `quillmark` [CLI](../cli/reference.md) is for rendering to files, inspecting a quill, and CI scripts that don't run Node.

## Start

```sh
npx quillkit@latest init my-quiver
cd my-quiver
npm install
npx quillkit serve --open
```

`init` writes a quiver holding one starter quill. [Creating Quills](creating-quills.md) walks through each file it writes. quillkit needs Node.js 22 or later.

`@latest` asks for the newest release. Without it, `npx` may pick an older release that supports your Node version.

## The verbs

| Verb                      | What it does                                                               |
| ------------------------- | -------------------------------------------------------------------------- |
| `quillkit init [<dir>]`   | write a new quiver holding one starter quill                               |
| `quillkit check`          | render every quill's blank document and its example, and fail on an error  |
| `quillkit render <quill>` | render one quill's document to a PDF, a Word file or PNGs, with no browser |
| `quillkit serve [target]` | serve the target over the quiver, and repack it whenever a file is saved   |
| `quillkit build [target]` | write the target's deployable files into `dist/`                           |
| `quillkit preview`        | serve the build in `dist/` the way a static host will                      |

A target is `studio`, where you judge the quills, or `app`, the form the people filling your documents in use. `studio` is the target when none is named.

## The loop

1. Run `npx quillkit serve --open`. Studio opens on the quiver.
2. Edit `Quill.yaml` or `plate.typ`, and save. Studio repacks and repaints the document you have open.
3. Run `npm test` before you commit, and in CI.

Studio is for looking: how the form reads, how the page looks, and where a click on the page lands. It shows errors but fails nothing. `quillkit check` is the check that passes or fails, and CI should run it.

Studio opens each quill on its example document: the quill filled in with every field's [`example:`](quill-yaml-reference.md#example). Its **Examples** switch shows the blank document a new author starts from instead. It can download the page as a PDF, and its **Edit source** view shows the document's Markdown.

`quillkit render` is the same look without a browser, for a script:

```sh
npx quillkit render letter --png         # the example, one PNG per page
npx quillkit render letter --seed --png  # the blank document
npx quillkit render letter draft.md      # a document of your own, as a PDF
```

## Prettier

Prettier rewrites a card's `~~~` fence as a backtick fence, and a backtick fence opens no card, so a formatted document no longer parses. `init` writes a `.prettierignore` that keeps prettier out of the quills:

```
quills/
```

Add the same line to an existing project that runs prettier, along with any other directory holding quillmark documents.

## More

[quillkit's README](https://github.com/birdorbs/quillmark-js/tree/main/packages/quillkit#readme) covers every flag, the app and how to brand it, and deploying to Vercel, Netlify or GitHub Pages.
