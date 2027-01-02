---
title: "Write a plate"
description: "Write a quill's Typst plate: read fields through the qm helper, print them so a click opens the field, and cover the blank form."
---

A plate is the Typst file that lays out a quill's documents. It reads the document's fields through a helper, `qm`, and Quillmark compiles it to PDF, SVG, PNG or Word. Keep `npx quillmark serve --watch` open while you write, and run `npx quillmark check <quill>` before you hand the quill over.

The plate is `plate.typ` at the quill root. Layout itself is Typst: the [Typst tutorial](https://typst.app/docs/tutorial/) teaches it, and [A larger plate](creating-quills.md#a-larger-plate) is a worked example. This page covers what Quillmark adds.

## Read a field

A plate imports the helper as a module, under a name of its choosing. The module form is the only import accepted.

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#qm.ink(qm.data, "subject")           // print a field
#qm.str(qm.data.subject).len()        // compute with a text field
#qm.data.at("$body", default: "")     // a `$` key
```

The rule: **compute with `qm.data.x`, print with `qm.ink(..)`, claim composed content with `qm.region(..)`.**

Every field arrives at its native Typst type: a `date` as a `datetime`, a number as an int or float, an `object` as a dictionary. The exception is `text` and `richtext`, which arrive as Typst content, already turned into markup. This holds inside an `object` or an array row too.

Whether a key can be absent decides the accessor:

| Key | Accessor | Why |
|---|---|---|
| A field declared in `Quill.yaml` | `qm.data.subtitle` | Always present: the writer's value, else the schema `default:`, else its [blank](#blank-values). |
| `$kind`, `$title`, `$body`, `$cards`, `$path` | `qm.data.at("$body", default: "")` | Typst identifiers exclude `$`, and `$title` and `$body` exist only where the card kind declares a `title:` and a `body:`. |
| An undeclared key | none | The plate never sees one, though a document writes it. Declare every key the plate reads. |

A declared field is always present, so test its value and put its default in `Quill.yaml`: an `.at(.., default: ..)` on one never fires.

### Text as a str

A `text` value is content, and Typst computes only with a `str`: `set document(author: ..)`, `upper`, `split`, `len` and `==` take no content. `qm.str(value)` returns the value's string:

```typst
#set document(author: qm.str(qm.data.author))
#let office = upper(qm.str(qm.data.office))
#let recipients = qm.data.memo_for.map(qm.str)       // an array of text
#if qm.str(qm.data.status) == "final" [ … ]
```

A blank value (`""`) and `none` pass through unchanged. On a `richtext` value `qm.str` drops the formatting.

### Dates

A filled `date` or `datetime` field is a native `datetime`. A blank one is `none`, so test it before you call a method on it.

```typst
#if qm.data.issued != none and qm.data.due != none [
  Issued in #qm.data.issued.year(), with #(qm.data.due - qm.data.issued).days() days to pay.
]
#qm.ink(qm.data, "issued", "[day padding:none] [month repr:long] [year]")  // printed
```

`qm.ink` on a date takes the patterns `datetime.display` takes. `datetime.today()` returns the render date, the same date a [`today` field](quill-yaml-reference.md#today) renders as.

## Print with `ink`

`qm.ink(dict, key)` prints a field. `dict` is `qm.data`, a card, an object, a table row, or a [`roster`](#matrices) row's `value`. `key` is one or more steps from it: `"owner"`, `"address.city"`, `"tags.0"`.

```typst
#let action(item) = [#qm.ink(item, "owner"), due #qm.ink(item, "due", "[month]/[day]")]

#for item in qm.data.actions.filter(a => a.status == "open") {
  action(item)
}
```

In a live preview, a click on the page opens the field that printed it. Ink keeps that link through a function, a loop, a `filter` or `sort`, or a package. A `text` or `richtext` field printed directly (`#qm.data.subject`) keeps it too. No other read does: `#qm.data.count`, `#qm.data.issued.display(..)` and `#qm.str(qm.data.subject)` render correctly, no click reaches them, and nothing warns.

| Address holds | `qm.ink(x, "<key>")` returns |
|---|---|
| `enum`, `integer`, `number`, `boolean` | content printing what `#x.<key>` prints |
| `text`, `richtext` | the content `x.<key>` already is |
| `date`, `datetime` | its default display (`2026-03-04`), or the pattern you pass |
| an array of those | an array of their ink; one element is `"tags.0"` |
| a blank value | `none` |
| an object, a table, a matrix | `none`: address a value inside, `"address.city"` |

