---
title: "Typst Backend"
description: "Write a quill's Typst plate: read fields through the qm helper and render PDF, SVG, PNG or Word."
---

A plate is a Typst file. It reads the document's fields through a helper, `qm`, and Quillmark compiles it to PDF, SVG, PNG or Word.

The plate is `plate.typ` at the quill root. A quill keeping it elsewhere names its path as [`typst.plate_file`](quill-yaml-reference.md#typst-section).

## Data access

A plate imports the helper as a module, under a name of its choosing:

```typst
#import "@local/quillmark-helper:0.2.0" as qm

#qm.str(qm.data.title).len()            // a declared field: always present
#qm.data.at("logo", default: none)      // an undeclared key: may be absent
#qm.ink(qm.data, "title")               // the field printed, click-to-edit
```

The module form is the only import accepted: `: *`, `: data, ink`, a bare `#import` or another version fails the render. A plate wanting a bare name binds it: `#let data = qm.data`.

The rule of thumb: **compute with `qm.data.x`, print with `qm.ink(..)`, claim composed ink with `qm.region(..)`.** [Editor Regions](editor-regions.md) has the detail.

Every field arrives at its native Typst type: a `date` as a `datetime`, a number as an int or float, an `object` as a dictionary. The exception is `text` and `richtext`, which arrive as Typst content, already lowered to markup. This holds at every depth, inside an `object` or an `array` row too.

### Text as a str

A `text` value is content, but computing needs a `str`: `set document(author: ..)`, `split`, `len`, `str.replace` and comparisons take no content. `qm.str(value)` returns the value's string, with markup escapes, smart quotes and line breaks undone:

```typst
#set document(author: qm.str(qm.data.author))
#let office = upper(qm.str(qm.data.office))
#let recipients = qm.data.memo_for.map(qm.str)       // an array of text
#if qm.str(qm.data.status) == "final" [ … ]
```

Whitespace comes back normalized: tabs and no-break spaces read as spaces, trailing whitespace drops, and a run of blank lines reads as one. A blank value (`""`) and an unanswered optional one (`none`) pass through unchanged. On a `richtext` value `qm.str` drops the formatting. The string carries no click target, so print the value itself, or `qm.ink(..)`, where that matters.

`qm.ink(dict, key)` prints a field by its address: `dict` is `qm.data`, a card, a typed dictionary or table row, or a [`roster`](#matrices) row's `value`, and `key` is one or more steps from it, such as `"title"` or `"address.city"`. [Print with `ink`](editor-regions.md#print-with-ink) lists what it returns for each type.

### Dates

A present `date` or `datetime` field is a native `datetime`; a blank one is `none`:

```typst
#qm.data.issued.display("[day padding:none] [month repr:long] [year]")
#qm.data.issued.year()                    // components
#(qm.data.issued < qm.data.due)           // comparison, arithmetic
#some-package(date: qm.data.issued)       // any package taking a datetime
#qm.ink(qm.data, "issued", "[day padding:none] [month repr:long] [year]")  // printed, click-to-edit
#if qm.data.issued != none { .. }         // presence
```

`qm.ink(dict, key, ..args)` on a date takes the same patterns as `datetime.display` and prints the same text. A blank date gives `none`.

`datetime.today()` returns the render date the host supplies, the same date a `today` field renders as. The host owns the time zone, so an `offset:` is ignored.

### Which accessor to use

Whether a key can be absent decides the accessor:

| Key | Accessor | Why |
|---|---|---|
| A field declared in `Quill.yaml` | `qm.data.subtitle` | Always present: it holds the writer's value, else the schema `default:`, else its [blank](#blank-values). |
| `$kind`, `$body`, `$cards`, `$path` | `qm.data.at("$body", default: "")` | Typst identifiers exclude `$`, and `$body` exists only where the card kind has a body. |
| An undeclared key, or any field of a card of unknown `$kind` | `qm.data.at("logo", default: none)` | Nothing fills it. `quill.validate(doc)` warns on it, so declare any key the plate reads. |

So `"field" in qm.data` on a declared field is always true, and a default restated in the plate is never read: put defaults in `Quill.yaml`. Guard a field's value, not its presence:

```typst
#if qm.data.subtitle != "" {
  [Subtitle: #qm.ink(qm.data, "subtitle")]
}
```

### Blank values

A plate must render the empty document, the one holding only `$quill`: every field then arrives at its blank. So no plate assumes a field is filled. An `enum`'s blank is `""`, which is never one of its `values:`, so a branch on an enum covers the blank too. `npx quillmark check <quill>` renders the empty document, the blank form and the example to test this.

| Declared type | Blank in the plate | Guard |
|---|---|---|
| `enum` | `""` | `qm.data.f != ""` |
| `enum` with `variants:` | `(value: "")` | `qm.data.f.value != ""` |
| `text`, `richtext` | `""` (a filled value is content) | `qm.data.f != ""` |
| `date`, `datetime` | `none` | `qm.data.f != none` |
| `integer`, `number` | `0` | `qm.data.f != 0` |
| `boolean` | `false` | `qm.data.f` |
| `array` | `()` | `qm.data.f.len() > 0` |
| `object` | a dictionary of its properties, each at its blank | guard the properties |
| `matrix` | `(:)` | `"flight_cc" in qm.data.f`, or `row.held` per [`roster`](#matrices) row |
| any optional type (`integer?`, `boolean?`, …) | `none` | `qm.data.f != none` |

`qm.data.at("$body", default: "") != ""` is true only when the body has text.

The `0` and `false` guards cannot tell an unanswered field from a written `0` or `false`. Where that matters, declare the field [optional](quill-yaml-reference.md#optional-fields-t), so it arrives as `none` when nobody answered it:

```typst
#if qm.data.quorum == none [
  _Quorum not recorded._
] else if present >= qm.data.quorum [
  A quorum of #qm.data.quorum was established.
]
```

Printing `none` places nothing, and `+` treats it as absent (`"Dear " + none` is `"Dear "`). Arithmetic, comparison, `if` and `for` reject `none`: test `!= none` first.

### Body, arrays, and cards

The body is under `$body`, on a card whose kind declares `body:`. Arrays arrive as Typst arrays. Cards are under `$cards`, each with its own `$kind`, fields and `$body`:

```typst
#qm.data.at("$body", default: "")

#for author in qm.data.authors [- #author]

#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind", default: none) == "product" {
    [Product: #card.name — #card.at("$body", default: "")]
  }
}
```

A card whose `$kind` the quill does not declare arrives with its fields as written and no `$body`; the render does not fail. Branch on the kinds the plate knows and let the rest fall through.

`$body` is content: a sequence whose `.children` are text, spaces, `parbreak`, and `enum.item` or `list.item` with a `.body`, nested for nested lists. A plate that numbers or indents paragraphs itself walks them, printing each piece as it comes so it stays click-to-edit.

### Matrices

A [`matrix`](quill-yaml-reference.md#matrix-a-vocabulary-the-author-ticks) arrives as the members the document ticks, each keyed by id. `qm.roster(dict, key)` returns every member, held or not, so the plate can print every box:

```typst
#for row in qm.roster(qm.data, "qualifications") {
  qm.region(row.path)[#(if row.held [☒] else [☐]) #row.title]
  if row.held [ — #qm.ink(row.value, "detail")]
}
```

Each row is `(id, title, held, value, path)`, in roster order, then any items an open matrix's document adds. `value` is the member's columns, `none` where unheld. Claiming `path` with `qm.region` makes an unticked box clickable. `title` is a `str`; to print an added item's title click-to-edit, guard with `row.held and "title" in row.value` and use `qm.ink(row.value, "title")`.

### Task lists

A task item draws a box before its content, ticked when done. To draw it differently, set the helper's `tasks` state to a function of whether the task is done and its content. The update may stand anywhere in the plate:

```typst
#qm.tasks.update(_ => (done, body) => if done { strike(body) } else { body })
```

### Footnotes and equations

`#set footnote(..)` and `#set footnote.entry(..)` style footnotes. `#set math.equation(..)` and `#show math.equation: ..` reach equations, whose TeX source becomes their alt text.

Equations draw in the built-in Noto Sans Math. To use a math font of your own, bundle it and name it:

```typst
#show math.equation: set text(font: "Libertinus Math")
```

### Papers

Figures, labels, references and citations in a body are Typst's own `figure`, `ref` and `cite`, so a template's rules for them apply, and so does `numbering`. A plate that draws a paper needs only to draw the bibliography:

```typst
#set heading(numbering: "1.1")
#set math.equation(numbering: "(1)")

#qm.data.at("$body", default: none)
#if qm.data.references != none { bibliography(qm.data.references, style: "ieee") }
```

- A [`bibliography` field](quill-yaml-reference.md#bibliography) arrives as `bytes`, or `none` where no entry reads. A citation whose bibliography the plate never draws prints as typed.
- A table is `kind: table`, a code block `kind: raw`, and anything else `kind: image`. A kind the writer names is a string, called by its own name: an `algorithm` is "Algorithm 1". Call it something else with `#show figure.where(kind: "algorithm"): set figure(supplement: [Alg.])`.
- A figure's parts are figures of `kind: "quillmark-part"`, numbered `(a)`, and a reference to one prints "Figure 1(a)". For "Figure 1a", write `#show figure.where(kind: "quillmark-part"): set figure(numbering: "a")`. A figure with neither caption nor label is a plain `block`, so a `show figure` rule meets only figures with a number.
- A figure stands on one page, as Typst keeps it, and one taller than a page breaks across pages. A figure with a `placement` never breaks, so what does not fit a page is lost.
- A reference to a heading, equation or figure with `numbering: none` has no number to print. A labelled equation is numbered `(1)` where the plate numbers none, a heading prints its title, and a figure prints as typed.
- A reference to a part or to a heading with no number is a link, not a `ref`, so a `show ref` rule does not reach it.

### Tables

A table in content is Typst's `table`, so `#set table(..)` and `#show table: ..` reach it; its own `columns` and column alignment win over a set rule's. Header rows repeat on each page. A table with no header row has no `table.header`, so a rule styling the header row checks for one:

```typst
#show table: it => if it.children.any(c => c.func() == table.header) {
  show table.cell.where(y: 0): set text(weight: "bold")
  it
} else { it }
```

## Typesetting

A plate styles its pages with Typst's `#set` rules:

```typst
#set page(paper: "us-letter", margin: 1in, numbering: "1")
#set text(font: "Figtree", size: 11pt, lang: "en")  // the quill ships assets/fonts/Figtree-Regular.ttf
#set par(justify: true, leading: 0.65em)
```

Headers and footers print fields with `qm.ink`, as the body does; `flipped: true` turns the page landscape:

```typst
#set page(
  paper: "a4",
  flipped: true,
  header: align(center, qm.ink(qm.data, "marking")),
  footer: context align(right)[Page #counter(page).display("1 of 1", both: true)],
)
```

Typst sets a run of typed spaces as one; where a layout keeps two, swap the first of two adjacent space children (`[ ].func()`) for `sym.space.nobreak`.

The [Typst tutorial](https://typst.app/docs/tutorial/) covers styling, and [A larger plate](creating-quills.md#a-larger-plate) is a worked example.

## Fonts

A quill carries its own fonts: every `.ttf`, `.otf`, `.ttc` and `.otc` anywhere in it loads. `assets/fonts/` is the convention:

```
my-quill/
└── assets/
    └── fonts/
        ├── CustomFont-Regular.ttf
        └── CustomFont-Bold.ttf
```

Name them by family: `#set text(font: "CustomFont")`. Fonts installed on the machine are never read, so `#set text(font: "Arial")` finds nothing unless the quill ships Arial. A quill with no fonts renders in the built-in Roboto. A family name nothing supplies falls back to it, and the render warns `unknown font family`. A character no font covers draws as an empty box, with a warning, but for Typst's default list markers: a nested list skips one no font covers and takes the next. Carry only fonts you may redistribute.

An app can add a font library to its engine (`Engine::with_fonts` in Rust, `fonts` in `new Engine(..)`, `Engine(fonts=..)` in Python, `--font` on `quillmark render`). Those fonts reach only text a writer sets in a [font family](../authoring/markdown-syntax.md#font-family), never the plate's own font choices. So ship every face the plate names, and the quill renders the same in every app.

## Images

A plate draws any file of its quill by path: `"assets/logo.svg"` relative to the plate, `"/assets/logo.svg"` from the quill root. `read`, `json`, `csv` and `bibliography` work the same way. Files under `packages/` belong to their package and are not reachable by path.

```typst
#image("/assets/logo.svg", width: 2cm)
```

### Writer-supplied images

A picture the writer supplies is an attachment: bytes the app hands the session under a key, never a file of the quill or a web address. A key is a relative path of ASCII letters, digits, `.`, `-` and `_` segments joined by `/`, none empty, `.` or `..`, at most 255 bytes, such as `images/logo.png`. `quill.references(doc)` lists the keys a document names. The CLI reads them from the files beside the document.

An attachment draws when it is a PNG or JPEG that decodes within 200 MB an image and 800 MB a session, counting four bytes a pixel at 8 bits a channel and eight past it: an 8-bit image of 50 megapixels, or a 16-bit one of 25. Otherwise it draws nothing and warns.

An [`image` field](quill-yaml-reference.md#field-types) draws where the plate calls `qm.image`, with any argument Typst's `image` takes:

```typst
#qm.image(qm.data, "logo", decorative: true, width: 3cm)
#figure(qm.image(qm.data, "photo", width: 100%), caption: [Site photo])
```

The field's `alt` becomes the alternative text, and an image without one warns. `decorative: true` marks a logo or rule that needs none.

A markdown image in a `richtext` field, `![A grey square](square.png)`, names an attachment too. Alone in its paragraph it draws as a block, sized by the plate's `set image` rules. Beside text it is one em tall.

## Typst packages

Quillmark never downloads a package. A plate imports only packages the quill vendors under `packages/`, one directory each:

```
my-quill/
└── packages/
    └── my-helper/
        ├── typst.toml
        └── lib.typ
```

The package's `typst.toml` names what the plate imports; the directory name does not matter:

```toml
[package]
name = "my-helper"
version = "0.1.0"
entrypoint = "lib.typ"
```

```typst
#import "@local/my-helper:0.1.0": letterhead
```

| Manifest key | Meaning |
|---|---|
| `name` | Required. The `<name>` in `@<namespace>/<name>:<version>` |
| `version` | Required. `major.minor.patch` |
| `entrypoint` | Required. The file the import evaluates, relative to the package directory |
| `namespace` | Optional. Defaults to `local` |
| `compiler` | Optional. The oldest Typst the package needs; a package needing a newer one than the [built-in Typst](#typst-version) fails to import |

A package's own imports must be vendored beside it. A package copied from Typst Universe loads as `@local/…` but imports its dependencies as `@preview/…`: add `namespace = "preview"` to its manifest and to each dependency's, and they import as published.

## Modules

A plate imports the quill's other `.typ` files by path: relative to the importing file, or `/`-rooted from the quill root.

```
my-quill/
├── plate.typ          #import "parts/header.typ": header
├── theme.typ
└── parts/
    └── header.typ     #import "/theme.typ": accent
```

A module reads fields by importing the helper itself, as the plate does.

## Form fields

`qm.form-field` places a fillable text box in the PDF, and `qm.signature-field` an unsigned signature box. SVG and PNG reserve the space invisibly, and Word leaves the field out. For checkboxes or dropdowns, write an [acroform quill](acroform-backend.md). Quillmark signs nothing: sign the PDF with Acrobat, pyHanko or another tool.

```typst
#qm.form-field("full_name", value: qm.str(qm.data.name), field: "name")
#qm.form-field("bio", value: qm.str(qm.data.bio), multiline: true, height: 80pt)
#qm.signature-field("approver", width: 220pt, height: 60pt)
```

A widget is inline content of its size, like a `#box`. Wrap it in `#place(..)` to position it without taking space.

| Parameter | Meaning |
|---|---|
| `name` | Required, positional. The widget name: unique in the document, letters, digits, `_` and `.` |
| `type` | `"text"` (default) or `"signature"` |
| `value` | The text: a string, number, boolean or `none`. Pass a `text` field through `qm.str`. |
| `multiline` | `true` for a multi-line text box |
| `width`, `height` | Absolute lengths; default `200pt` × `20pt` (`50pt` high for `signature-field`) |
| `field` | The schema field the widget belongs to (see below) |
| `tooltip` | What a screen reader announces; defaults to the bound field's `description` |
| `font`, `size`, `align` | Text only. `"helvetica"`, `"times"` or `"courier"`; a length or `auto` to fit the box; `"left"`, `"center"` or `"right"` |

`signature-field` takes `name`, `width`, `height`, `field` and `tooltip`.

### Binding to a schema field

Pass `field:` to tie the widget to a schema field, so a click on it in a live preview opens that field. The widget name stays `name`. The address must be a real field: `"signature_block"`, `"refs.2"`, `"classification.poc"`, or a card path built from the card's `$path`.

```typst
#qm.signature-field("Signature", field: "signature_block")
```

## Output formats

PDF and Word render as one file; SVG and PNG render one file per page. Only SVG and PNG take a page selection. A PNG renders at 144 ppi unless the render's `ppi` option says otherwise; 300 suits print.

### Word

Every quill on this backend exports to Word unchanged: ask for `docx` (`OutputFormat.DOCX` in Python). Headings, lists, tables, footnotes, links, headers and footers, page numbers and equations become Word's own. What Word cannot hold raises a [`docx::` warning](../reference/diagnostic-codes.md#docx).

Where a plate draws structure itself, such as its own list, it marks it with a hint from `qm.hints`, which leaves the PDF unchanged. The [`quillmark-docx` documentation](https://docs.rs/quillmark-docx) lists each hint and what differs in Word. A package that must also work without Quillmark vendors `crates/quillmark-docx/src/from_typst/hints.typ` from the Quillmark repository unchanged.

A page number needs no hint: a number the plate prints from the page counter, as `Page #context counter(page).display()`, `#context here().page()` or a function of the plate's own file that returns one, is a `PAGE` field in Word on every page, and `counter(page).final()` beside it is the page count. A number reached some other way, such as through a package's function that returns the bare value, takes Typst's own tag, `pdf.artifact(kind: "page-number", ..)`, or is a field where it stands alone or where other pages print the same text around their own numbers.

A number the plate prints from the page counter or tags in roman numerals or letters, as `counter(page).display("i")` prints it, is a field in that format, whatever the page's own numbering is.

## Document title

A PDF's title shows in the viewer's title bar and is announced by screen readers. It is the render's `title` option, else the plate's `set document(title: ..)`, else the quill's `description`. To title each document from a field:

```typst
#set document(title: qm.str(qm.data.subject))
```

## Accessibility

Every PDF render aims for PDF/UA-1, the standard Section 508 checkers use; nothing turns it on or off. Where the document falls short, such as an image with no alt text or an empty heading, the render still succeeds as a plain tagged PDF and warns once, with each reason, how many places fall short, and where. An adopted Typst project with ten equations gets one warning, not ten. A document with form fields always exports as a plain tagged PDF.

## Iterating on a plate

To edit a plate with Typst's own tools, write out the helper for one document with `typstWorkspace(engine, quill, doc)` from `@quillmark/wasm`, then watch it:

```sh
typst watch --root QUILL --package-path DIR/packages --font-path DIR/fonts QUILL/plate.typ
```

`typst watch` is looser than a render: it reads any file under the root and packages the quill does not vendor, and its Typst release may differ. Check the result with a real render.

## Typst version

Plates compile against Typst 0.15, and a plate reads the exact release as `sys.version`. A plate using a feature added after 0.15 fails to compile; see the Typst [changelog](https://typst.app/docs/changelog/). To fail with a clear reason on an older Typst:

```typst
#assert(sys.version >= version(0, 15), message: "this plate needs Typst 0.15 or later")
```

A release that moves Typst to a new minor version is a breaking change, and its [migration guide](../migrations/index.md) names the new version.

## Exporting a Typst project

`typstWorkspace(engine, quill, doc, { standalone: true })` returns one document as a directory Typst compiles on its own, with no Quillmark. Pass `{ attachments }` to include its images. Form fields keep their space but are not fillable in the export.
