---
title: "Run Quillmark App"
description: "Turn a document into a web page people fill in: run Quillmark App over your quills with one command, then send your team a link to the form and its PDF."
sidebar:
  label: "Run the app"
---

Quillmark App turns a document format into a web page people fill in. A visitor fills in the form, watches the page repaint beside it, and downloads a PDF or a Word file.

![Quillmark App: a letter's form on the left and its rendered page on the right, with a Download PDF button](../assets/app/letter.png)

It is open source and you run it yourself: there is no account and no hosted service. What a visitor types stays in their browser.

## Try it

With [Node.js](https://nodejs.org) 22 or later installed, three commands open the app on a starter letter:

```sh
npx quillmark@latest init letter
cd letter
npx quillmark serve --open
```

The app opens at `http://localhost:4175/`. `init` wrote the letter as two files, which together are a **quill**: `Quill.yaml` declares the form's fields, and `plate.typ` lays out the page. The [gallery](https://quillmark.dev/gallery/) is the same app over three more quills.

## From your document to a link

Four steps take a document your team has to fill in to a link you can send them.

### 1. Make it a quill

A quill of your own starts from what you have:

| You have | Start from |
|---|---|
| The document as a PDF or a picture | [Build a quill with Claude Code](../quills/quillmark.md#build-a-quill-with-claude-code): Anthropic's coding assistant writes the quill and compares its page with yours until they match |
| A PDF form with fillable fields | The [PDF form backend](../quills/acroform-backend.md), which prints your fields onto the form's own pages |
| A Typst project or template | [Wrap a Typst Template](../quills/wrapping-typst-templates.md) |
| Time to write it yourself | [Creating Quills](../quills/creating-quills.md), a tutorial that starts from this letter |

### 2. Check it

```sh
npx quillmark check
```

Run it in the quill's folder, the one holding `Quill.yaml`. `check` renders the quill blank and filled in, and fails on anything that would break for a visitor.

### 3. Publish it

```sh
npx quillmark build
```

`build` writes the app as plain files and prints the folder it wrote. Upload that folder to any host that serves files: GitHub Pages, Netlify, Vercel, or a web server you already have. [Deploy](deploy.mdx) has a copy-paste setup for each.

The link is as public as the host makes it. The site holds the blank form and nothing anyone typed, so restrict it only if the form itself is not for outsiders.

### 4. Send the link

A visitor opens the link, fills in the form and downloads the PDF. Nothing they type leaves their browser, and the page loads nothing from any other site. **Copy link** gives them a link that carries their document, to hand a draft to someone else.

## More than one form

Several quills, or several versions of one, sit in a `quills/` folder, and the app lists them all:

```
my-forms/
  quills/
    letter/1.0.0/      Quill.yaml, plate.typ
    memo/0.1.0/
  app.yaml             optional
  app.css              optional
```

A version below `0.1.0` is a draft, which the app leaves out unless `--drafts` admits it. [Quill Versioning](../quills/versioning.md) says when a change needs a new version directory.

## Name it and theme it

`app.yaml` beside `quills/` names the app and adds your own links to its head:

```yaml
name: Office forms
description: The forms the office fills in.
web:
  links: { Handbook: https://example.org/handbook }
```

`app.css` beside it sets the colours and type:

```css
:root {
	--qm-accent: #0b7285;
	color-scheme: light dark;
}
```

Both are optional, and `check` holds them to what the app accepts. The CLI's README lists every [`app.yaml` key](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#appyaml) and every [`app.css` property](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#appcss).

## For code as well as people

`serve` also answers a [REST API](api.md) that validates and renders documents, so a script or a service in any language gets the same pages. `build` writes the web page alone.

## Authors use studio

`quillmark studio` is this app with an author's controls: it repaints whenever you save a file in the quill, and shows drafts and the document's source. Build a quill in [studio](../quills/quillmark.md#studio), and give the people who fill it in the app.
