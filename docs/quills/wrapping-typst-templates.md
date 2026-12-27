---
title: "Wrap a Typst template"
description: "Turn a Typst template you already have into a Quillmark quill without rewriting it: adopt the template, declare its arguments as fields, and pass them in from the plate."
---

Turn a Typst template you already have into a quill, so people who don't write Typst can fill it in. The template runs as its author wrote it. The `quillmark` plugin for Claude Code can [take these steps for you](claude-code.md#from-a-typst-template).

Writers get fields and a [Markdown](../authoring/markdown-syntax.md) body, which holds text, figures, tables, equations and citations. Repeated calls such as a CV's jobs become [cards](#repeated-entries). Theorems, drawings and Typst code inside the text [have no Markdown form](../authoring/markdown-syntax.md#what-a-body-cannot-hold), so documents that rely on them are easier to write in Typst.

## The example

This page wraps a small invoice template:

![The invoice it prints: the Birdorbs Design Studio sign, two billed items and a total of $2,797.86, with green labels and rules.](../assets/gallery/wrapped-invoice.png)

Its example file passes named arguments and a body through a `show` rule, as most Typst Universe templates do:

```typst
#import "@preview/crisp-invoice:1.2.0": invoice

#show: invoice.with(
  number: "2026-014",
  date: datetime(year: 2026, month: 3, day: 2),
  seller: (
    name: "Birdorbs Design Studio",
    address: [214 Baseline Street \ Serifton, PA],
  ),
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

Thank you for your business.
This invoice covers the work agreed in *February*.
```

## 1. Adopt the template

Run `adopt` on your project's main file. The project's folder becomes the quill:

```sh
npx quillmark adopt main.typ
```

