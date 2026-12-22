---
title: "Wrap a Typst Template"
description: "Turn a Typst template you already have into a Quillmark quill without rewriting it: adopt the template, declare its arguments as fields, and call it from the plate."
---

Turn a Typst template you already have into a quill, without rewriting it. Quillmark runs the template as its author wrote it; you add a schema of its arguments and a plate that passes a document's fields to it.

The result is for writers who will never write Typst. They get a form beside a live page, checked fields, and a document that is Markdown and a few named fields.

## When to wrap, and when not to

Wrap a template whose documents are data and prose: a letter, an invoice, a memo, a certificate, a CV, a report, or a paper whose body is text, figures, equations and citations.

Stay in Typst when the people writing the documents write Typst in the body. A quill's body is [Markdown](../authoring/markdown-syntax.md), so it has no form for the template's own functions, theorems or drawings. A slide deck, or a thesis that needs those, stays a Typst project.

If you write Typst and fill in your own documents, a template that reads `yaml("data.yml")` is a fine setup, and you do not need this. To get such a project as a Word file, see [Typst to Word](https://quillmark.dev/typst-to-word/). A quill is for when the writer is not you.

## The template

This page wraps a small invoice template written for it. It takes named arguments and a body, as most Typst Universe templates do, and its example file calls it with a `show` rule:

```typst
#import "@preview/crisp-invoice:1.2.0": invoice

#show: invoice.with(
  number: "2026-014",
  date: datetime(year: 2026, month: 3, day: 2),
  seller: (name: "Okafor Studio", address: [12 Canal Street \ Leeds LS1 4AB]),
  client: (name: "Brightwater Ltd", address: [Unit 5, Mill Yard \ York YO1 7PR]),
  items: (
    (description: "Brand guidelines", quantity: 1, price: 1800),
    (description: "Icon set", quantity: 24, price: 35.5),
  ),
  tax-rate: 0.2,
  notes: [Payment by bank transfer. Thank you.],
)

Thank you for your business. This invoice covers the work agreed in *February*.
```

## 1. Adopt the template

Run `adopt` in the project's directory, on the file that compiles it, or name a template on [Typst Universe](https://typst.app/universe/), whose own example project it lays:

```sh
npx quillmark adopt main.typ               # a project on disk, where it stands
npx quillmark adopt @preview/<template>    # a Universe template, into <template>/
```

`adopt` makes a quill with no fields whose plate is the example file, kept as written. It fetches each `@preview` package the example imports, and each of theirs, into `packages/`, and gives each `typst.toml` the `namespace = "preview"` that resolves every `#import "@preview/…"` as written ([Typst Packages](typst-backend.md#typst-packages)). It copies the fonts the Typst CLI carries into `assets/fonts/` where the template sets text in them, and writes the template's licence, author and home into `quill:`. Nothing is written unless the quill renders. Never vendor a package or font by hand: run `adopt` again, with no file, after the plate imports another package or sets text in another face.

- A quill's name is `snake_case`: the package `crisp-invoice` adopts as `crisp_invoice`.
- `unknown font family` in the report is a font the template names and no file supplies. A render reads no installed font, so put its files under `assets/fonts/` where their licence lets you ([Fonts](typst-backend.md#fonts)). `adopt`'s Libertinus Serif is a Latin subset with no semibold.
- A package that names no licence is warned about; whether to go on is yours.
- A Universe package with no template is a library: write a `main.typ` that uses it as its README shows, and adopt that.
- For a project from disk, write `license`, `author` and `homepage` in `quill:` yourself.

## 2. Render the template as it is

Before declaring any field, render the quill as adopted:

```sh
npx quillmark render --blank -o ../reference.pdf
npx quillmark render --blank -o ../reference.docx
```

This is the template's own page, drawn by the engine your quill will use, and its Word file. Keep both outside the quill so packing never carries them. The PDF is what the finished quill must print. Render it now: once the schema declares a field, `--blank` renders the blank form instead.

## 3. Declare the arguments as fields

Each argument the example file sets becomes a field in [`Quill.yaml`](quill-yaml-reference.md). One it never sets keeps the template's default and stays out of the schema. A parameter's default becomes the field's `default:` only where a blank would break or misprint the template.

| In the template | In `Quill.yaml` | Passed as |
|---|---|---|
| a `str` the template only prints | `text` | `qm.ink(dict, key)` |
| a `str` it measures, splits, compares or stores | `text` | `qm.str(value)` |
| a `str` taking one of a few values | `enum` + `values:` | the value |
| content, `[..]` | `richtext`; `text` with `shape: lines` for an address | `qm.ink(dict, key)` |
| a `datetime` | `date`; `default: today` for `datetime.today()` | the value |
| an `int`, a `float`, a `bool` | `integer`, `number`, `boolean` | the value |
| an array of strings | `array` of `text` | the value, `.map(qm.str)` where computed |
| an array of dictionaries | `array` of `object`, a table of rows | the value |
| a dictionary | `object`, a group in the form | a dictionary built key by key |
| `none` for "leave this out" | the type its example gives it | `if value != <blank> { .. }` |
| the trailing body | the Markdown body, never a field | the body, printed only where it is not `""` |
| an image, a colour, a length, a function | no field: it stays a literal in the plate | the literal |

A field name is `snake_case`, so `tax-rate` in the template is `tax_rate` in the schema.

```yaml
schema:
  main:
    description: Write a covering note as plain paragraphs, or leave it out.
    body:
      example: |
        Thank you for your business. This invoice covers the work agreed in **February**.
    fields:
      number:
        type: text
        example: 2026-014
        description: The invoice number.
      date:
        type: date
        default: today
        example: 2026-03-02
        description: Leave as today to date the invoice when it prints.
      items:
        type: array
        items:
          type: object
          properties:
            description: { type: text }
            quantity: { type: number }
            price: { type: number }
        example:
          - { description: Brand guidelines, quantity: 1, price: 1800 }
          - { description: Icon set, quantity: 24, price: 35.5 }
        description: One row for each thing billed.
      tax_rate:
        type: number
        example: 0.2
        description: "Tax as a fraction: 0.2 is 20%."
      notes:
        type: richtext
        example: Payment by bank transfer. Thank you.
        description: Small print at the foot of the page. Leave blank for none.
      seller:
        type: object
        title: From
        properties:
          name: { type: text, example: Okafor Studio, description: Your trading name. }
          address:
            type: text
            shape: lines
            example: |-
              12 Canal Street
              Leeds LS1 4AB
            description: Your address, one line each.
      client:
        type: object
        title: Bill to
        properties:
          name: { type: text, example: Brightwater Ltd, description: Who is billed. }
          address:
            type: text
            shape: lines
            example: |-
              Unit 5, Mill Yard
              York YO1 7PR
            description: Their address, one line each.
```

The examples are the example file's own values. Describe each field for someone who has never seen the template.

The example file's body is Typst markup and a document's is [Markdown](../authoring/markdown-syntax.md): `*bold*` becomes `**bold**`, `= Heading` becomes `# Heading`, `+ item` becomes `1. item`, `#link("u")[t]` becomes `[t](u)`, `#footnote[..]` becomes `[^1]`, and `#lorem(n)` becomes the words it prints. The same holds inside a `richtext` field. Figures with labels, `@references`, `#cite`, `#bibliography` and the template's own functions called inline have no Markdown form: leave them out of the body.

## 4. Call the template from the plate

The plate is the example file `adopt` kept, with each literal replaced by a field:

```typst
#import "@local/quillmark-helper:0.2.0" as qm
#import "@preview/crisp-invoice:1.2.0": invoice

#let d = qm.data

#show: invoice.with(
  number: qm.str(d.number),
  date: d.date,
  seller: (name: qm.str(d.seller.name), address: qm.ink(d.seller, "address")),
  client: (name: qm.ink(d.client, "name"), address: qm.ink(d.client, "address")),
  items: d.items,
  tax-rate: d.tax_rate,
  notes: if d.notes != "" { qm.ink(d, "notes") },
)

#let body = d.at("$body", default: "")
#if body != "" { body }
```

- **A value the template only prints goes through `qm.ink`.** It keeps its click target through the call, so a click on the client's name in an [editor preview](editor-regions.md) opens that field. A table row's text keeps its target too; a number the template formats or sums has none.
- **A value the template computes with goes through `qm.str`.** A `text` field arrives as content, and a template that calls `str(..)`, `.len()`, `.split()` or `.replace()` on an argument, or hands it to `set document(author: ..)`, needs a string ([Text as a str](typst-backend.md#text-as-a-str)). That text prints without a click target.
- **A blank is not always what the template tests for.** This template leaves the notes out when they are `none`, and a blank `richtext` is `""`, so the plate turns one into the other. A template that tests a parameter against `""` takes `if value != "" { qm.ink(..) } else { "" }`, since content is never `""`. A blank `date` is `none` and a blank `enum` `""`: where the template calls a method on one, give the field a `default:` ([Blank values](typst-backend.md#blank-values)).

### Entries

A body of repeated calls to the template's own functions, each followed by bullets or prose, as a CV's `#work(..)` and `#edu(..)` are, maps to [card kinds](quill-yaml-reference.md#card-kinds): one kind per function, its arguments the card's fields, the prose after the call the card's body. A heading between entries is a `section` kind with a `title` field. The plate walks `qm.data.at("$cards", default: ())` in order and branches on each card's `$kind`.

## 5. Check it against the template

Render the template's example as a document and put it beside the reference from step 2:

```sh
npx quillmark render -o ../compare.pdf
npx quillmark check --strict
```

Both pages come from the same template and the same engine, so they match line for line, and a difference is a field wired wrong. Only a straight quote differs: a string literal prints it as typed, and a field sets it curly. Where the quill has card kinds, the example document shows each kind once, so render a document that holds the example file's own entries instead.

Render a document to `.docx` too, and read its [`docx::` warnings](typst-backend.md#word): each names what Word carries as a picture or cannot hold. None is a reason to edit the template.

Then open the quill in the app, clear the form and look at the blank page:

```sh
npx quillmark serve --watch --open
```

The template decides what a blank page prints, a label with nothing under it included. Where that matters, guard the label in the template's copy under `packages/`, the smallest edit that works, and keep a note of it beside it.

## With Claude Code

The `quillmark` plugin for Claude Code takes these steps when you run `/quillmark:wrap-typst`: see [Build a quill with Claude Code](claude-code.md).
