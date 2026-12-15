---
title: "Concepts"
description: "How Quillmark fits together: quills, documents, cards, the Typst and PDF form backends, and every term the docs use."
---

Quillmark maps content to layout and keeps three things apart. A **quill** declares the fields a document has and how they flow into its pages. A **document** fills those fields in, from Markdown, JSON or the editor. The **engine** renders one through the other into validated PDF, SVG, PNG or Word.

## A quill

A quill is a document format, kept as a directory:

- `Quill.yaml` names the quill, its backend and its fields.
- The layout is a Typst file, `plate.typ`, or for a PDF form, `form.pdf` and `Form.yaml`.
- Fonts, images and other assets sit beside them.

A `.quill` file is that directory packed into one file. Several quills, or several versions of one, sit side by side as `quills/<name>/<version>/`.

[Creating Quills](../quills/creating-quills.md) writes one from scratch.

## A document

A document is Markdown with one or more `~~~` blocks of YAML. Each block and the Markdown under it is a **card**. The first is the main card, which names its quill:

```markdown
~~~
$quill: my_format
title: My Document
date: 2025-01-15
~~~

The body starts here.
```

The quill's schema checks the fields and the layout prints them. A quill name is `snake_case`. [card-yaml Blocks](../authoring/card-yaml.md) has the full syntax.

## A render

1. **Parse.** Quillmark reads the cards and checks each value against the quill's schema. A field the document leaves out takes its default, else its blank, so a half-written document still renders.
2. **Compile.** The backend lays the pages out from the quill's layout and the document's data.

| Backend | Reads | Produces |
|---|---|---|
| [Typst](../quills/typst-backend.md) | a plate | PDF, SVG, PNG and Word |
| [acroform](../quills/acroform-backend.md) | an existing PDF form | that form with its fields filled |

## Terms

| Term | Means |
|---|---|
| authoring document | A document as JSON, the form a model reads and writes. See [LLM Authoring](../integration/llm-authoring.md). |
| backend | What turns a quill and a document into pages: `typst` or `acroform`. |
| blank | The value a field holds when nobody answered it: `""` for text, `0` for a number, `false` for a boolean, an empty list, `none` for a date. See [Blank values](../quills/typst-backend.md#blank-values). |
| body | The Markdown under a card's `~~~` block. |
| card | One `~~~` block and the Markdown below it. Cards after the first name their kind with `$kind`. |
| card kind | A kind of card a quill accepts, declared in `Quill.yaml` with its own fields. See [Card kinds](../quills/quill-yaml-reference.md#card-kinds). |
| default | The value a field takes when a document leaves it out. See [`default`](../quills/quill-yaml-reference.md#default). |
| example | A quill filled in with the made-up values its fields declare as `example:`. |
| field | One named value a card holds, declared in `Quill.yaml` with a type. |
| ink | Text on the page that stays linked to the field it came from, so a click on it in a live preview finds that field. See [Editor Regions](../quills/editor-regions.md). |
| plate | The Typst file that lays out the pages of a `typst` quill. |
| `.quill` | A quill's directory packed into one file, as `quillmark pack` writes it. |
| quillmark | The command-line tool that makes quills and runs Quillmark App over them. See [quillmark & studio](../quills/quillmark.md). |
| Quillmark App | Your quills as a web page people fill in, with a REST API beside it, run by `quillmark serve`. See [Run the app](../app/index.md). |
| region | An area of the page that maps a click back to a field. |
| seed | The starter document a quill generates: what a new document opens as. |
| studio | Quillmark App with the author's controls, opened by `quillmark studio`: a quill's form beside its rendered page, repainted on every save. |