Styling that wraps ink keeps the link: `upper`, `text(..)`, `strong`, `align`, a `box`. Computing from the value breaks it (`calc.round`, `.slice(..)`, `+` with a string). [Claim](#tying-composed-content-to-a-field) that result.

`qm.data`, every card and every object carry `$path`, their address prefix. A plate that loops over an object's keys, or spreads it into a call (`f(..row)`), skips the `$`-prefixed keys.

### Blank values

A plate must render three documents that `npx quillmark check` tries: the empty one, where every field arrives at its blank; the blank form, with each `default:` filled in and one empty card of each kind; and the example. Look at the blank form too, since a label over an empty card passes the check: `npx quillmark render --blank`.

| Declared type | Blank in the plate | Guard |
|---|---|---|
| `text`, `richtext` | `""` (a filled value is content) | `qm.data.f != ""` |
| `enum` | `""`, never one of its `values:` | `qm.data.f != ""` |
| `enum` with `variants:` | `(value: "")` | `qm.data.f.value != ""` |
| `date`, `datetime`, `image` | `none` | `qm.data.f != none` |
| `integer`, `number` | `0` | `qm.data.f != 0` |
| `boolean` | `false` | `qm.data.f` |
| `array` | `()` | `qm.data.f.len() > 0` |
| `object` | a dictionary of its properties, each at its blank | guard the properties |
| `matrix` | `(:)` | `row.held` on each [`roster`](#matrices) row |
| any optional type (`integer?`, `boolean?`) | `none` | `qm.data.f != none` |

```typst
#if qm.data.subtitle != "" [Subtitle: #qm.ink(qm.data, "subtitle")]

#if qm.data.classification.value == "CUI" [
  Controlled by #qm.ink(qm.data, "classification.controlled_by")
]
```

Read a variant's fields only inside the branch that selects it. A branch on an enum needs a case for `""`.

The `0` and `false` guards cannot tell an unanswered field from a written `0` or `false`. Where that matters, declare the type optional (`integer?`), and the unanswered field arrives as `none`:

```typst
#if qm.data.quorum == none [
  _Quorum not recorded._
] else [
  A quorum of #qm.ink(qm.data, "quorum") was established.
]
```

Printing `none` places nothing. Arithmetic, comparison and `for` reject `none`, so test `!= none` first.

## Body, arrays, and cards

The body is under `$body`, on a card whose kind declares `body:`. Cards are under `$cards`, each with its own `$kind`, fields and `$body`:

```typst
#qm.data.at("$body", default: "")

#for author in qm.data.authors [- #author]

#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind") == "product" {
    [Product: #qm.ink(card, "name"). #card.at("$body", default: "")]
  }
}
```

Branch on the kinds the plate knows. `qm.data.at("$body", default: "") != ""` is true only when the body has text.

`$body` is content: a sequence whose `.children` are text, spaces, `parbreak`, and `enum.item` or `list.item` with a `.body`. A plate that numbers paragraphs itself walks them and prints each piece as it comes, so it stays click-to-edit.

### Matrices

A [`matrix`](quill-yaml-reference.md#matrix-a-vocabulary-the-author-ticks) arrives as the members the document ticks, each keyed by id. `qm.roster(dict, key)` returns every member, ticked or not, so the plate can print every box:

```typst
#for row in qm.roster(qm.data, "qualifications") {
  qm.region(row.path)[#(if row.held [\[x\]] else [\[ \]]) #row.title]
  if row.held [: #qm.ink(row.value, "detail")]
  linebreak()
}
```

Each row is `(id, title, held, value, path)`, in roster order, then any items an open matrix's document adds. `value` is the member's columns, `none` where unticked. Claiming `path` with `qm.region` makes an unticked box clickable. `title` is a `str`; to print an added item's title click-to-edit, guard with `row.held and "title" in row.value` and use `qm.ink(row.value, "title")`.

### Papers

A body's figures, references, citations, footnotes, equations and tables are Typst's own elements, so the plate's `set` and `show` rules and its `numbering` reach them. A plate that draws a paper needs only to draw the bibliography:

```typst
#set heading(numbering: "1.1")
#set math.equation(numbering: "(1)")

#qm.data.at("$body", default: none)
#let works = qm.data.at("$bibliography")
#if works != none { bibliography(works, style: "ieee") }
```

- `$bibliography` is there where the quill declares [`bibliography:`](quill-yaml-reference.md#bibliography): `bytes`, or `none` where the document has none or no entry reads. A citation whose bibliography the plate never draws prints as typed.
- A card's label, `# section :: Method {#sec:method}`, is on its title, so a [reference](../authoring/markdown-syntax.md#references-and-citations) to the card finds the heading or figure the plate prints the title in and reads its number. Print the title once, from `card.at("$title")` or `qm.ink(card, "$title")`: words rebuilt from it, with `qm.str`, carry no label. A template's own `show ref` rule does not reach these references.
- A figure holding a table is `kind: table`, a code block `kind: raw`, and an image `kind: image`. Restyle one with `#show figure.where(kind: raw): set figure(supplement: [Code])`.
- Equations draw in the built-in Noto Sans Math. For another math font, bundle it and write `#show math.equation: set text(font: "Libertinus Math")`.

## Tying composed content to a field

`qm.region(field, body)` links content the plate composes, such as a banner or a computed number, to a field. It returns `body` unchanged.

```typst
#let banner(level) = box(stroke: 1pt, inset: 6pt, upper(level))

#qm.region("classification.value", banner(qm.data.classification.value))

#for row in qm.data.expenses {
  qm.region(row.at("$path") + "amount")[#calc.round(row.amount, digits: 2)]
}
```

`field` is an address: a field name, an array element such as `"refs.2"`, or a path built from a `$path`. For an enum with `variants:`, the choice is at `.value`. A region covers only content not already linked, so `qm.ink` output and a `richtext` field inside it keep their own fields.

A card's `$path` ends in a separator, so appending a field name or `$body` spells that card's address. Each call claims on its own, so a claim per card gives one region per card:

```typst
#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind") == "note" {
    qm.region(card.at("$path") + "$body", card.at("$body", default: ""))
  }
}
```

A footnote, float or `#place` is never claimed from outside. Put the `qm.region` inside it: `#footnote[#qm.region("citation")[...]]`.

`npx quillmark check --regions <quill> doc.md` lists every filled field no click reaches. It reports them and does not fail the check. A quill rendered only to files can skip claims.

## Warn that a value does not fit

A box of fixed size can shrink or cut off what it holds, and only the plate knows. `qm.warn(field, message)` says so: a render prints the message with the field it names, the app's editor shows it at the field, and the document still renders. `field` takes the addresses `qm.region` takes. The warning is content and fires only where it is placed, so a function joins it to the text it returns: `return qm.warn(..) + value`. A warning that belongs to no one field takes `none` for its field.

```typst
#context {
  let subject = qm.ink(qm.data, "subject")
  if measure(subject, width: 6cm).height > 1cm {
    qm.warn("subject", "This subject is too long for its box. Shorten it to fit two lines.")
  }
  box(width: 6cm, height: 1cm, clip: true, subject)
}
```

Write the message for the person writing the document. A document held to one page can warn the same way, from the end of the plate:

```typst
#context if here().page() > 1 {
  qm.warn(none, "This runs past one page.")
}
```

## Page setup

A header or footer prints fields with `qm.ink`, as the body does:

```typst
#set page(
  paper: "us-letter",
  margin: 1in,
  header: align(center, qm.ink(qm.data, "marking")),
  footer: context align(right)[Page #counter(page).display("1 of 1", both: true)],
)
#set text(font: "Figtree", size: 11pt, lang: "en")
```

## Fonts

A quill carries its own fonts: every `.ttf`, `.otf`, `.ttc` and `.otc` anywhere in it loads, and `assets/fonts/` is the convention. Name one by family: `#set text(font: "Figtree")`. Typst takes the words for a width or a weight off a family's name, so IBM Plex Sans Condensed is `text(font: "IBM Plex Sans", stretch: 75%)`.

Fonts installed on the machine are never read, so `#set text(font: "Arial")` finds nothing unless the quill ships Arial. A quill with no fonts renders in the built-in Roboto, and a family name nothing supplies falls back to it with a warning. A letter your fonts lack can draw in the built-in math font, which has plain Greek letters and no accented ones, with no warning: ship a font for each script your writers use. Carry only fonts you may redistribute.

An app can add a font library to its engine. Those fonts reach only text a writer sets in a [font family](../authoring/markdown-syntax.md#font-family), never the plate's own choices. Ship every face the plate names.

## Images

A plate draws any file of its quill by path: `"assets/logo.svg"` relative to the plate, `"/assets/logo.svg"` from the quill root. `read`, `json` and `csv` work the same way. Files under `packages/` belong to their package and are not reachable by path.

```typst
#image("/assets/logo.svg", width: 2cm)
```

### Writer-supplied images

A picture the writer supplies is an attachment: bytes the app hands over under a key, never a file of the quill or a web address. A key is a relative path such as `images/logo.png`, of ASCII letters, digits, `.`, `-` and `_`. `npx quillmark` reads attachments from the files beside the document. An attachment is a PNG or JPEG, and one that is too large or unreadable draws nothing and warns.

An `image` field draws where the plate calls `qm.image`, with any named argument Typst's `image` takes:

```typst
#qm.image(qm.data, "logo", decorative: true, width: 3cm)
#figure(qm.image(qm.data, "photo", width: 100%), caption: [Site photo])
```

`qm.image` gives `none` for an unanswered field or a missing attachment. An image with no `alt`, in its field or as an argument, warns; `decorative: true` marks a logo or rule that needs none.

A markdown image in a `richtext` field names an attachment too. Alone in its paragraph it draws as a block, sized by the plate's `set image` rules. Beside text it is one em tall.

## Typst packages

Quillmark never downloads a package. A plate imports only packages the quill carries under `packages/`, one directory each with its `typst.toml`. `npx quillmark adopt` copies a Typst Universe package and its dependencies there ([Wrap a Typst template](wrapping-typst-templates.md)). A package of your own looks like this:

```toml
# packages/my-helper/typst.toml
[package]
name = "my-helper"
version = "0.1.0"
entrypoint = "lib.typ"
```

```typst
#import "@local/my-helper:0.1.0": letterhead
```

The manifest's `name` and `version` are what the plate imports; the directory name does not matter. A package copied from Typst Universe sets `namespace = "preview"`, and so does each of its dependencies, so they import each other as published.

A plate imports the quill's other `.typ` files by path. A module reads fields by importing the helper itself.

## Form fields

`qm.form-field` places a fillable text box in the PDF, and `qm.signature-field` an unsigned signature box. SVG and PNG reserve the space, and Word leaves the field out. For checkboxes or dropdowns, write a [PDF form quill](acroform-backend.md). Quillmark signs nothing: sign the PDF with Acrobat, pyHanko or another tool.

```typst
#qm.form-field("full_name", value: qm.str(qm.data.name), field: "name")
#qm.form-field("bio", value: qm.str(qm.data.bio), multiline: true, height: 80pt)
#qm.signature-field("approver", width: 220pt, height: 60pt)
```

The first argument is the widget's name in the PDF, unique in the document. Pass a `text` field's value through `qm.str`. Both functions take `width`, `height` and `tooltip`, and a text box also takes `multiline`, `font` (`"helvetica"`, `"times"` or `"courier"`), `size` and `align`. A value the box cuts off, or shrinks below 6 pt to fit, warns, and so does one with characters outside the Latin, Greek and Cyrillic alphabets, such as CJK or emoji, which print as `?`.

`field:` ties the box to a schema field, so a click on it in a live preview opens that field. It takes the addresses `qm.region` takes.

## Output formats

PDF and Word render as one file. SVG and PNG render one file per page, and only they take a page selection. A PNG renders at 144 ppi unless the render's `ppi` option says otherwise; 300 suits print.

Every PDF render aims for PDF/UA-1, the standard Section 508 checkers use. Where the document falls short, such as an image with no alt text or a first heading below level 1, the render succeeds as a plain tagged PDF and warns with each reason. A document with form fields is always a plain tagged PDF.

A PDF asks to print at actual size, so a card or an envelope keeps its measurements. Print dialogs that read the setting, such as Acrobat's, start there, and the reader can still pick another scale.

### Word

Every Typst quill exports to Word unchanged: ask for `docx`. Headings, lists, tables, footnotes, links, headers and footers, and equations become Word's own, and a page number printed from the page counter becomes Word's page field. What Word cannot hold raises a [`docx::` warning](https://github.com/birdorbs/quillmark/blob/main/prose/references/diagnostic-codes.md).

Where a plate draws structure itself, such as its own list, it marks it with a hint from `qm.hints`, which leaves the PDF unchanged. The [`quillmark-docx` documentation](https://docs.rs/quillmark-docx) lists each hint.

## Document title

A PDF's title is the render's `title` option, else the plate's `set document(title: ..)`, else the quill's `description`. To name each PDF by its document's title, where `document` declares `title:`:

```typst
#set document(title: qm.data.at("$title"))
```

A text field does as well: `qm.str(qm.data.subject)`. Print the title on the page with `qm.ink(qm.data, "$title")`.

## Typst version

Plates compile against Typst 0.15, and a feature added after it fails to compile. A release that moves Typst to a new minor version is a breaking change, and its [migration guide](../migrations/index.md) names the new version.