Or name a template on [Typst Universe](https://typst.app/universe/). The quill goes in a new folder:

```sh
npx quillmark adopt @preview/<template>
```

The example file becomes the plate, unchanged, and the quill has no fields yet. `adopt` adds the [packages](typst-backend.md#typst-packages) it imports under `packages/`, and the fonts the Typst CLI carries under `assets/fonts/`.

- **Your own project:** move out files that don't belong in the quill, and fill in `license`, `author` and `homepage` under `quill:`. A Universe template brings its own.
- **A Universe package with no template:** write a `main.typ` that uses it as its README shows, and adopt that.
- **`unknown font family`:** the template names a font `adopt` doesn't have. Add its files under `assets/fonts/` if their license allows ([Fonts](typst-backend.md#fonts)). The Libertinus Serif that `adopt` adds covers Latin only and has no semibold.
- **A package or font you need later:** use it in the plate, then run `npx quillmark adopt` again with no file. Don't copy it in by hand.

## 2. Save a reference

Render the quill before you declare any field. Afterwards, `--blank` renders an empty form instead.

```sh
npx quillmark render --blank -o ../reference.pdf
npx quillmark render --blank -o ../reference.docx
```

These are the template's own pages, and what the finished quill must match. Keep them outside the quill, so they are not packed with it.

## 3. Declare the fields

Each argument the example file sets becomes a field in [`Quill.yaml`](quill-yaml-reference.md), with the example's value as its `example`. Field names are `snake_case`, so `tax-rate` becomes `tax_rate`.

```yaml
schema:
  document:
    description: Write a covering note, or leave it out.
    body:
      example: >
        Thank you for your business.
        This invoice covers the work agreed in **February**.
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
        description: Small print at the foot. Leave blank for none.
      seller:
        type: object
        title: From
        properties:
          name:
            type: text
            example: Birdorbs Design Studio
            description: Your trading name.
          address:
            type: text
            shape: lines
            example: "214 Baseline Street\nSerifton, PA"
            description: Your address, one line each.
```

Write each `description` for someone who has never seen the template. Leave out an argument the example never sets, and the template's default applies. Give a field a `default:` only where a blank would break or misprint the page.

### Choose a type

| In the template | In `Quill.yaml` | Passed as |
|---|---|---|
| a `str` the template only prints | `text` | `qm.ink` |
| a `str` it measures, splits, compares or stores | `text` | `qm.str` |
| a `str` taking one of a few values | `enum` + `values:` | the value |
| content, `[..]` | `richtext`; `text` with `shape: lines` for an address | `qm.ink` |
| a `datetime` | `date`; `default: today` for `datetime.today()` | the value |
| an `int`, a `float`, a `bool` | `integer`, `number`, `boolean` | the value |
| an array of strings | `array` of `text` | the value; `.map(qm.str)` where computed |
| an array of dictionaries | `array` of `object`, a table of rows | the value |
| a dictionary | `object`, a group in the editor | a dictionary built key by key |
| `none` for "leave this out" | the type its example gives it | `if value != <blank> { .. }` |
| the trailing body | the Markdown body, never a field | the body, printed only where it is not `""` |
| an image the writer supplies | [`image`](typst-backend.md#writer-supplied-images) | `qm.image` |
| a logo, a color, a length, a function | no field: it stays a literal in the plate | the literal |

### Convert the body

The body's `example`, and any `richtext` field's, is Markdown:

| Typst | Markdown |
|---|---|
| `*bold*` | `**bold**` |
| `= Heading` | `## Heading` |
| `+ item` | `1. item` |
| `#link("u")[t]` | `[t](u)` |
| `#footnote[..]` | `[^1]`, with a [note](../authoring/markdown-syntax.md#footnotes) |
| `#lorem(n)` | the words it prints |
| a labeled `#figure` | a [caption](../authoring/markdown-syntax.md#figures) with `{#fig:x}` |
| `@fig:x` | `@fig:x` |
| `#cite(<key>)` | `[@key]`, with the `.bib` file in a [`bibliography` field](quill-yaml-reference.md#bibliography) |

Leave out the template's own functions where they are called inside a sentence.

## 4. Fill in the plate

In the plate, replace each literal with its field:

```typst
#import "@local/quillmark-helper:0.2.0" as qm
#import "@preview/crisp-invoice:1.2.0": invoice

#let d = qm.data

#show: invoice.with(
  number: qm.str(d.number),
  date: d.date,
  seller: (
    name: qm.str(d.seller.name),
    address: qm.ink(d.seller, "address"),
  ),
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

- **The logo and the accent color stay as they were.** They belong to the design, so no writer fills them in.
- **A value the template only prints goes through `qm.ink`.** A click on it in the preview then opens its field ([Print with `ink`](typst-backend.md#print-with-ink)). Text in a table row is clickable without it. A number the template formats or sums is not clickable.
- **A value the template computes with goes through `qm.str`.** A `text` field arrives as content, and a string method needs a string ([Text as a str](typst-backend.md#text-as-a-str)). That text is not clickable.
- **A blank may not be what the template tests for.** This template leaves the notes out when they are `none`, but a blank `richtext` is `""`, so the plate turns one into the other. For a template that tests against `""`, pass `if value != "" { qm.ink(..) } else { "" }`. Where a template calls a method on a date or an enum, give the field a `default:` ([Blank values](typst-backend.md#blank-values)).

### Repeated entries

Some templates fill the body with calls to their own functions, each followed by prose, such as a CV's `#work(..)` and `#edu(..)`. Make each function a [card kind](quill-yaml-reference.md#card-kinds): its arguments are the card's fields, and the prose after it is the card's body. A heading between entries is a `section` kind that declares a [`title`](quill-yaml-reference.md#card-level-title). The plate walks `qm.data.at("$cards", default: ())` in order and branches on each card's `$kind`.

## 5. Compare

Render the example document and put it beside the reference from step 2:

```sh
npx quillmark render -o ../compare.pdf
npx quillmark check --strict
```

The two match line for line, except that quote marks from a field print curly. Any other difference is a field wired wrong. With card kinds, the example document shows each kind once, so compare a document that holds the example file's own entries.

Render a `.docx` too, and read its [`docx::` warnings](typst-backend.md#word). None is a reason to edit the template.

Then run `npx quillmark serve --watch --open`, clear the editor and look at the blank page. The template may print a label with nothing under it. If that matters, make the smallest edit that hides it in the template's copy under `packages/`, and note it beside the change.
