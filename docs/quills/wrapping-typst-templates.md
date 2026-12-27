---
title: "Wrap a Typst template"
description: "Turn a Typst template you already have into a Quillmark quill without rewriting it: adopt the template, declare its arguments as fields, and call it from the plate."
---

Turn a Typst template you already have into a quill without rewriting it. Quillmark runs the template as its author wrote it; you add a schema of its arguments and a plate that passes a document's fields to it. The `quillmark` plugin for Claude Code can [take these steps for you](claude-code.md#from-a-typst-template).

## When to wrap, and when not to

Wrap a template whose documents are data and prose: a letter, an invoice, a memo, a certificate, a CV, a report, or a paper whose body is text, figures, equations and citations.

Stay in Typst when the people writing the documents write Typst in the body. A quill's body is [Markdown](../authoring/markdown-syntax.md), so it cannot hold the template's own functions, theorems or drawings. A slide deck, or a thesis that needs those, stays a Typst project.

If you write Typst and fill in your own documents, a template that reads `yaml("data.yml")` is a fine setup, and you do not need this. A quill is for when the writer is not you. To get a Typst project as a Word file, see [Typst to Word](https://quillmark.dev/typst-to-word/).

## The template

This page wraps a small invoice template. It takes named arguments and a body, as most Typst Universe templates do, and its example file calls it with a `show` rule:

```typst
#import "@preview/crisp-invoice:1.2.0": invoice

#show: invoice.with(
  number: "2026-014",
  date: datetime(year: 2026, month: 3, day: 2),
  seller: (name: "Birdorbs Design Studio", address: [214 Baseline Street \ Serifton, PA]),
  client: "Birdorbs Paper Company",
  items: (
    (description: "Brand guidelines", quantity: 1, price: 1800),
    (description: "Icon set", quantity: 24, price: 35.5),
  ),
  tax-rate: 0.055,
  notes: [Payment by bank transfer. Thank you.],
  logo: image("logo.svg", alt: "Birdorbs Design Studio"),
  accent: rgb("#2c5845"),
)

Thank you for your business. This invoice covers the work agreed in *February*.
```

![The invoice it prints: the Birdorbs Design Studio sign, two billed items and a total of $2,797.86, with green labels and rules.](../assets/gallery/wrapped-invoice.png)

## 1. Adopt the template

Run `adopt` on the file that compiles the project, or name a template on [Typst Universe](https://typst.app/universe/):

```sh
npx quillmark adopt main.typ               # a project on disk, where it stands
npx quillmark adopt @preview/<template>    # a Universe template, into <template>/
```

`adopt` makes a quill with no fields whose plate is the example file, kept as written. It fetches each `@preview` package the example imports, and each of theirs, into `packages/`, so every `#import "@preview/…"` resolves as written ([Typst packages](typst-backend.md#typst-packages)). It copies the fonts the Typst CLI carries into `assets/fonts/` where the template sets text in them, and writes the template's licence, author and home into `quill:`. Nothing is written unless the quill renders. Never vendor a package or font by hand: run `adopt` again, with no file, after the plate imports another package or sets text in another face.

- A quill's name is `snake_case`: the package `crisp-invoice` adopts as `crisp_invoice`.
- `unknown font family` in the report is a font the template names and no file supplies. Put its files under `assets/fonts/` where their licence lets you ([Fonts](typst-backend.md#fonts)). `adopt`'s Libertinus Serif is a Latin subset with no semibold.
- A Universe package with no template is a library: write a `main.typ` that uses it as its README shows, and adopt that.
- Everything in the project's directory becomes part of the quill, so move out what does not belong to it.
- For a project from disk, write `license`, `author` and `homepage` in `quill:` yourself.

## 2. Render the template as it is

Before declaring any field, render the quill as adopted:

```sh
npx quillmark render --blank -o ../reference.pdf
npx quillmark render --blank -o ../reference.docx
```

The PDF is the template's own page, and what the finished quill must print. Keep both files outside the quill so packing never carries them. Render them before step 3: once the schema declares a field, `--blank` renders the blank form instead.

## 3. Declare the arguments as fields

Each argument the example file sets becomes a field in [`Quill.yaml`](quill-yaml-reference.md). One it never sets keeps the template's default and stays out of the schema. Give a field the parameter's default as its `default:` only where a blank would break or misprint the template.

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
| a dictionary | `object`, a group in the editor | a dictionary built key by key |
| `none` for "leave this out" | the type its example gives it | `if value != <blank> { .. }` |
| the trailing body | the Markdown body, never a field | the body, printed only where it is not `""` |
| an image, a colour, a length, a function | no field: it stays a literal in the plate | the literal |

A field name is `snake_case`, so `tax-rate` in the template is `tax_rate` in the schema.

```yaml
schema:
  document:
    description: Write a covering note as plain paragraphs, or leave it out.
    body:
      example: |
        Thank you for your business. This invoice covers the work agreed in **February**.
    fields:
      number:
        type: text
        example: 2026-014
        description: The invoice number.
      client:
        type: text
        title: Bill to
        example: Birdorbs Paper Company
        description: Who is billed.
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
        example: 0.055
        description: "Tax as a fraction: 0.055 is 5.5%."
      notes:
        type: richtext
        example: Payment by bank transfer. Thank you.
        description: Small print at the foot of the page. Leave blank for none.
      seller:
        type: object
        title: From
        properties:
          name: { type: text, example: Birdorbs Design Studio, description: Your trading name. }
          address:
            type: text
            shape: lines
            example: "214 Baseline Street\nSerifton, PA"
            description: Your address, one line each.
```

Each `example` is the example file's own value. Describe each field for someone who has never seen the template.

The example file's body is Typst markup and a document's is [Markdown](../authoring/markdown-syntax.md): `*bold*` becomes `**bold**`, `= Heading` becomes `## Heading`, `+ item` becomes `1. item`, `#link("u")[t]` becomes `[t](u)`, `#footnote[..]` becomes `[^1]`, and `#lorem(n)` becomes the words it prints. The same holds inside a `richtext` field. A labelled figure becomes a [caption](../authoring/markdown-syntax.md#figures) with `{#fig:x}`, `@fig:x` stays as it is, `#cite(<key>)` becomes `[@key]`, and the `.bib` file goes in a [`bibliography` field](quill-yaml-reference.md#bibliography). The template's own functions called inline have no Markdown equivalent: leave them out.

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
  client: qm.ink(d, "client"),
  items: d.items,
  tax-rate: d.tax_rate,
  notes: if d.notes != "" { qm.ink(d, "notes") },
  logo: image("logo.svg", alt: "Birdorbs Design Studio"),
  accent: rgb("#2c5845"),
)

#let body = d.at("$body", default: "")
#if body != "" { body }
```

- **The logo and the accent colour stay as they were.** They belong to the design, so no writer fills them in.
- **A value the template only prints goes through `qm.ink`.** It keeps its click target through the call ([Print with `ink`](typst-backend.md#print-with-ink)). A table row's text keeps its target too; a number the template formats or sums has none.
- **A value the template computes with goes through `qm.str`.** A `text` field arrives as content, and a template that calls a string method on an argument needs a string ([Text as a str](typst-backend.md#text-as-a-str)). That text prints without a click target.
- **A blank is not always what the template tests for.** This template leaves the notes out when they are `none`, and a blank `richtext` is `""`, so the plate turns one into the other. A template that tests a parameter against `""` takes `if value != "" { qm.ink(..) } else { "" }`, since content is never `""`. A blank `date` is `none` and a blank `enum` `""`: where the template calls a method on one, give the field a `default:` ([Blank values](typst-backend.md#blank-values)).

### Entries

A body of repeated calls to the template's own functions, each followed by prose, as a CV's `#work(..)` and `#edu(..)` are, maps to [card kinds](quill-yaml-reference.md#card-kinds): one kind per function, its arguments the card's fields, the prose after the call the card's body. A heading between entries is a `section` kind that declares a [`title`](quill-yaml-reference.md#card-level-title). The plate walks `qm.data.at("$cards", default: ())` in order and branches on each card's `$kind`.

## 5. Check it against the template

Render the template's example as a document and put it beside the reference from step 2:

```sh
npx quillmark render -o ../compare.pdf
npx quillmark check --strict
```

Both pages come from the same template, so they match line for line, and a difference is a field wired wrong. One difference is expected: a quote mark from a field prints curly, and one from a Typst string prints straight. Where the quill has card kinds, the example document shows each kind once, so render a document that holds the example file's own entries instead.

Render a document to `.docx` too, and read its [`docx::` warnings](typst-backend.md#word). None is a reason to edit the template.

Then run `npx quillmark serve --watch --open`, clear the editor and look at the blank page. The template decides what a blank page prints, a label with nothing under it included. Where that matters, guard the label in the template's copy under `packages/`, with the smallest edit that works and a note beside it.
