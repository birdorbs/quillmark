---
title: "Concepts"
description: "How Quillmark fits together: a quill is a document template, a document fills in its fields, and a render gives PDF, Word, SVG or PNG. With the terms the docs use."
---

Quillmark keeps two things apart. A **quill** is a document template: it declares the fields a document has and lays them out on the page. A **document** fills those fields in. Rendering a document through its quill gives a PDF, a Word file, or SVG or PNG pages.

## A quill

A quill is a directory:

- `Quill.yaml` names the quill and declares its fields.
- `plate.typ` is the layout, in [Typst](https://typst.app). A quill over an existing PDF form has `form.pdf` and `Form.yaml` instead.
- Fonts and images sit beside them.

[Create a quill](../quills/creating-quills.md) builds one step by step.

## A document

A document is a set of field values and a body. People write one in the live editor. Code builds one from data. On disk it is Markdown under a `~~~` block of YAML:

```markdown
~~~
$quill: letter
sender: Mark Downscott
recipient: Ms. Ligature
~~~

The thermostat is *not* my doing.
```

The block and the Markdown under it are a **card**. A document can hold more cards after the first, such as a P.S. on a letter, of the kinds its quill declares. [Write a document](../authoring/markdown-syntax.md) has the syntax.

## A render

Quillmark checks each value against the quill's fields, then lays out the pages. A field the document leaves out takes its default or a blank, so a half-written document still renders. A value of the wrong type is an error that names the field.

| Layout | Produces | Holds |
|---|---|---|
| [A plate, in Typst](../quills/typst-backend.md) | PDF, Word, SVG and PNG | Fields, formatted text and cards |
| [An existing PDF form](../quills/acroform-backend.md) | That form, filled in, as PDF | Fields only |

## Terms

| Term | Means |
|---|---|
| quill | A document template: a directory holding `Quill.yaml` and a layout |
| `.quill` | That directory packed into one file |
| quiver | A `quills/` folder of several quills or versions, packed for an app to load |
| plate | The Typst file that lays out a quill's pages |
| backend | What lays out the pages, named in `Quill.yaml`: `typst`, or `acroform` for a PDF form |
| field | One named, typed value, declared in `Quill.yaml` |
| card | One `~~~` block and the Markdown under it. A quill declares each kind of card it accepts |
| body | The Markdown under a card's block |
| Quillmark App | A live editor for your documents, as a web page with an HTTP API, run by `npx quillmark serve` |
