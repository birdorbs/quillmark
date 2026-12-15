---
title: "Run Quillmark App"
description: "Run Quillmark App over your quills with one command: a web page where people pick a form, fill it in and download the PDF or Word file, and a REST API for code."
sidebar:
  label: "Run the app"
---

Quillmark App is your quills as a web page people fill in. A visitor picks a quill, fills in its form, watches the page repaint beside it, and downloads a PDF or a Word file. The same process answers a [REST API](api.md) for code. It needs no build, no config and no code of yours.

The [gallery](https://quillmark.dev/gallery/) is Quillmark App over three everyday quills.

## Run it

`quillmark` runs through `npx` under [Node.js](https://nodejs.org) 22 or later, with nothing to install. `init` lays a working letter, and `serve` runs the app over it:

```sh
npx quillmark@latest init letter
cd letter
npx quillmark serve --open
```

The app opens at `http://localhost:4175/` on the letter, filled in with its example values. The page renders in the visitor's browser, so what they type there never reaches the server.

`serve` takes what you name, or the quill or `quills/` folder the working directory is in:

```sh
npx quillmark serve                    # the quill or quills/ folder you are in
npx quillmark serve quills/letter/1.0.0
npx quillmark serve letter.quill       # a packed quill
```

It loads every quill before it listens, so a quill that does not load stops it. Run the gate first: `npx quillmark check && npx quillmark serve`. A new quill or version is served after a restart.

## Your own format

The letter is a starting point. A quill of your own comes from what you already have:

| You have | Start from |
|---|---|
| Example PDFs of the document | The [Claude Code plugin](../quills/quillmark.md#build-a-quill-with-claude-code), which writes the quill and compares its render to your examples |
| A PDF form with fields | An [acroform quill](../quills/acroform-backend.md), which fills the form you have |
| A Typst project or template | [`quillmark adopt`](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#adopting-a-typst-project), which makes it a quill with no fields, then [Wrap a Typst Template](../quills/wrapping-typst-templates.md) for the form |
| Nothing yet | [Creating Quills](../quills/creating-quills.md), or a copy of a [gallery quill](https://github.com/birdorbs/quillmark/tree/main/gallery/quills) |

## Several quills

Several quills, or several versions of one, sit in a `quills/` folder, and the app lists them all:

```
my-forms/
  quills/
    letter/1.0.0/      Quill.yaml, plate.typ
    memo/0.1.0/
  app.yaml             optional
  app.css              optional
```

A version below `0.1.0` is a draft, which the app leaves out unless `--drafts` or `drafts: true` admits it. [Quill Versioning](../quills/versioning.md) says when a change needs a new version directory.

## Name it

`app.yaml` beside `quills/` names the app and sets what it serves. Every key is optional, and an unknown key is refused:

```yaml
name: Office forms
description: The forms the office fills in.
web:
  links: { Handbook: https://example.org/handbook }
```

`name` and `description` title the page, and `web.links` adds your own links to its head. The [quillmark README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#appyaml) lists every key: where the app listens, the names it answers to, and the limits on what it is asked.

## Theme it

`app.css` beside `app.yaml` sets the page's colours and type through a fixed set of custom properties on `:root`:

```css
:root {
	--qm-accent: #0b7285;
	color-scheme: light dark;
}
```

Any other selector or property is refused with its line, so a theme cannot break the page. The [README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#appcss) names each property.

`quillmark check` holds `app.yaml` and `app.css` to what `serve` refuses, so one gate covers the quills and the app.

## What a visitor can do

- **Fill in the form** and watch the page repaint, or click a word on the page to land in its field.
- **Download** the page as a PDF, or as a Word file for a quill on the Typst backend.
- **Save as file** to keep a document and open it again later. The app stores nothing itself.
- **Open a link** that carries a document, which the [API](api.md#hand-a-document-to-a-person) makes for a person to review and finish.

## Studio is the same app

`quillmark studio` runs this server and this page with the author's controls: drafts included, a repack whenever you save a file, the document's source, and the blank form beside the example. Authors work in [studio](../quills/quillmark.md#studio); the people who fill forms in get the app.

## Next

- [The HTTP API](api.md): validate and render from any language.
- [Deploy](deploy.md): put the app where other people can reach it.
