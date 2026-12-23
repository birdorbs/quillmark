---
title: "Creating Quills"
description: "Build a quill, a document template: create a starter letter, open its form beside the live page, and change its fields and layout step by step."
---

Start from a small letter, open its form beside its page, and grow it one step at a time. You need [Node.js](https://nodejs.org) 22 or later.

A **quill** is a document template. The one here draws each page from a Typst file you write. To fill a PDF form you already have, start at [PDF Form Quills](acroform-backend.md) instead. To start from a Typst template you already have, [wrap it](wrapping-typst-templates.md). `npx quillmark --help` lists every verb and flag of the CLI used here.

## 1. Start a quill

```sh
npx quillmark@latest init letter
cd letter
npx quillmark serve --watch --open
```

`init` creates a working quill: a letter. `serve --watch` opens its form beside its rendered page. Edit a field and the page repaints. Click text on the page and the form jumps to the field that printed it.

Keep it running. The page repaints whenever you save a file in the quill, and shows errors without stopping.

## 2. What `init` wrote

The quill is two files:

- **`Quill.yaml`**: the quill's name and version, and the fields a document fills in.
- **`plate.typ`**: the [Typst](https://typst.app/docs/tutorial/) file that lays out the page.

The app opens the quill's **example document**, built from each field's `example:` in `Quill.yaml`. It has no file of its own.

## 3. Read the starter

`Quill.yaml` opens with the quill's identity. `name` is `snake_case`, and `license` names the terms you share the quill under.

```yaml
quill:
  name: letter
  version: 0.1.0
  backend: typst
  description: A one-page letter to make your own
  license: CC0-1.0
```

The `schema:` block declares what a document holds. `main` is the document itself:

```yaml
schema:
  main:
    title: Letter
    description: A letter from one person to another.
    body:
      example: |
        Thank you for your notes on the Analytical Engine. …
    fields:
      sender:
        type: text
        example: Ada Lovelace
        description: Your name, printed at the top and under the closing.
      recipient:
        type: text
        default: ""
        example: Mr. Babbage
        description: Who the letter is to. Leave blank for no greeting.
      date:
        type: date
        default: today
        example: 1843-07-02
        description: YYYY-MM-DD, or today to date the letter when it is rendered.
```

- **`description`** is the help a writer reads beside the field.
- **`example`** is a made-up value for the example document.
- **`default`** is what a document gets when it leaves the field out. A `date` of [`today`](quill-yaml-reference.md#today) is the date of the render.
- **`body:`** gives the document a Markdown body. A quill with no prose, such as a certificate, leaves it out.

`plate.typ` prints them:

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#set page(paper: "us-letter", margin: 1in)
#set text(size: 11pt)

#text(size: 16pt, weight: "bold", qm.ink(qm.data, "sender"))

#align(right, qm.ink(qm.data, "date", "[month repr:long] [day padding:none], [year]"))

#if qm.data.recipient != "" [Dear #qm.ink(qm.data, "recipient"),]

#qm.data.at("$body", default: "")

#v(1em)
Sincerely,

#qm.ink(qm.data, "sender")
```

- **`qm.data`** holds the document's fields. Use it to compute: `qm.data.recipient != ""` tests whether a recipient was given.
- **`qm.ink(qm.data, "sender")`** prints a field. Text printed this way stays linked to its field, so a click on the page finds it.
- **`$body`** is the Markdown under the document's fields.

A field nobody filled in arrives as its **blank**: `""` for text. The plate checks for it, so an empty letter prints no stray "Dear ,". Every plate must render with every field blank.

The starter bundles no font, so it renders in the built-in face. [Fonts](typst-backend.md#fonts) covers shipping your own.

## 4. Add a field

Print a title under the signature. In `Quill.yaml`, under `schema.main.fields`:

```yaml
      signer_title:
        type: text
        example: Translator
        description: Your title, printed under your name. Leave blank for none.
```

At the end of `plate.typ`:

```typst
#if qm.data.signer_title != "" { linebreak(); qm.ink(qm.data, "signer_title") }
```

Save both files. The form shows the new field, and what you type in it prints under the signature.

## 5. Add a choice

Let the writer pick the closing. Under `fields`:

```yaml
      closing:
        type: enum
        values: [sincerely, regards, thanks]
        default: sincerely
        description: The word before your signature.
```

An `enum` stores one of its `values`, which are ids rather than the words printed. The plate maps each id to its words. Replace the `Sincerely,` line:

```typst
#let closings = (sincerely: "Sincerely", regards: "Kind regards", thanks: "With thanks")
#if qm.data.closing != "" {
  qm.region("closing")[#closings.at(qm.data.closing),]
}
```

An enum can also be blank, so the plate checks for `""`. The words come from the plate and not from the field, so `qm.region("closing")` says which field a click on them opens ([Tying composed content to a field](typst-backend.md#tying-composed-content-to-a-field)).

## 6. Add a list

List what travels with the letter:

```yaml
      enclosures:
        type: array
        max: 6
        items: { type: text }
        example:
          - Sketch of the Analytical Engine
          - Notes A to G
        description: What travels with the letter.
```

An `array` is an ordered list of one `items:` type, and `max` is how many the page holds. In the plate it is a Typst array. Add at the end:

```typst
#let count = qm.data.enclosures.len()
#if count > 0 {
  [Enclosures (#count)]
  for i in range(count) {
    block(qm.ink(qm.data, "enclosures." + str(i)))
  }
}
```

Add an enclosure in the form, and the count follows.

## 7. Add a card

A **card** is a part of a document a writer can repeat, such as a P.S. Declare each kind of card under `schema:`, beside `main`:

```yaml
  postscript:
    title: P.S.
    description: A short note after the signature.
    body:
      example: |
        The diagrams follow by the evening post.
```

The plate reads every card from `$cards`, and here keeps the postscripts someone has written in:

```typst
#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind") == "postscript" and card.at("$body", default: "") != "" [
    P.S. #card.at("$body")
  ]
}
```

A card kind can declare fields of its own. [Card kinds](quill-yaml-reference.md#card-kinds) also says when a repeated part is a card and when it is a list of rows.

## 8. Check it

```sh
npx quillmark check
```

`check` renders the quill empty, as its blank form and as its example. It fails when one does not render, or when the example draws any error or warning, such as an `example:` of the wrong type.

## 9. Render to a file

`render` writes the page without a browser: the quill's example, its blank form, or a document of your own.

```sh
npx quillmark render                 # the example, as a PDF
npx quillmark render --blank -f docx # the blank form, as a Word file
```

## 10. Hand it over

A quill is ready for other people when three things hold:

- **`npx quillmark check --strict` passes**, with no warning left.
- **It survives real input.** Under `serve --watch`, clear the form and look at the blank page. Then paste a long paragraph into every field and add a few of each card: nothing should overlap or run off the page.
- **Its version is the one people will pin.** `init` started it at `0.1.0`, and it can change in place until you hand it over. After that, bump it as [Quill Versioning](versioning.md) says. Settle each field's type first: changing one changes how every stored value reads.

Then pack it into the one file an app loads:

```sh
npx quillmark pack                   # out/<name>-<version>.quill
```

Send that `.quill` to whoever runs the app, or [run the app](../app/index.md) over it yourself.

`pack` includes every file in the directory, even one a `.gitignore` lists, so keep documents and renders outside the quill or name them in [`quill.exclude`](quill-yaml-reference.md#quill-section).

## A larger plate

`status_report` puts the same ideas in a longer plate: card kinds with fields of their own, a date on each card, and an enum mapped to a banner. Read its [`Quill.yaml`](https://github.com/birdorbs/quillmark/blob/main/crates/fixtures/resources/quills/status_report/0.2.0/Quill.yaml) beside its [`plate.typ`](https://github.com/birdorbs/quillmark/blob/main/crates/fixtures/resources/quills/status_report/0.2.0/plate.typ).
