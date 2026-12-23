---
title: "Run Quillmark App"
description: "Turn a document template into a web page people fill in: run Quillmark App over your quills with one command, then send your team a link to the form and its PDF."
sidebar:
  label: "Run the app"
---

Quillmark App turns a quill, a document template, into a web page people fill in. A visitor fills in the form, watches the page repaint beside it, and downloads a PDF or a Word file.

![Quillmark App: a letter's form on the left and its rendered page on the right, with a Download PDF button](../assets/app/letter.png)

It is open source and you run it yourself, with no account and no hosted service. What a visitor types stays in their browser.

## Try it

The [Quickstart](../getting-started/quickstart.mdx) opens the app on a starter letter in two commands. The [playground](https://play.quillmark.dev/) is the app over three quills, with saved documents turned off.

## From your document to a link

### 1. Make it a quill

| You have | Start from |
|---|---|
| The document as a PDF, a picture, or a Word file saved as PDF | [Build a quill with Claude Code](../quills/claude-code.md), Anthropic's coding assistant, which compares its page with yours until they match |
| A PDF form with fillable fields | [PDF Form Quills](../quills/acroform-backend.md), which print onto the form's own pages and give PDF only |
| A Typst project or template | [Wrap a Typst Template](../quills/wrapping-typst-templates.md) |
| Nothing yet | [Creating Quills](../quills/creating-quills.md), a tutorial from the starter letter |

### 2. Check it

```sh
npx quillmark check
```

Run it in the quill's folder, the one holding `Quill.yaml`. It renders the quill blank and filled in, and fails on anything that would break for a visitor.

### 3. Publish it

```sh
npx quillmark build
```

`build` writes the app as plain files and prints the folder it wrote. Upload that folder to any host that serves files. [Deploy](deploy.mdx) has a copy-paste setup for GitHub Pages, Netlify, Vercel and your own server.

### 4. Send the link

A visitor opens the link, fills in the form and downloads the PDF. The form first shows the quill's made-up example values, for the visitor to replace or clear. To open one quill among several, add its name to the address, as in `?quill=letter`, or its name and version, as in `?quill=letter@1.0`.

A visitor keeps or passes on a draft in three ways:

- **Documents** lists what they have edited, stored in that browser, which may clear it.
- **Save as file** writes a `.quillmark.json` that **Open file…** opens again.
- **Copy link** gives a link that carries the whole document in the part after `#`, which a browser does not send to the server. Anyone who has the link can read the document.

## More than one quill

Several quills, or several versions of one, sit in a `quills/` folder, and the app lists them all:

```
my-forms/
  quills/
    letter/1.0.0/      Quill.yaml, plate.typ
    memo/0.1.0/
  app.yaml             optional
  app.css              optional
```

Each directory's name and version match what its `Quill.yaml` declares. [Quill Versioning](../quills/versioning.md) says when a change needs a new version.

`app.yaml` names the app and `app.css` sets its colours and type. The [reference](config.md) lists every key and property.

## For code as well as people

`npx quillmark serve` runs the same page beside an [HTTP API](api.md) that validates and renders documents, so a script or a service in any language gets the same pages. `build` writes the web page alone.
