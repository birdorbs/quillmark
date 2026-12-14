---
title: "Typst Backend"
description: "Typeset PDF, SVG, PNG and Word documents from Markdown with Typst: how Quillmark injects document fields into a Typst plate and compiles it."
---

The Typst backend generates PDF, SVG, PNG, and Word (DOCX) documents using the [Typst](https://typst.app/) typesetting system. It converts card-yaml payload fields to Typst markup, injects them into the plate via a generated helper package, and compiles to the requested format.

The plate is `plate.typ` at the quill root, found by name. A quill keeping it elsewhere names its path as [`typst.plate_file`](quill-yaml-reference.md#typst-section), and a quill with neither fails to render as `typst::plate_missing`.

## Typst Version

Plates compile against Typst 0.15. `qmcli --version` names the exact release after its own version, and a plate reads the same value as `sys.version`.

typst.app documents the newest Typst release, and its [changelog](https://typst.app/docs/changelog/) lists what each release adds. A plate using a feature added after 0.15 fails to compile.

A plate compiled by an older Typst than it needs fails at the first feature that Typst lacks. An `assert` on `sys.version` fails with the reason instead:

```typst
#assert(sys.version >= version(0, 15), message: "this plate needs Typst 0.15 or later")
```

A release that moves Typst to a new minor version is a breaking change, and its [migration guide](../migrations/index.md) names the new version.

## Document Title

A PDF's title is what a viewer shows in its title bar and a screen reader announces on open. It is the render's `title` option when one is given, else the plate's own `set document(title: ..)`, else the quill's `description`. Each is trimmed, and a blank one counts as absent, so `set document(title: none)` takes the description too. A plate that titles each document from its data sets it from a field:

```typst
#set document(title: qm.str(qm.data.subject))
```

## Accessibility

Every PDF render tries PDF/UA-1, the standard a Section 508 checker measures against, and nothing in `Quill.yaml` turns it on or off. Where Typst finds the document does not conform, such as an image with no `alt:` or an empty heading, the render still succeeds: it exports a plain tagged PDF and reports each reason as a `typst::pdf_ua` warning pointing at the source. A document with form fields always exports as a plain tagged PDF, with its widgets in the structure tree, and raises no warning.

## Data Access

Plates are plain Typst code. Document metadata reaches the plate as a Typst dictionary literal exposed by the virtual `@local/quillmark-helper` package, which a plate imports as a module under a name of its choosing:

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#qm.str(qm.data.title).len()            // a declared field: always present
#qm.data.at("logo", default: none)      // an undeclared key: may be absent
#qm.ink(qm.data, "title")               // the field printed, click-to-edit
```

The module form is the only import the backend accepts. `: *`, `: data, ink`, a bare `#import` or another version fails the render with `typst::helper_import` at the import line. Every helper name reaches the plate through the module, so none collides with the plate's own; a plate wanting a bare name binds it, `#let data = qm.data`.

The rule of thumb: **compute with `qm.data.x`, print with `qm.ink(..)`, claim composed ink with `qm.region(..)`.**

Every field arrives at its **native** Typst type — a `date` as a `datetime`, a number as an int or float, an `object` as a dict — with one exception: `text` and `richtext` arrive as Typst content, their text already lowered to markup, because the authored text *is* their rendering. This holds at every depth: a `date` declared inside an `object` or an `array` row is the same `datetime` a top-level one is.

### Text as a str

A `text` value is content, so it prints with its click target, but a plate that computes with it needs a `str`: `set document(author: ..)` takes no content, and neither do `split`, `len`, `str.replace` or a comparison. `qm.str(value)` returns the value's string, markup escapes, smart quotes and line breaks undone:

```typst
#set document(author: qm.str(qm.data.author))
#let office = upper(qm.str(qm.data.office))
#let recipients = qm.data.memo_for.map(qm.str)       // an array of text
#if qm.str(qm.data.status) == "final" [ … ]
```

Whitespace comes back normalized: a tab reads as a space, a no-break space as a space, whitespace at the end drops, and a run of blank lines reads as one. A blank value (`""`, whitespace only included) and an unanswered optional one (`none`) pass through unchanged. The string is computed, so it carries no region: print the value itself, or `qm.ink(..)`, where the click target matters. On a `richtext` value `qm.str` drops the formatting.

`qm.ink(dict, key)` prints a field by its address: `dict` is `qm.data`, a card, a typed dictionary or table row, or a [`roster`](#matrices) row's `value`, and `key` one or more steps from it: `#qm.ink(qm.data, "title")`, `#qm.ink(row, "org")`, `#qm.ink(qm.data, "address.city")`. It prints what the field prints and keeps the field's click target in an [editor preview](editor-regions.md#print-with-ink) however the plate passes it around. An address the schema does not have fails the render; blank content, a blank date, a typed dictionary and a matrix give `none`.

### Dates

A present `type: date` / `type: datetime` field is a native `datetime`; a blank date is `none` (so `#if qm.data.field != none` guards are unchanged):

```typst
#qm.data.issued.display("[day padding:none] [month repr:long] [year]")  // native string
#qm.data.issued.year()                                                   // components: int
#(qm.data.issued < qm.data.due)                                             // comparison, arithmetic
#some-package(date: qm.data.issued)                                      // any datetime-consuming package
#qm.ink(qm.data, "issued", "[day padding:none] [month repr:long] [year]")  // rendered, click-to-edit
#qm.ink(row, "due", "[year]")                                            // the same, for a row or card in hand
#if qm.data.issued != none { .. }                                        // presence
```

`datetime.today()` returns the render date the host supplied, the same date a `today` field renders as. A render reads no clock, and the host owns the time zone, so an `offset:` is ignored: `datetime.today(offset: 0)` is the host's date, not UTC's.

On a date address, `qm.ink(dict, key, ..args)` prints the date as `datetime.display` would with the same patterns. A blank date gives `none`, and a pattern on any other address fails the render. It prints the same text as `.display(..)` and keeps the date clickable in an [editor preview](editor-regions.md#dates-print-through-qmink).

### Which accessor to reach for

A key's declaration decides whether it can be absent, and that decides the accessor:

| Key | Accessor | Why |
|---|---|---|
| A field declared in `Quill.yaml` | `qm.data.subtitle` | Always present: compilation blank-fills every declared field with its authored value, else the schema `default:`, else the field's [blank](#blank-values). |
| A `$`-sigiled key (`$kind`, `$body`, `$cards`, `$path`) | `qm.data.at("$body", default: "")` | Typst identifiers exclude `$`, *and* `$`-metadata is present only where it is defined: `$kind` on every card, `$body` only where the kind enables a body. |
| An undeclared key, or any field of a card whose `$kind` is unknown | `qm.data.at("logo", default: none)` | No schema fills it, so absence is real. `quill.validate(doc)` warns on it (`validation::unknown_field`, `validation::unknown_card`), so a key the plate reads belongs in `Quill.yaml`. |

So an `#if "field" in qm.data` guard on a declared field is always true, and a default restated in the plate is never read: a default belongs in `Quill.yaml`. Guard a field's value, not its presence:

```typst
#if qm.data.subtitle != "" {
  [Subtitle: #qm.ink(qm.data, "subtitle")]
}
```

### Blank values

A plate renders the empty document, the one holding only `$quill`, without error: every field then arrives at its blank. So no plate asserts that a field is non-empty. An `enum`'s blank is `""`, which is never one of its `values:`, so a branch covers the blank beside the values and no `else` takes it for a value nobody picked. `qmcli check <quill>` renders the empty document, the blank form and the example to hold a quill to this.

What an unanswered field holds when it reaches the plate, and the guard that tests for it:

| Declared type | Blank in the plate | Guard |
|---|---|---|
| `enum` | `""` | `qm.data.f != ""` |
| `enum` with `variants:` | `(value: "")` | `qm.data.f.value != ""` |
| `text`, `richtext` | `""` (an authored value arrives as content) | `qm.data.f != ""` |
| `date`, `datetime` | `none` | `qm.data.f != none` |
| `integer`, `number` | `0` | `qm.data.f != 0` |
| `boolean` | `false` | `qm.data.f` |
| `array` | `()` | `qm.data.f.len() > 0` |
| `object` | a dictionary of its properties, each at its own blank | guard the properties |
| `matrix` | `(:)`, nothing held | `"flight_cc" in qm.data.f`, or `row.held` per [`roster`](#matrices) row |
| any optional type (`integer?`, `boolean?`, …) | `none` | `qm.data.f != none` |

`$body` follows the content rule: `qm.data.at("$body", default: "") != ""` is true only when the body has text.

The `0` and `false` guards cannot tell an unanswered field from an authored `0` or `false`. Where the plate must, declare the field [optional](quill-yaml-reference.md#optional-fields-t): it arrives as `none` when nobody answered it:

```typst
#if qm.data.quorum == none [
  _Quorum not recorded._
] else if present >= qm.data.quorum [
  A quorum of #qm.data.quorum was established.
]
```

Printing `none` places nothing, and `+` treats it as absent (`"Dear " + none` is `"Dear "`), so neither needs a guard. Arithmetic, comparison, `if`, and `for` reject `none`: branch on `!= none` before them.

### Body, arrays, and cards

The document body, on a card whose kind declares `body:`, is exposed under the `$body` key, accessed via `qm.data.at("$body")` because Typst identifiers exclude `$`. Arrays come through as Typst arrays. Cards live under the `$cards` key, each carrying its own `$kind` discriminator, fields, and `$body`:

```typst
#qm.data.at("$body", default: "")

#for author in qm.data.authors [- #author]

#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind", default: none) == "product" {
    [Product: #card.name — #card.at("$body", default: "")]
  }
}
```

A card whose `$kind` the quill does not declare reaches the plate carrying the `$kind` it names and its authored fields verbatim, with no `$body`. The render does not fail on it: `quill.validate(doc)` warns instead. Branch on the kinds the plate knows and let the rest fall through.

### Matrices

A [`matrix`](quill-yaml-reference.md#matrix-a-vocabulary-the-author-ticks) reaches the plate as the members the document ticks, each keyed by id to its columns; a member nobody ticked is absent. `qm.roster(dict, key)` hands the plate the whole vocabulary instead, held or not, so it prints every box without a copy of the roster:

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#for row in qm.roster(qm.data, "qualifications") {
  qm.region(row.path)[#(if row.held [☒] else [☐]) #row.title]
  if row.held [ — #qm.ink(row.value, "detail")]
}
```

Each row is `(id, title, held, value, path)`, roster members in roster order and then any items an open matrix's document adds. `value` is the member's columns, `none` where unheld, and `path` its address: claiming it with `qm.region` makes an unticked box clickable in an editor preview. `title` is a `str` on every row. An added item's `title` is a cell of its own, so `qm.ink(row.value, "title")` prints it click-to-edit; a roster member's `title` is the roster's and no address, so guard with `row.held and "title" in row.value`. `dict` is the dictionary that declares the matrix: `qm.data`, a card, or a table row.

### Task lists

A task item draws a box before its content, ticked when done. A plate replaces the box by setting the helper's `tasks` state to a renderer taking whether the task is done and the item's content. This one strikes through a done task and draws no box:

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#qm.tasks.update(_ => (done, body) => if done { strike(body) } else { body })
```

The renderer is read from the state's final value, so the update may stand anywhere in the plate.

### Footnotes and equations

A footnote lowers to Typst's `footnote`, so `#set footnote(..)` and `#set footnote.entry(..)` style it. An equation lowers to Typst math, inline or on its own line, so `#set math.equation(..)` and `#show math.equation: ..` reach it. Its TeX source is its alt text, which a PDF/UA export requires of every equation.

Typst sets an equation in `New Computer Modern Math` and lays one out only in a font with a math table. A quill shipping no font of that family has the backend's embedded Noto Sans Math answer to the name, as well as to its own, so equations draw whatever text fonts the quill ships; a plate naming `New Computer Modern Math` gets that sans face. To set them in a math font of its own, a quill bundles it and names it:

```typst
#show math.equation: set text(font: "Libertinus Math")
```

### Tables

A table in content lowers to a call of Typst's `table`, so `#set table(..)` and `#show table: ..` reach it. The call always passes `columns`, and passes `align` where the document aligns a column, so a set rule's `columns` never applies and its `align` applies only to a table aligning no column.

- A table's `widths` lower to `fr` tracks, `auto` for an auto-fit column, and its `align` places the table with `align(..)` without moving the text in its cells.
- A cell's `align` and `valign` lower to `table.cell(align: ..)`, `middle` as `horizon`, which Typst combines with the column's alignment, so `valign="bottom"` in a right-aligned column draws at the bottom right.
- A merged cell lowers to `table.cell(colspan: .., rowspan: ..)`, and the cells it covers are left out, so `table.cell.where(x: .., y: ..)` addresses a merged cell by its first slot.

A table's header rows, every row in its `<thead>`, lower inside one `table.header`, which Typst repeats on each page the table runs onto. A table with no header row lowers its first row as a body row, with no `table.header`. A show rule on `table.header` does not reach its cells, so a plate styling the header row reads whether the table has one:

```typst
#show table: it => if it.children.any(c => c.func() == table.header) {
  show table.cell.where(y: 0): set text(weight: "bold")
  it
} else { it }
```

## Modules

A plate imports the quill's other `.typ` files by the paths Typst resolves: a
bare path from the importing file, a `/`-rooted one from the quill root.
`packages/` is the exception; its files load under their package spec.

```
my-quill/
├── plate.typ          #import "parts/header.typ": header
├── theme.typ
└── parts/
    └── header.typ     #import "/theme.typ": accent
```

A module reads the data by importing the helper itself, as a module like the
plate does. Its prints keep their click targets under the rules a plate's do
([Editor Regions](editor-regions.md)).

## Typst Packages

Quillmark never downloads a package. A plate imports only packages the quill
vendors under `packages/`, one directory each, and an `#import` of any other
fails the render with `typst::package_not_found`, whose `args.package` is the
spec the import names (`@preview/cetz:0.4.2`).

```
my-quill/
└── packages/
    └── my-helper/
        ├── typst.toml
        └── lib.typ
```

The package's `typst.toml` names the spec the plate imports. The directory
name plays no part in it:

```toml
[package]
name = "my-helper"
version = "0.1.0"
entrypoint = "lib.typ"
```

```typst
#import "@local/my-helper:0.1.0": letterhead
```

| Manifest key | Required | Meaning |
|---|---|---|
| `name` | yes | The `<name>` in `@<namespace>/<name>:<version>` |
| `version` | yes | `major.minor.patch` |
| `entrypoint` | yes | The file the import evaluates, relative to the package directory |
| `namespace` | no | Defaults to `local` |
| `compiler` | no | The oldest Typst the package compiles under. An `#import` of a package declaring a newer Typst than the [embedded one](#typst-version) fails as `typst::compile`, naming both versions |

No other key is read.

A package's own `#import`s resolve the same way, so every package it depends on
is vendored beside it. A package copied from Typst Universe ships a manifest
with no `namespace`, so it loads as `@local/…`, while its sources import their
dependencies as `@preview/…`. Adding `namespace = "preview"` to its manifest and
to each dependency's lets the plate and the package import them as published.

A `packages/<dir>/` whose `typst.toml` is absent, does not parse, or lacks a
required key is skipped at load with a `typst::package_manifest` warning, and
an entrypoint the package does not ship warns `typst::package_entrypoint_missing`.
The plate's `#import` of a skipped package then fails as
`typst::package_not_found`, and of one missing its entrypoint as
`typst::file_not_found`; the failed render carries the warning after that error.

## Fonts

A quill carries its own fonts. The backend loads every `.ttf`, `.otf`, `.ttc` and `.otc` anywhere in the quill, vendored `packages/` included. A `.ttc` or `.otc` collection loads every face it holds, up to 256; one declaring more loads none and warns `typst::font_collection_skipped`. A font outside `packages/` wins a family a package also ships. A quill bundling none renders in the embedded Roboto, upright and italic, at any weight from 100 to 900. A character no loaded font covers draws as an empty box, and the render warns `typst::missing_glyph` naming it.

An app can add a font library when it builds its engine: `Engine::with_fonts` in Rust, the `fonts` option of `new Engine(..)` in JavaScript, `Engine(fonts=..)` in Python, `--font` on the CLI. Each file is a `.ttf`, `.otf`, `.ttc` or `.otc`; any other format, WOFF and WOFF2 included, fails the engine with `engine::font_unsupported`. The machine's installed fonts are never read, so `#set text(font: "Arial")` names a family the compile cannot find unless the quill ships it.

A library's fonts set only text a writer marks with a family. A plate naming a library family, a bold or italic the quill lacks, and a character no quill font covers never reach a library face, so text without a mark renders the same in every app.

Equations draw in the embedded Noto Sans Math unless the quill ships a math font of its own (see [Footnotes and equations](#footnotes-and-equations)).

To bundle fonts with the quill, drop them in a folder of it; `assets/fonts/` is the convention:

```
my-quill/
└── assets/
    └── fonts/
        ├── CustomFont-Regular.ttf
        └── CustomFont-Bold.ttf
```

Then reference them by family name (`#set text(font: "CustomFont")`).

### Font runs in content

Text a writer sets in a family, a [`qm-span`](../authoring/markdown-syntax.md#font-family) pair, lowers through the helper. The family goes ahead of the font list in force, so a character it lacks falls through to the plate's font, and a family the app's library lacks keeps the plate's font and warns `typst::unknown_font_family`. A writer picks only from the app's library: the quill's own fonts set the plate alone. Code spans and equations keep their own font. Ship every face the plate names, so the quill renders as designed with no font from the app; a family a writer picks deviates from that default.

## Images

A plate draws any file of its quill by its path, which resolves like an
import's: `"assets/logo.svg"` from a plate at the quill root, `"/assets/logo.svg"`
from any file. `read`, `json`, `csv` and `bibliography` reach files the same way.
A vendored package's files are its own: `/packages/..` by path is not found.

```typst
#image("/assets/logo.svg", width: 2cm)
```

### Writer-supplied images

A picture the writer supplies is an attachment: bytes the host hands the session under a key, never a file of the quill, a path beside the document or a remote address. A document is portable across every version a `$quill` selector admits, so a path into one quill's file tree is not a binding it can take.

A key is a relative path: segments of ASCII letters, digits, `.`, `-` and `_` joined by `/`, none empty, `.` or `..`, at most 255 bytes, such as `images/logo.png`. A `src` holding any other string, a web address among them, is no key: it draws nothing and warns `image::invalid_key`, and the host verbs refuse bytes under it.

`quill.references(doc)` lists the keys a document names; the host supplies their bytes when it opens the session and adds or removes one later. The CLI reads them from the files beside the document.

An attachment draws when its bytes are a PNG or a JPEG within the session's pixel limits: the engine's ceiling of 50 megapixels an image and 200 a session, the same on every host. Anything else draws nothing and warns on the field that names it: `image::invalid_key` for a string that is no key, `image::missing` for a key with no bytes, `image::unsupported` for bytes of another format, and `image::too_large` or `image::over_budget` past the limits.

An [`image` field](quill-yaml-reference.md#field-types) draws where the plate calls `qm.image`, with the field's dictionary and key and any argument Typst's `image` takes:

```typst
#qm.image(qm.data, "logo", decorative: true, width: 3cm)
#figure(qm.image(qm.data, "photo", width: 100%), caption: [Site photo])
```

An unanswered field, or one whose attachment does not draw, draws nothing. The field's `alt` becomes the image's alternative text, and an image with none warns `image::no_alt`, since a PDF/UA reader has nothing to say for it. `decorative: true` marks an image that carries no meaning, a logo or a rule, as an artifact: it needs no alt and warns nothing.

A markdown image in a `richtext` field, `![A grey square](square.png)`, names an attachment the same way. Alone in its paragraph and under no link or other mark it draws as a block, sized as the plate's `set image` rules say. Beside text it is a glyph of its line: one em tall, its width following its aspect ratio, whatever width or height a `set image` rule gives. A `show image` rule applies to both. Its title, if it has one, draws nothing.

## Typesetting

Plate authors style output with Typst's standard `#set` directives:

```typst
#set page(paper: "us-letter", margin: 1in, numbering: "1")
#set text(font: "Figtree", size: 11pt, lang: "en")  // the quill ships assets/fonts/Figtree-Regular.ttf
#set par(justify: true, leading: 0.65em)
```

The [Typst tutorial](https://typst.app/docs/tutorial/) has the full styling vocabulary, and [A larger plate](creating-quills.md#a-larger-plate) is a worked example.

## Form Fields

`form-field` drops an AcroForm widget at its call site: a clickable field in PDF, reserved invisible layout space in SVG and PNG. A Word export leaves the field out and raises `docx::form_field_declined`. It backs two widget kinds, text inputs and signature boxes. A plate wanting an interactive checkbox or dropdown is an `acroform` quill.

```typst
#import "@local/quillmark-helper:0.2.0" as qm
```

The plate passes `value:` from its data itself. `signature-field` is `form-field` with `type: "signature"` and a `height` of `50pt`:

```typst
Approving authority:
#qm.signature-field("approver")

Witness:
#qm.signature-field("witness", width: 220pt, height: 60pt)
```

### Positioning

A widget is inline content sized `width × height`, laid out as `#box(width: 200pt, height: 50pt)` would be: it sits on the line it is called on, and the line grows to its height. A paragraph break on each side gives it a line of its own.

Wrap the call in `#place(..)` to anchor the widget without taking space, where the template already leaves room for it:

```typst
#place(dx: 0pt, dy: -3.5in,
       qm.signature-field("approver", width: 3in, height: 0.5in))
```

Inside `#box`, `#table`, `#figure`, `#footnote`, `#move` and `#pad` a widget follows the layout, and each field's `page` is the page it lays out on.

### Parameters

| Name | Type | Default | Notes |
|---|---|---|---|
| `name` | `str` | required (positional) | Widget `/T` name: unique within the document, matching `[A-Za-z0-9_.]+` (`.` allowed for fully-qualified names). One uniqueness domain, `signature-field` calls included. |
| `type` | `str` | `"text"` | `"text"` or `"signature"`. |
| `value` | per type | `none` | The delivered field value; interpretation depends on `type` (see below). |
| `multiline` | `bool` | `false` | Toggles the multi-line flag for `type: "text"`; ignored otherwise. |
| `width` | `length` | `200pt` | Absolute length (`pt`/`mm`/`cm`/`in`); relative lengths (`2em`, `50%`) are rejected. |
| `height` | `length` | `20pt` | Same constraint as `width`. |
| `field` | `str` or `none` | `none` | Schema-field address this widget's region is keyed on (see "Binding to a schema field"). |
| `font` | `str` | `"helvetica"` | `"helvetica"`, `"times"`, or `"courier"`; `"text"` only (see "Styling the value text"). |
| `size` | `length` or `auto` | `auto` | Absolute length, or `auto` for the viewer's fit-to-box. `"text"` only. |
| `align` | `str` | `"left"` | `"left"`, `"center"`, or `"right"`. `"text"` only. |
| `tooltip` | `str` or `none` | `none` | The widget's `/TU`, the name a screen reader announces and a viewer shows on hover. `none` inherits the `description` of the schema field at `field` (see "Tooltips"). |

`signature-field` takes `name`, `width`, `height`, `field` and `tooltip`, and forwards them; the rest are `form-field`'s alone.

### The two field types

**Text**: `value` is a string, a number, a boolean, or `none`, so it takes a data field: `enum`, `integer`, `number`, or `boolean`, or a `text` field through `qm.str(..)`. A number or boolean stringifies, and a blank value emits no `/V`. A `text` or `richtext` value reaches the plate as content and a `date` or `datetime` value as a `datetime`, and passing either as it is fails the render. Set `multiline: true` for a multi-line box.

```typst
#qm.form-field("full_name", type: "text", value: qm.str(qm.data.name))
#qm.form-field("bio", type: "text", value: qm.str(qm.data.bio), multiline: true, height: 80pt)  // bio: { type: text, shape: lines }
```

**Signature**: `value` is ignored. The PDF gains a signature widget at the call site, which a reader that supports form signing presents as a place to sign.

```typst
#qm.form-field("approver", type: "signature", height: 50pt)
```

The widget is unsigned. Quillmark performs no cryptography: sign the output with Acrobat, pyHanko or another signing tool.

### Binding to a schema field

By default a widget's only identity is its `/T` name. Pass `field:` to additionally key the widget's region on a schema-field address, so it surfaces in the geometry sidecar (`session.regions()`) and resolves under `session.fieldAt(...)`:

```typst
#qm.form-field("Signature", type: "signature", field: "signature_block")
```

`field:` is **region-only**: the `/T` widget name stays `name`; only the sidecar entry keys on `field:`. The address must be a real schema field: a bare field name, an array element like `"refs.2"`, a container property like `"classification.poc"`, or a card path built from the card's `$path` prefix (a bad address raises a Typst assert). Omit `field:` and the widget exposes no region: a click has no schema field to route to.

A one-step suffix is checked against what the field actually offers, so `"refs.2"` needs an `array` and `"classification.poc"` a container — an `object` field, or an `enum` declaring `variants:`, whose cells and `value` discriminant address alike. `"subject.0"` and `"subject.poc"` are both rejected on a scalar `subject`.

### Tooltips

A widget's `/TU` is what a screen reader announces for it and what a viewer shows on hover, so a field without one is silent to assistive technology. A widget bound with `field:` inherits the `description` that schema field declares, the same tooltip an acroform widget bound to it gets; a variant cell's address takes the cell's description, and the `value` discriminant the container's. Pass `tooltip:` to say something else, or to name a widget no schema field describes:

```typst
#qm.signature-field("approver", field: "signature_block", tooltip: "Approving official's signature")
```

A widget with neither a `tooltip:` nor a described `field:` carries no `/TU`.

### Styling the value text

A widget carrying a `value:` bakes it into an appearance stream, and a viewer re-synthesizes that appearance when someone fills the field. `font`, `size`, and `align` are what both read — except that the baked stream always draws from the box's left edge, so `align` moves the value only once a viewer re-synthesizes. All three apply to `"text"` only, a signature field having no variable text, and passing a non-default there raises an assert rather than silently doing nothing.

```typst
#qm.form-field("memo_date", type: "text", field: "date",
            font: "times", size: 12pt, align: "right", width: 1.2in, height: 16pt)
```

- **`size`**: the default `auto` fits the text to the box and refits as someone types, so a long value renders smaller than a short one. Set a size where the value has to match the text around it.
- **`align`**: a fillable box is sized for the longest value, so its width says nothing about where the text lands. `align: "right"` pins the value to the right edge; right-aligning the box in Typst moves the box, not the text in it.
- **`font`**: one of the three families every PDF viewer has. A widget cannot carry a font program, so the quill's own fonts are out of reach.

These affect the PDF only. SVG and PNG reserve the same invisible layout space regardless.

### Errors

- Duplicate `name` across any `form-field`/`signature-field` calls → `typst::duplicate_form_field`.
- A non-absolute `width`/`height`/`size`, a `type` outside the two values, a `font`/`align` outside its set, a name violating `[A-Za-z0-9_.]+`, or a `field:` that is not a known schema address → a Typst assert pointing at `form-field`.
- A `tooltip` that is neither a string nor `none` → a Typst assert.
- `font`/`size`/`align` set to a non-default on a `"signature"` field → a Typst assert.

The label `<__qm_field__>` and metadata `kind: "__qm_field__"` are reserved for this hand-off: don't use them for unrelated metadata in your plate.

> A widget emits a document-global `metadata` element (standard Typst
> introspection). If your plate or its packages read config via
> `query(metadata)`, filter to your own elements rather than assuming a single
> or last metadata element.

## Output Formats

PDF and DOCX render as a single artifact. SVG and PNG render one artifact per page. A page selection is refused for PDF and DOCX as `backend::page_selection_not_supported`.

A PNG renders at 144 ppi, twice screen size, unless the render's `ppi` option names another: 300 suits print.

### Word

Every quill on this backend exports to Word with no change to the quill: ask for `docx` (`OutputFormat.DOCX` in Python). The Word file is the PDF's document laid out by Word, for someone who keeps editing it there. Its text is the PDF's, and its structure is what Typst's element tags, the backend's probes and the quill's [hints](#hints) say: paragraphs, headings, lists, tables, links, footnotes, header and footer, page numbers and sections.

- **What a Word file carries as the PDF has it:** where each element sits, the space between elements, each paragraph's indents and alignment, forced line and page breaks, keeps, page size and margins, and the title. A fractional spacing such as `v(1fr)` is the exception: its height is the room Typst's page break left, which Word does not keep, so it is left out with `docx::spacing_dropped`, and what it pushes to the bottom of a page or cell follows the text before it at the space between its paragraphs.
- **Pages:** a change of page size, margins, header, footer, background or page numbering starts a Word section. A `page.background`, and a `page.fill` other than white, is drawn in the page header, behind the text, so a page tint prints. Where only the header, footer, background or numbering changes on a page Typst reached by filling the one before, the section starts without a page break, before the block that runs onto that page. A `pagebreak(to: "odd")` or `to: "even"` starts a section on the next odd or even page, so Word adds the blank page the PDF has; every other section starts a page. A page with no flowing text, such as a cover, holds its objects on a page of its own.
- **Page-own backgrounds:** a shape or picture a background draws on one page alone, within its margins, is drawn behind the text from the body, so it starts no section and Word shows it on the page whose text it sits behind.
- **Page numbers:** a page number the header or footer prints is a `PAGE` field in Word's format for it (arabic, roman or letter), with the text around it ("A-", "2-") kept as text, and it restarts where the PDF's count does. A number is recognised inside a `pdf.artifact(kind: "page-number", ..)`, or when it is the run's only text or the text around it recurs around another page's number, so a "Page 1" on a one-page document stays as text, with a `docx::page_number_frozen` warning. A page count after the number ("Page 2 of 5") is a `NUMPAGES` field when it is the document's page count, `SECTIONPAGES` when it is its section's, and text otherwise.
- **Rules:** a level `line` in the flow is the bottom border of a paragraph of its own, so it moves with the text around it. A line a `box` sets in running text, as a fill-in line does, is a blank (below), and a `repeat` keeps its copies as text. Either one leading to text at the right edge, as before a page number, is a tab with a leader. Any other drawn line or box is a shape anchored in the paragraph after it, in a table cell one of that cell's, so it moves down with the text, or to the page inside placed content. A picture wider than the column or cell it is set in is anchored where Typst draws it, since Word cuts a cell's content off at its edge.
- **Leaders:** a solid line's leader is underscores, sized and raised so that they draw the line at its thickness and height.
- **Boxes:** the fill and stroke of a `block` or `rect` around text alone are that text's shading and borders, a border on each side the element strokes, with square corners; around a grid alone, they are the shading and outer borders of the grid's cells. A `circle`, `ellipse`, `polygon` or `curve` with solid paint and no rotation is a Word shape of its outline; a dashed or rotated one, or one filled by the even-odd rule, is a picture, as is one inside a `box` in running text, which keeps its place in its line.
- **Boxes in running text:** a shaded or bordered `box` in a line, as an inline code span is, keeps its inset as space widened at its edges, less the border Word draws there, so the text after it stays where Typst sets it.
- **Blanks:** the bottom stroke of an otherwise empty `box` in running text is a blank as wide as the box, as a fill-in line is. A blank is an underlined tab to where it ends, or underlined spaces as wide as it on a line Word may wrap elsewhere.
- **Gradients:** a shape filled with a linear `gradient`, unrotated and not a box's backdrop, is a Word shape with a gradient fill, sampled so Word's blend follows Typst's. Any other gradient is a picture, drawn at 96 dpi.
- **Textures:** a `rect` filled with a `tiling`, unrotated and unstroked, as a textured page background is, is a Word shape filled with one picture of the tiling's cell, which Word repeats across it.
- **Pills:** a filled `box` or `block` rounded more than slightly around one line of text, as a badge is, is a Word rounded rectangle behind that text. It keeps its size as the text is edited.
- **Columns and wide blocks:** a `columns` block in the flow is a continuous Word section in its columns, so Word moves text between them as the PDF does. A block Typst starts in the next column with a quarter of the column before still empty, as after a `colbreak`, starts after a column break; otherwise Word balances the columns at the section's end. A block or `pad` that reaches past the text area, as a full-width title does, keeps its overhang as negative indents, and a block's inset keeps its text off its edges, which its outset moves further out.
- **Contents:** an `outline` is a table of contents Word can update, holding the PDF's entries until it does. Its page numbers can differ from Word's by a page until then. One whose page numbers carry a prefix ("A-1") is locked, since an update would print the bare number. Each entry links to its heading. A heading with `outlined: false` takes an "Unlisted Heading" style. In a document with an `outline` that style has no outline level at the depths the outline collects, so an update leaves it out; elsewhere it keeps its level, so the navigation pane and a PDF Word saves list it.
- **Lists:** each list, nested ones included, is a Word list of its own that counts from its first item's number. A list whose numbers Word cannot count keeps them as printed text with `docx::list_marker_replaced`. A full number ("1.b.i.") keeps its outer items' numbers as text, so they do not change when an outer item is added in Word. A list item's later paragraphs and blocks keep the item's indent. An item whose body opens with a nested list prints both numbers on that list's first line, as the PDF does.
- **Links:** a link to a URL is a hyperlink. A reference, citation or link to a heading, figure, equation or bibliography entry is a hyperlink to a bookmark on that element's first paragraph (a table figure's caption, a display equation's line), keeping the text Typst printed. A link to a bare page position, and one whose target names a scheme other than `http`, `https`, `mailto` and `tel`, keep their text without the link.
- **Footnotes:** a footnote is a Word footnote under Word's own rule, which takes the place of the PDF's `footnote.entry` separator; one marked in a header, footer, placed object or another footnote keeps its number as printed text. A `footnote(<label>)` that repeats a note is a `NOTEREF` field to the note's first mark, so Word numbers both alike.
- **Equations, superscripts and subscripts:** an equation is a Word equation, editable in Word's equation editor, on its line or on a line of its own, with its number beside it where it is numbered. One holding content math cannot, such as a box, is a picture of it with its source as alt text, and one that wraps across lines keeps its glyphs as text. A superscript or subscript is Word's, set at its line's size.
- **Quotes, captions, terms and raw text:** a block quote's body and attribution are paragraphs in Word's Quote style, and a figure's caption is a paragraph in its Caption style, kept with the figure's body unless that body is a table above it. A term and its description are one paragraph. A raw block is a paragraph per line, with spell-check off, each aligned as the block's `raw(align:)` sets it: a block a figure centres keeps its place as its lines' indent.
- **Table rows:** a row breaks across a page in Word where Typst's may. A header row, a row with a cell Typst does not break (`breakable: false`, or one spanning only fixed-height rows) and each row of a table in a `block(breakable: false)` are kept whole. A heading in a cell does not keep with the paragraph after it, since Word would hold its whole row with the next. A one-line paragraph taller than a row sized at a length, or than a block given a `height`, overflows it as in the PDF: a large quotation mark in a `1em` row keeps the row's height, and the text after it keeps its place. A glyph Typst draws above its row sits lower, since Word cuts what reaches above a line.
- **Right-to-left text:** Hebrew, Arabic and other right-to-left text is stored in reading order and marked right to left, with its bold, italic and language set for Word's complex-script text. A paragraph whose direction is right to left, from `text(dir:)` or a language such as `lang: "he"`, is a right-to-left paragraph, and its `left` and `right` alignment stay on the sides the PDF shows.
- **What Word decides:** which word ends a line and which line ends a page, as in any document typed in Word, with widow and orphan control on as Typst's is. Word hyphenates only where Typst did: each word Typst splits at a line's end carries an optional hyphen at that point, and Word's own automatic hyphenation is off, so Word may break the word there or keep it whole but never splits another. A page that is full in the PDF can spill onto another in Word.
- **Fonts:** a face with a metric-compatible Word face is named as that face (TeX Gyre Termes and Liberation Serif as Times New Roman, Liberation Sans and TeX Gyre Heros as Arial, Liberation Mono and TeX Gyre Cursor as Courier New, Carlito as Calibri, Caladea as Cambria). Any other face is named as the `alt` of the quill's `font` hint for it, keeping its own name as the font's alternate name, or, with no hint, as it is and embedded in the Word file, so Word sets it where it is not installed. A face whose licence forbids embedding, a CFF-outline (`.otf`) face and a face from a `.ttc` collection are named only.
- **Embedded fonts:** an embedded face keeps only the characters the document shows and printable ASCII, so a character typed later in Word that the face lacks falls back to another face.
- **Word for Mac and embedded bold and italic:** Word for Mac shows one embedded face per font name, so where the font is not installed it draws bold and italic from the embedded regular face. The Word file carries every face, and LibreOffice sets each one. To set real bold and italic in Word for Mac, install the font, or set the quill in a face Word names a metric-compatible font for, such as TeX Gyre Termes for Times New Roman.
- **What reaches Word only as frozen text, a picture, or not at all** raises a warning, so a render's warnings say where the Word file carries less than the PDF shows. The [`docx::` codes](../reference/diagnostic-codes.md#docx) list each, grouped by whether it leaves content out, keeps it frozen, or is the quill's to fix; one that leaves content out names its pages in `args.pages`.

What is known to differ, with no warning:

- **Spacing Typst sets between runs is a space or a tab.** Spacing no character prints, such as an `h`, a heading's number before its title, a term before its description or a stack set left to right, is a space when it is about a word space wide. A wider gap on a line that ends a paragraph or at a line break is a tab to a left stop where the next run starts, so a face Word sets wider than the PDF's can push the run to the next stop. The last such gap on a line that ends at the edge of its column or cell, as `Name #h(1fr) Date` does, is a tab to a right stop at that edge, so what follows it stays flush right. In a right-to-left, centred or right-aligned paragraph a wider gap is a space too.
- **A wide gap on a line Word may wrap differently is a widened space.** A gap on a line that does not end its paragraph or a line break is one space, its character spacing widened to the gap's width, so it moves with the words around it when Word wraps the line elsewhere. A gap more than an em wider than a space is a tab instead, so text typed into it is not spread out.
- **A stack's lines are line breaks in one paragraph.** Lines Typst set apart, where its line breaker could not have wrapped, keep their breaks and the stack's spacing as the paragraph's line pitch.
- **A space between two runs set in a family the quill does not ship is missing, in the PDF as well.** Typst finds no fallback face for a run that is only a space, so `*Bold* _italic_` prints "Bolditalic" until the plate sets a font the quill holds.
- **Placed content stays where the PDF puts it.** A `place` is a text box anchored to the page, so it does not move with the text Word reflows around it. Word draws it on the page where its paragraph starts, so it is anchored in the first paragraph that starts on its page, not in one that runs onto that page. In a table cell it is anchored to a paragraph of that cell, and moves with it. A float placed at the top of a page or column is the exception: it is text in the flow where Typst puts it, and one placed against the page (`scope: "parent"`) at the top of a multi-column page's first page in a section is a one-column section ahead of the columns, so a title spans them.
- **A filled box placed on the page keeps its padding.** Its fill and border are its paragraph's shading and borders, padded by its inset, and the text box starts where the fill does, so the text sits as far inside it as in the PDF.
- **A text box does not wrap.** Placed content is a text box exactly as wide as the PDF's ink, so a face Word sets wider than the PDF's runs past its edge or is cut off.
- **Chinese, Japanese and Korean text is set in a face Word picks.** A run names its face for Latin and complex-script text only.
- **One line in a block with no paragraph break keeps its place as a left indent.** Typst marks no paragraph there, so nothing says where its lines start: a line a `set align` rule centres does not stay centred as it is edited, and a line Typst starts past the margin wraps under its first word rather than at the margin.

#### Hints

A quill states what its frames cannot show with `qm.hints`. A hint emits only labelled metadata, so the PDF is unchanged, and a misspelt function or argument, or a value of the wrong type, fails the compile. A bracket closes under the element it opens in, and one that starts or ends a paragraph belongs to that paragraph; one left open raises `docx::hint_unclosed` and costs that element only. A hint around what it cannot apply to (a `label` outside any `list`, `tabbed` around no grid, `chrome` around no place) raises `docx::hint_unchecked` and is ignored.

```typst
#let hints = qm.hints
#hints.list(name: "Letter Paragraph", (
  (format: "decimal", suffix: ".  "),
  (format: "lower-letter", suffix: ".  ", indent: 18pt),
))[
  #hints.label(1)[1.#h(1em)]The first paragraph.
]
```

| Hint | Around | Word gets |
|---|---|---|
| `list(levels, name: .., body)` | one list; `levels` holds per level `format`, `prefix`, `suffix`, `underline`, `visible`, `indent` | a multilevel numbering and one paragraph style per level, named from `name`; a level with no `indent` takes the place of its first label, so `indent` matters only for a level the document does not print |
| `label(level, body)` | a printed number and the space after it, at `level` from 1 | the paragraph numbered live; a label whose text is not the level's `prefix`, the number Word counts and `suffix` stays printed text with `docx::label_mismatch` |
| `role(name, next: .., body)` | paragraphs | a paragraph style of that name, followed by the style `next` |
| `tabbed(body)` | a grid | each row as one paragraph of label, tab and text |
| `chrome(body)` | a `place` | the placed object in the page header, or the footer for a `place` aligned to the bottom |
| `keep()` | nothing; it ends a paragraph | no page break between that paragraph and the one after |
| `font(family, alt: ..)` | nothing; once per face | for a family with no metric-compatible Word face, `alt` as the face its text names, with `family` as the font's alternate name; a family with one keeps it |

A quill package that must stay publishable without Quillmark vendors `crates/quillmark-docx/src/from_typst/hints.typ` from the Quillmark repository unchanged.

## Iterating on a Plate

The plate imports a helper Quillmark generates per render, so Typst's own tools cannot compile it from the quill alone. `typstWorkspace(engine, quill, doc)` in `@quillmark/wasm` on npm returns that helper for one document, beside the quill's packages and fonts, as files to write into a directory DIR; `typst watch --root QUILL --package-path DIR/packages --font-path DIR/fonts` then compiles the plate from them, and edits to the plate recompile on save.

Typst reads more of the quill than a render does: any file under `--root`, a
vendored package's files by their paths, and a package the quill does not
vendor, and draws an equation only in a math font the quill ships, the
embedded one being Quillmark's alone. A plate that compiles here can still fail
to render. The
command also runs the installed `typst`, whose release can differ from the one
`qmcli --version` names.

## Exporting a Typst Project

`typstWorkspace(engine, quill, doc, { standalone: true })` returns one document as a directory Typst compiles alone: the quill's files, its packages and fonts, and the helper holding the document's data as Typst values and its prose as Typst markup. Nothing in it calls Quillmark, so a document is never held by the engine that rendered it. The prose lives in the generated `packages/local/quillmark-helper/` and the plate reads it from there, which is the plate's structure and not that of a hand-written Typst document. Quillmark adds a `form-field` widget to the PDF after Typst compiles, so the export's PDF keeps each widget's space but holds no fillable field.

`typstWorkspace(engine, quill, doc, { attachments })` draws a document's images as a render handed the same bytes does: each attachment the render would draw is written into the helper package, and each image it would not draw warns in the workspace's `warnings`.
