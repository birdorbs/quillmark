---
title: "Creating Quills"
description: "Build a document format with Quillmark: lay a quill with quillmark, open it in studio beside the live page, and change the quill's fields and layout step by step."
---

A quill is a document format: the fields a document fills in, the layout that prints them, and the assets the layout uses. A quill is a directory holding a `Quill.yaml`. This tutorial lays one quill, opens it in **studio** (a form beside a live page), and then changes the quill one step at a time.

You need [Node.js](https://nodejs.org) 22 or later. Nothing else is installed by hand.

The quill here uses the `typst` backend, which draws each page from a Typst file you write. If you already have a PDF form to fill, the `acroform` backend fills that form instead: start at the [PDF Form Backend (acroform)](acroform-backend.md).

## 1. Start a quill

```sh
npx quillmark@latest init letter
cd letter
npx quillmark studio --open
```

`init` lays one working quill, a letter. `studio` opens it: the letter's form is on one side and its rendered page on the other. Edit a field and the page repaints. Click text on the page and the form jumps to the field that printed it.

Keep it running. When you save a file in the quill, studio reloads it and repaints the document you have open.

[quillmark & studio](quillmark.md) covers the tool itself. This page is about the quill.

## 2. What `init` wrote

```
letter/
├── Quill.yaml
└── plate.typ
```

The directory is the quill, and it is two files:

- **`Quill.yaml`**: the quill's name and version, and the fields a document fills in.
- **`plate.typ`**: the [Typst](https://typst.app/docs/tutorial/) file that lays out the page. Each quill with the `typst` backend has a plate.

The filled-in letter studio opens is the quill's **example document**. It has no file of its own: each field declares an `example:` in `Quill.yaml`, and the example document is the quill with every one of them filled in.

quillmark can pack the directory into one file, `letter-0.1.0.quill`, which carries the quill whole. Several quills, or several versions of one, sit in one directory as `quills/<name>/<version>/`: [Several quills](quillmark.md#several-quills) covers that layout.

The next five steps read these files one idea at a time.

## 3. Fields

`Quill.yaml` opens with the quill's identity:

```yaml
quill:
  name: letter
  version: 0.1.0
  backend: typst
  description: A letter hung from a margin column, with a monogram, enclosures and numbered P.S. notes
  license: CC0-1.0
```

`name`, `version`, `backend` and `description` are all required, and `name` is `snake_case`. `license` names the terms the quill is shared under; `init` writes `CC0-1.0` until you name your own. A first line of `# yaml-language-server: $schema=https://quillmark.dev/schemas/quill.schema.json` points an editor at the [schema of `Quill.yaml`](quill-yaml-reference.md#editor-support), so it completes keys and flags a typo as you type. The `schema:` block declares what a document holds. `main` is the document itself, and under `main.fields` are its fields. The first two are plain text:

```yaml
schema:
  main:
    description: A letter from one person to another.
    body:
      description: The letter, as plain paragraphs.
    fields:
      sender:
        type: text
        example: Ada Lovelace
        description: Your name, as it appears in the letterhead and the signature. Its initials draw the monogram.
      recipient:
        type: text
        example: Mr. Babbage
        description: Who the letter is addressed to.
```

`description` is the help an author reads under the field. `example` is a made-up value that shows the field filled in: studio opens on it, and nobody's document keeps it.

`plate.typ` prints them:

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#let words = qm.str(qm.data.sender).split(" ").filter(w => w != "")

#text(size: 30pt, weight: 200, qm.ink(qm.data, "sender"))

#if qm.data.recipient != "" { main[Dear #qm.ink(qm.data, "recipient"),] }

#main(qm.data.at("$body", default: ""))
```

These are excerpts: in the file the name sits in the letterhead's `row`. The letter hangs from a margin column, and the plate defines two functions for it near the top. `row(aside, body)` sets a small note in the margin beside what it belongs to, and `main(body)` indents everything else past the margin.

The plate reads the document through the helper package, imported `as qm`:

- **`qm.data`** holds the document's values. Use it to compute: `qm.data.recipient != ""` tests whether a recipient was given.
- **`qm.str(qm.data.sender)`** reads a text value as a string. The plate splits it into words and draws the monogram from the first and last initials, so the circle above the name changes as you type one.
- **`qm.ink(qm.data, "sender")`** prints a field. Text printed this way stays linked to its field, which is what lets a click on the page in studio find the field.
- **`$body`** is the Markdown under the document's fields. It is there because `main` declares `body:`; a quill with no prose, such as a certificate or a form, leaves `body:` out.

A field nobody filled in arrives as its **blank**: `""` for text. The plate checks for it, so an empty letter prints no stray "Dear ,". Every plate has to render a document with every field blank, because that is the document an author starts from.

The starter bundles no font, so it renders in the built-in face, which comes in every weight: the letterhead sets the name thin at `weight: 200`, and the signature prints it again thin, italic and tilted. See [Fonts](typst-backend.md#fonts).

The body is Markdown, and two `#show` rules above it dress what a writer may put there: a `>` quote stands indented behind a rule in the ink colour, and a `#` heading prints as a subtitle in small tracked capitals.

To pick between `text`, `richtext` and `enum`, see [Picking a text type](#picking-a-text-type) below.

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
#row(
  [#label[Date] \ #qm.ink(qm.data, "date", "[month repr:long] [day padding:none], [year]")],
  if qm.data.subject != "" { text(size: 17pt, weight: 300, fill: accent, qm.ink(qm.data, "subject")) },
)
```

The date hangs in the margin beside the subject. `label` is the plate's own function for small tracked capitals. `qm.data.date` is a Typst `datetime`, for comparing or taking apart. See [Dates](typst-backend.md#dates).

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

An enum can also be blank, `""`, so the plate checks for it. The words here are drawn by the plate rather than printed with `qm.ink`, so `qm.region("closing")` is what links them back to the field. See [Tying Composed Content to a Field](editor-regions.md#tying-composed-content-to-a-field).

`ink` is a second enum, and the plate maps its ids to colours the same way: `inks.at(qm.data.ink, default: inks.graphite)` is the colour of the monogram, the subject and the rules, and the default covers the blank.

List only real choices in `values`. Quillmark supplies the blank itself, and declaring `""` is a load error. See [the blank](quill-yaml-reference.md#the-blank-values-is-for-choices-not-for-the-absence-of-one).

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

An `array` is an ordered list of one `items:` type, and `max` is how many the page holds. Its blank is the empty list. In the plate it is a Typst array, so the plate counts it for the heading and prints each element by its index:

```typst
#let enclosures = qm.data.enclosures
#row(
  if enclosures.len() > 0 {
    label[#if enclosures.len() == 1 [Enclosure] else [Enclosures (#enclosures.len())]]
    for i in range(enclosures.len()) { block(qm.ink(qm.data, "enclosures." + str(i))) }
  },
  {
    // the closing and the signature
  },
)
```

The list hangs in the margin beside the signature.

Add an enclosure in studio and the count in the heading follows.

## 7. A card

A **card** is a repeatable part of a document, such as a P.S. note. `Quill.yaml` declares each kind of card under `schema:`, beside `main`:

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

In a document, each card is its own `~~~` block naming its kind, followed by its own Markdown body. Studio's **Edit source** view shows the example document's:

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
#for (i, card) in postscripts.enumerate() {
  row(text(size: 11pt, style: "italic", fill: accent, "P." * (i + 1) + "S."), card.at("$body"))
}
```

A card kind can declare fields of its own. See [Body, arrays, and cards](typst-backend.md#body-arrays-and-cards) and [Card kinds](quill-yaml-reference.md#card-kinds).

## 8. Add a field

Now change the quill. Add a title to print under the signature. In `Quill.yaml`, under `schema.main.fields`:

```yaml
      signer_title:
        type: text
        default: ""
        example: Translator
        description: Your title, printed under your name. Leave blank for none.
```

At the end of the signature in `plate.typ`, after `text(weight: "bold", qm.ink(qm.data, "sender"))`:

```typst
    if qm.data.signer_title != "" [ \ #qm.ink(qm.data, "signer_title")]
```

Save both files. Studio's form has a new field, holding the `example:` you gave it, and what you type in it prints under the signature.

Then run the gate:

```sh
npx quillmark check
```

`check` renders the quill's empty, blank and example documents. It fails on a document that does not render, and on any error or warning the example draws, such as an `example:` that is not its field's type.

## 9. Render to a file

quillmark renders a quill's example, its blank form or a document to a PDF, a Word file or PNGs with no browser, and the native `quillmark` [CLI](../cli/reference.md) renders and checks the same way without Node. The [quillmark README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#readme) has the commands.

A packed quill carries every file in its directory, so keep documents and renders beside the quill, not inside it.

## Picking a text type

Three types hold text, and two questions pick one:

1. **Is the set of allowed values closed?** Then it is an `enum`.
2. Otherwise: **should `*text*` render as emphasis, or stay literal?** (`richtext` over `text`.)

`text` and `richtext` are one line; `shape: lines` admits line breaks, and `shape: blocks` on a `richtext` admits lists, headings and other blocks. A name, a URL or a reference key is a one-line `text`, and an abstract or a summary is a `richtext`. The letter needs no `richtext` field: its prose is the document body, which is already rich text. A plate that computes with a `text` value (`split`, a comparison, `set document(author: ..)`) reads it through [`qm.str`](typst-backend.md#text-as-a-str).

Pick before documents exist. Changing a declared type reinterprets every value already stored in that field, and `text` → `richtext` is lossy: see [Choosing among `enum`, `text`, and `richtext`](quill-yaml-reference.md#choosing-among-enum-text-and-richtext).

Use `default` for the value most authors will accept as-is. A field with no `default` is one the author is expected to answer; left unanswered, it renders its blank. See [`default`](quill-yaml-reference.md#default). For every field type, UI hint and constraint, see the [Quill.yaml Reference](quill-yaml-reference.md).

## A larger plate

`status_report` puts the same ideas in a longer plate: card kinds with fields of their own, a date on each card, and an enum mapped to a banner. Read its [`Quill.yaml`](https://github.com/birdorbs/quillmark/blob/main/crates/fixtures/resources/quills/status_report/0.2.0/Quill.yaml) beside its [`plate.typ`](https://github.com/birdorbs/quillmark/blob/main/crates/fixtures/resources/quills/status_report/0.2.0/plate.typ).

Three things it adds to the letter:

- **Printing a card's fields.** Every card in the loop arrives through one variable, so `qm.ink(card, "title")` prints the field of that card, and `qm.ink(card, "due", ..)` formats its date. Compute with `card`, print with `qm.ink(card, ..)`. See [Print with `qm.ink`](editor-regions.md#print-with-ink).
- **A guard on a blank enum.** An `else` on a branch over the declared values would also catch the blank and print a state nobody picked, so the plate tests `qm.data.state != ""` first.
- **`#set` rules.** Page and text defaults are ordinary Typst. See [Typesetting](typst-backend.md#typesetting).

## Next steps

- [quillmark & studio](quillmark.md): what quillmark, studio and a folder of quills are, and where quillmark's reference lives
- [Quill.yaml Reference](quill-yaml-reference.md): every field type, UI hint, card kinds, and the `typst` section
- [Typst Backend](typst-backend.md): reading data, card loops, and the helper package
- [Quill Versioning](versioning.md): when a change needs a new version directory
- [Typst's tutorial](https://typst.app/docs/tutorial/): the language a plate is written in

**Tip:** A quill ships everything in its directory except `.git/`, `target/`, `node_modules/` and `out/`, and what [`quill.exclude`](quill-yaml-reference.md#quill-section) lists; a `.gitignore` excludes nothing, so list scratch files under `exclude`.
