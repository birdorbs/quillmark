---
title: "Run Quillmark App"
description: "Turn a document template into a live editor for your documents: run Quillmark App over your quills with one command, then send your team a link."
sidebar:
  label: "Run the app"
---

Quillmark App turns a [quill](../getting-started/concepts.md), a document template, into a web page you share as a link. People write in the live editor and download a PDF or a Word file.

![Quillmark App: a letter in the editor on the left and its rendered page on the right, with a Download PDF button](../assets/app/letter.png)

You host it yourself, and what a visitor types stays in their browser. To try it first, open the [playground](https://play.quillmark.dev/), or run it on a starter letter with the [Quickstart](../getting-started/quickstart.mdx).

## From your document to a link

### 1. Make it a quill

| You have | Start from |
|---|---|
| The document as a PDF, a picture, or a Word file saved as PDF | [Build a quill with Claude Code](../quills/claude-code.md), Anthropic's coding assistant, which compares its page with yours until they match |
| A PDF form with fillable fields | [Fill a PDF form](../quills/acroform-backend.md), which gives PDF and PNG |
| A Typst project or template | [Wrap a Typst template](../quills/wrapping-typst-templates.md) |
| Nothing yet | [Create a quill](../quills/creating-quills.md), a tutorial from the starter letter |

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

The editor first shows the quill's made-up example values, for the visitor to replace or clear. To open one quill among several, add its name to the address, as in `?quill=letter`, or its name and version, as in `?quill=letter@1.0`.

A visitor sends what they wrote as the PDF, or as the file **Download editable copy** saves, which **Open file** opens in the app again.

## More than one quill

Several quills, or several versions of one, sit in a `quills/` folder, and the app lists them all:

```
my-documents/
  quills/
    letter/1.0.0/      Quill.yaml, plate.typ
    memo/0.1.0/
  app.yaml             optional
  app.css              optional
```

Each directory's name and version match what its `Quill.yaml` declares. [Version a quill](../quills/versioning.md) says when a change needs a new version.

`app.yaml` names the app and `app.css` sets its colours and type. The [reference](config.md) lists every key and property.

## For code as well as people

`npx quillmark serve` runs the same app beside an [HTTP API](api.md) that validates and renders documents, so a script or a service in any language gets the same pages, and [an assistant](api.md#from-an-assistant) can fill one in. `build` writes the app without the API.
