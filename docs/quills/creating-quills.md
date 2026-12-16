---
title: "Creating Quills"
description: "Build a document format with Quillmark: create a quill with quillmark, open its form beside the live page, and change the quill's fields and layout step by step."
---

Build a quill of your own: create a starter letter, open its form beside its live page, and change it one step at a time. You need [Node.js](https://nodejs.org) 22 or later.

The quill here draws each page from a Typst file you write. To fill a PDF form you already have, start at the [PDF Form Backend (acroform)](acroform-backend.md) instead. The [quillmark README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#readme) lists every verb and flag of the CLI used here.

## 1. Start a quill

```sh
npx quillmark@latest init letter
cd letter
npx quillmark serve --watch --open
```

`init` creates a working quill: a letter. `serve --watch` opens its form beside its rendered page. Edit a field and the page repaints. Click text on the page and the form jumps to the field that printed it.

Keep it running: under `--watch` the page repaints whenever you save a file in the quill, and shows errors without stopping.

## 2. What `init` wrote

The quill is two files:

- **`Quill.yaml`**: the quill's name and version, and the fields a document fills in.
- **`plate.typ`**: the [Typst](https://typst.app/docs/tutorial/) file that lays out the page.

The app opens the quill's **example document**: each field's `example:` from `Quill.yaml`, filled in. It has no file of its own.

## 3. Fields

`Quill.yaml` opens with the quill's identity:

```yaml
quill:
  name: letter
  version: 0.1.0
  backend: typst
  description: A letter on cream paper under a letterhead in spaced capitals, with enclosures and numbered P.S. notes
  license: CC0-1.0
```

`name`, `version`, `backend` and `description` are required, and `name` is `snake_case`. `license` names the terms the quill is shared under; `init` writes `CC0-1.0` until you name your own.

Your editor can complete keys and flag typos in `Quill.yaml`: see [Editor support](quill-yaml-reference.md#editor-support).

The `schema:` block declares what a document holds. `main` is the document itself, and its fields sit under `main.fields`. Two of them are plain text:

```yaml
schema:
  main:
    title: Letter
    description: A letter from one person to another.
    body:
      example: |
        I enclose my translation of Menabrea's paper, with the **notes** you suggested. …
    fields:
      sender:
        type: text
        example: Ada Lovelace
        description: Your name, as it appears in the letterhead, the signature and the foot of each page.
      # ...
      recipient:
        type: text
        example: Mr. Babbage
        description: Who the letter is addressed to.
```

`description` is the help a writer reads under the field. `example` is a made-up value that shows the field filled in: the app opens on it, and no writer's document keeps it.

`plate.typ` prints them (shortened here):

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#set document(author: qm.str(qm.data.sender), title: qm.str(qm.data.subject))

#text(size: 17pt, weight: 300, tracking: 0.24em, fill: accent, upper(qm.ink(qm.data, "sender")))

#if qm.data.recipient != "" [Dear #qm.ink(qm.data, "recipient"),]

#qm.data.at("$body", default: "")
```

The plate reads the document through the helper package, imported `as qm`:

- **`qm.data`** holds the document's fields. Use it to compute: `qm.data.recipient != ""` tests whether a recipient was given.
- **`qm.str(qm.data.sender)`** reads a text value as a string, for a place that takes no content: here the PDF's author.
- **`qm.ink(qm.data, "sender")`** prints a field. Text printed this way stays linked to its field, so a click on the page finds it.
- **`$body`** is the Markdown under the document's fields. It exists because `main` declares `body:`; a quill with no prose, such as a certificate, leaves `body:` out.

A field nobody filled in arrives as its **blank**: `""` for text. The plate checks for it, so an empty letter prints no stray "Dear ,". Every plate must render with every field blank: that is the document a writer starts from.

The starter bundles no font, so it renders in the built-in face. [Fonts](typst-backend.md#fonts) covers shipping your own.

## 4. A date

```yaml
    date:
      type: date
      default: today
      example: 1843-07-02
      description: YYYY-MM-DD, or today to date the letter when it is rendered.
```

`type: date` holds a calendar date, written `2026-01-15`. `default` is the value a document gets when it leaves the field out, and `today` is the date of the render. The plate prints it with a pattern:

```typst
#align(right, qm.ink(qm.data, "date", "[month repr:long] [day padding:none], [year]"))
```

`qm.data.date` is a Typst `datetime`, for comparing or taking apart ([Dates](typst-backend.md#dates)).

## 5. A choice from a list

```yaml
    closing:
      type: enum
      values: [sincerely, regards, thanks]
      default: sincerely
      example: regards
      description: The word before your signature.
```

An `enum` stores one of its `values`, which are ids rather than the words printed. The plate maps each id to its words:

```typst
#let closing-text = (sincerely: "Sincerely", regards: "Kind regards", thanks: "With thanks")
if qm.data.closing != "" {
  qm.region("closing")[#closing-text.at(qm.data.closing),]
}
```

An enum can also be blank, `""`, so the plate checks for it. List only real choices in `values`: Quillmark supplies the blank itself. The plate draws these words rather than printing them with `qm.ink`, so `qm.region("closing")` links them back to the field ([Tying Composed Content to a Field](editor-regions.md#tying-composed-content-to-a-field)).

`ink` is a second enum, mapped to colours the same way. In `inks.at(qm.data.ink, default: inks.graphite)`, the `default:` covers the blank.

## 6. A list

```yaml
    enclosures:
      type: array
      max: 6
      items:
        type: text
      example:
        - Sketch of the Analytical Engine, translated
        - Notes A to G
      description: What travels with the letter. The plate counts them.
```

An `array` is an ordered list of one `items:` type, and `max` is how many the page holds. Its blank is the empty list. In the plate it is a Typst array, which the plate counts for the heading and prints by index. `caps` is the plate's own function for small spaced capitals:

```typst
#let enclosures = qm.data.enclosures
#if enclosures.len() > 0 {
  caps[#if enclosures.len() == 1 [Enclosure] else [Enclosures (#enclosures.len())]]
  for i in range(enclosures.len()) {
    block(text(size: 9.5pt, qm.ink(qm.data, "enclosures." + str(i))))
  }
}
```

Add an enclosure in the form and the count in the heading follows.

## 7. A card

A **card** is a repeatable part of a document, such as a P.S. note. `Quill.yaml` declares each card kind under `schema:`, beside `main`:

```yaml
schema:
  main:
    # ...
  postscript:
    title: P.S.
    description: A short note after the signature. The second prints as P.P.S.
    body:
      example: |
        The diagrams follow by the evening post.
```

In a document, each card is a `~~~` block naming its kind, followed by its Markdown body. The **Edit source** view shows the example document's:

```markdown
~~~
$kind: postscript
~~~

The diagrams follow by the evening post.
```

The plate keeps the postscripts that have a body, then numbers them by position, so a second card prints as P.P.S. and a third as P.P.P.S.:

```typst
#let postscripts = qm.data.at("$cards", default: ()).filter(card => (
  card.at("$kind", default: none) == "postscript" and card.at("$body", default: "") != ""
))
#if postscripts.len() > 0 {
  v(2.4em, weak: true)
  grid(
    columns: (auto, 1fr),
    column-gutter: 1em,
    row-gutter: 1.35em,
    ..postscripts.enumerate().map(((i, card)) => (
      text(style: "italic", fill: accent, "P." * (i + 1) + "S."), card.at("$body"),
    )).flatten(),
  )
}
```

A card kind can declare fields of its own: see [Card kinds](quill-yaml-reference.md#card-kinds).

## 8. Add a field

Now change the quill: add a title to print under the signature. In `Quill.yaml`, under `schema.main.fields`:

```yaml
      signer_title:
        type: text
        default: ""
        example: Translator
        description: Your title, printed under your name. Leave blank for none.
```

At the end of the signature in `plate.typ`, after `block(caps(size: 8pt, fill: black, qm.ink(qm.data, "sender")))`:

```typst
  if qm.data.signer_title != "" { block(above: 0.6em, qm.ink(qm.data, "signer_title")) }
```

Save both files. The form shows the new field, and what you type in it prints under the signature. Then run the gate:

```sh
npx quillmark check
```

`check` renders the quill's empty, blank and example documents. It fails when one does not render, or when the example draws any error or warning, such as an `example:` of the wrong type.

## 9. Render to a file

`render` writes the page without a browser: the quill's example, its blank form, or a document of your own.

```sh
npx quillmark render                 # the example, as a PDF
npx quillmark render --blank -f docx # the blank form, as a Word file
```

The native [`qmcli`](../cli/reference.md) renders and checks the same way without Node.

## 10. Hand it over

A quill is ready for other people when three things hold:

- **`npx quillmark check --strict` passes**, with no warning left.
- **It survives real input.** Under `serve --watch`, clear the form and look at the blank page. Then paste a long paragraph into every field and add a few of each card: nothing should overlap or run off the page.
- **Its version says what it is.** A version below `0.1.0` is a draft that apps leave out. Set `1.0.0` when it is ready, and bump it as [Quill Versioning](versioning.md) says after that.

Then pack it into the one file an app loads:

```sh
npx quillmark pack                   # out/<name>-<version>.quill
```

Send that `.quill` to whoever runs the app, or [run the app](../app/index.md) over it yourself.

A packed quill carries every file in its directory but a few, and a `.gitignore` excludes nothing, so keep documents and renders outside the quill. [`quill.exclude`](quill-yaml-reference.md#quill-section) lists what else to leave out.

## Picking a text type

Three types hold text, and two questions pick one:

1. **Is the set of allowed values closed?** Then it is an `enum`.
2. Otherwise: **should `*text*` render as emphasis?** Then it is a `richtext`; if it stays literal, a `text`.

Pick before documents exist: changing a field's type changes how every stored value reads. See [Choosing among `enum`, `text`, and `richtext`](quill-yaml-reference.md#choosing-among-enum-text-and-richtext).

## A larger plate

`status_report` puts the same ideas in a longer plate: card kinds with fields of their own, a date on each card, and an enum mapped to a banner. Read its [`Quill.yaml`](https://github.com/birdorbs/quillmark/blob/main/crates/fixtures/resources/quills/status_report/0.2.0/Quill.yaml) beside its [`plate.typ`](https://github.com/birdorbs/quillmark/blob/main/crates/fixtures/resources/quills/status_report/0.2.0/plate.typ).
