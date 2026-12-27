---
title: "Quill.yaml reference"
description: "Every key of Quill.yaml: quill metadata, field types and constraints, card kinds, UI hints and the typst section."
---

`Quill.yaml` names a quill and declares the fields a document holds. [Create a quill](creating-quills.md) is the hands-on introduction; this page lists every key.

```yaml
# yaml-language-server: $schema=https://quillmark.dev/schemas/quill.schema.json
quill:
  name: sample_memo
  version: "0.1.0"
  backend: typst
  description: Typeset USAF Official Memorandum

schema:
  document:                 # the document itself
    fields:
      subject:
        type: text
        description: Be brief and clear.
    body:
      description: The memo's paragraphs.
  indorsement:              # a card kind
    body:
    fields:
      from: { type: text }

typst:
  plate_file: plate.typ     # optional
```

A file has three sections: `quill` (required), `schema` and the backend's own section, such as `typst`. Fields are declared on a card, so the document's own fields go under `schema.document.fields`, never at the root.

The file is read strictly: an unknown key, a key with no value or a value of the wrong shape is an error. Only `schema:`, the backend's section and a card's [`title:`](#card-level-title) and [`body:`](#card-level-body) may stand bare. `npx quillmark check <quill_dir>` reports every error in one pass. Rules it reports with a fix are not listed here.

## Traps

`check` cannot see these, since each is a legal quill:

- Changing a field's type reinterprets every stored value at the next load, with no warning. Settle types before documents exist.
- An enum id is stored in documents, so renaming one invalidates every document that holds it.
- A seeded value becomes the card's own content. A later change to `seed` does not reach existing cards.
- `ui` hints never reach the schema a model reads. What a writer must know goes in `title` or `description`.
- A `.gitignore` excludes nothing from a packed quill. Use [`exclude`](#quill-section).

## Editor support

An editor running the YAML language server, such as VS Code with the Red Hat YAML extension, completes keys and flags typos when the file's first line is the `# yaml-language-server` comment above. It names [`quill.schema.json`](../schemas/quill.schema.json), the JSON Schema of `Quill.yaml`.

## `quill` section

| Key | Sets |
|---|---|
| `name` (required) | The quill's id: `snake_case` (`^[a-z][a-z0-9_]*$`), at most 64 characters |
| `backend` (required) | The rendering backend: `typst` or `acroform` |
| `description` (required) | What the quill is for, shown in a gallery or quill picker. It titles a Typst PDF when the plate names no title |
| `version` (required) | `MAJOR.MINOR.PATCH`, quoted, bumped by what the change costs a stored document ([Version a quill](versioning.md)) |
| `author` | Who made the quill. Default `"Unknown"` |
| `license` | An SPDX expression: `MIT`, `Apache-2.0 OR MIT`. A license off the SPDX list is `LicenseRef-<name>` |
| `homepage` | Where the quill's source or docs live: an absolute `http` or `https` URL |
| `requires` | The oldest Quillmark the quill loads on: `">=MAJOR.MINOR"` or `">=MAJOR.MINOR.PATCH"`. Quote it, since a bare `>` opens a YAML folded scalar. A quill that declares `document` needs `">=0.156"`: an earlier release reads it as an ordinary card kind |
| `exclude` | Gitignore patterns for files in the quill's directory that are not part of the quill |

`quill.description` describes the package. The document's own label and description are `document`'s.

**`exclude`** is a list of quoted gitignore patterns read from the quill root: `"*.pdf"` matches at any depth, `"/notes.md"` at the root alone, `"drafts/"` a directory, and `"!cover.pdf"` keeps a file an earlier pattern left out.

Some paths are never part of a quill: `.git`, `target`, `node_modules` and `out` at the quill root, and any `.gitignore`.

## `schema` section

`schema:` declares what a document holds, one entry per card: `document`, the document card, and each [card kind](#card-kinds). Every entry takes the same keys: `fields`, and optionally `label`, `description`, `title` and `body`. `document` also takes [`bibliography`](#bibliography), and a card kind `seed`. A document's first card is its document card, and each card after it names its kind on the line that opens it.

Field keys are `snake_case` at every depth, and `body` is reserved for the card's own body, as `title` is where the card declares a [`title`](#card-level-title). A field named `title` holds the card's title, so it is one line of `text` or `richtext`. Fields display in the order they are declared.

### Field properties

| Key | Sets |
|---|---|
| `type` (required) | The [field type](#field-types). A trailing `?` makes it [optional](#optional-fields-t) |
| `title` | The label an editor shows. Without one it humanizes the key (`memo_for` reads "Memo for"), so declare one only where that reads wrong |
| `description` | Help text for the writer |
| `default` | What the field renders when nobody answers it ([`default`](#default)) |
| `example` | A made-up value for the example document ([`example`](#example)) |
| `values` | `enum` (required): the choices ([enums](#enums)) |
| `variants` | `enum`: fields that exist only for one choice ([variants](#variants-fields-that-exist-only-for-one-choice)) |
| `items` | `array` (required): the element's field schema |
| `properties` | `object` (required) and `matrix`: the nested field schemas |
| `members` | `matrix` (required): the roster, `id: Title` ([matrix](#matrix-a-vocabulary-the-author-ticks)) |
| `open` | `matrix`: whether a document may add items. Default `false` |
| `shape` | `text` and `richtext`: `line` (default), `lines` or `blocks` ([shape](#the-shape-of-a-text-field)) |
| `min`, `max` | `number` and `integer`: the least and greatest value ([number bounds](#number-bounds-min-and-max)) |
| `max` | `array`, `text` and `richtext`: the elements or characters the page holds ([`max`](#max-what-the-page-holds)) |
| `ui` | Editor hints ([UI hints](#ui-hints)) |

### `default`

The value a field renders when nobody answers it: the one most writers want.

```yaml
closing:
  type: text
  default: Sincerely
classification:          # no default: renders its blank until answered
  type: enum
  values: [UNCLASSIFIED, CUI]
```

An unanswered field renders its `default`, else its [blank](typst-backend.md#blank-values), else `none` when its type is [optional](#optional-fields-t). Nothing is required: there is no `required:` key, and an unanswered field still renders. An `object` takes no `default`; its properties hold their own.

### `example`

A made-up value showing what an answer looks like. It never answers the field: an unanswered field still renders its `default` or blank.

```yaml
signer:
  type: array
  items: { type: text }
  description: "Line 1: name as signed. Line 2: duty title."
  example:
    - MARK DOWNSCOTT
    - Branch Manager
```

The quill's example document shows it filled in. It is built from `Quill.yaml`: each field's `example` and each `body.example`. A field with no `example` is left out and renders its default. A quill that declares no example has no example document, and a file named `example.md` is an ordinary file.

An `example` may sit beside a `default`, and on an optional field. A table's `example` is its rows; a matrix's is the members it holds.

## Field types

| Type | Holds |
|---|---|
| `text` | Literal, unformatted text: `*a*` prints its asterisks. One line unless `shape` says otherwise |
| `richtext` | Formatted text, written as Markdown. One line unless `shape` says otherwise |
| `enum` | One of the strings in `values`, or the [blank](#the-blank-values-is-for-choices-not-for-the-absence-of-one) |
| `number` | A number, integer or decimal |
| `integer` | A whole number |
| `boolean` | `true` or `false` |
| `date` | `YYYY-MM-DD`, or [`today`](#today) |
| `datetime` | `YYYY-MM-DDThh:mm[:ss]`, with no offset, no fractional seconds and a `T` separator |
| `array` | An ordered list of `items` |
| `object` | A map of named `properties` |
| `matrix` | The held members of a fixed roster ([matrix](#matrix-a-vocabulary-the-author-ticks)) |
| `image` | A picture the writer supplies, `{src, alt}` ([below](#image)) |

### Choosing among `enum`, `text`, and `richtext`

1. Is the set of allowed values closed? Then it is an `enum`: a stored id the plate branches on.
2. Otherwise it is open text. Should Markdown format it (`richtext`: `*a*` becomes emphasis) or stay literal (`text`)?

A name, a URL or a reference key is `text`. Then pick the [shape](#the-shape-of-a-text-field).

### The shape of a text field

`type` says how characters are read; `shape` says how much the value holds. Each shape holds everything the one before it does.

| `shape` | Holds | A newline |
|---|---|---|
| `line` (default) | One line | A space. In `text` it also draws a warning, and a write from code refuses it |
| `lines` | Lines and paragraphs: an address, a signature block | A line break; a blank line is a paragraph break |
| `blocks` (`richtext` only) | Also headings, lists, quotes, code and tables | As `lines` |

Inline formatting and `$…$` equations work in every `richtext` shape; a `$$…$$` display equation takes `shape: blocks`. Block syntax a shape does not hold prints as typed: in a `line` or `lines` field, `1. Alpha` and `- Bravo` are text, not a list. The document body is a `richtext` of `blocks`.

### `today`

A `date` value may be the word `today`, in a document or as a `default`. The document stores `today`, and the render supplies the date. It uses the local date unless given one: `quillmark render --today 2026-03-14`, and the bindings' render calls take the same date. A plate's `datetime.today()` returns that date.

### Optional fields: `t?`

An unanswered `number` reaches the plate as `0` and a `boolean` as `false`, which read as answers. Append `?` to the type when the plate must tell "nobody answered" apart:

```yaml
quorum:
  type: integer?        # none when unanswered
```

A written value is kept: `0`, `false`, `""` and `[]` are answers. On an `enum?`, `""` is the blank and reads `none`. A `t?` field takes no `default`.

### Number bounds: `min` and `max`

A `number` or `integer` takes `min:`, `max:` or both. Each bound is itself allowed, and a value outside its bounds is an error.

```yaml
tax_rate:
  type: number
  min: 0
  max: 100
```

Bound what the plate cannot draw or the document cannot mean, such as a font size of 0 or a tax rate of 2000. A credit note's negative quantity is a real value, so leave that open. No rule spans two fields, such as an end after a start.

### Image

An `image` field holds `{src, alt}`. `src` is a relative path such as `images/logo.png`, naming an attachment the host supplies ([key grammar](typst-backend.md#writer-supplied-images)), and `alt` describes the picture. A bare string is read as `src`. A plate draws it with [`qm.image`](typst-backend.md#images). It takes no `default` or `example`, and an `acroform` quill does not support it.

## Enums

`values:` lists the choices, and only `enum` takes it. A value is an id: what a document stores and what the plate reads. Spell it as a stable token (`separate_page`, not `Separate page`). Where the text is itself the standard, as a marking such as `UNCLASSIFIED` is, the id is that text. An editor shows each id humanized (`net_30` reads "Net 30"), and a Typst plate maps each id to the words it prints.

```yaml
format:
  type: enum
  values: [standard, informal, separate_page]
  default: standard
```

### The blank: `values:` is for choices, not for the absence of one

Every `enum` also accepts the blank, `""`, which means nobody has chosen. Quillmark supplies it: do not include `""` in `values:`. An enum with no `default` renders its blank, not its first choice, so reordering `values:` never changes what an unanswered document renders.

Where "none" is itself a decision the document should record, make it a choice (`waived`, `n_a`). The blank means nobody chose; a choice means someone chose "none". [`ui.blank_title`](#ui-hints) labels the blank in a picker.

### Variants: fields that exist only for one choice

Declare fields that belong to one choice under `variants:`, keyed by that choice:

```yaml
classification:
  type: enum
  values: [UNCLASSIFIED, CUI, SECRET]
  default: ""
  variants:
    CUI:
      controlled_by: { type: text }
      poc: { type: text }
```

The document then writes the choice under `value`, with that variant's fields beside it. A choice with no fields can still be written plainly: `classification: UNCLASSIFIED`.

```yaml
classification:
  value: CUI
  controlled_by: SAF/AA
  poc: Capt J. Smith, DSN 555-1234
```

- The field's `default` and `example` name the choice alone (`default: CUI`), and each variant field carries its own.
- The choice's address is `classification.value`, in the plate too. Read a variant's fields inside the branch that selects it.
- Switching to another choice keeps the answers in the document, with a warning, and they stop rendering. Switch back and they return.

## Arrays and objects

An `array` declares its element under `items:`. An `object` holds named `properties`. A typed table is an `array` whose `items` is an `object`.

```yaml
tags:
  type: array
  items: { type: text }
cells:                    # a typed table
  type: array
  items:
    type: object
    properties:
      category: { type: text }
      score: { type: number }
address:
  type: object
  properties:
    street: { type: text, default: "5000 Forbes Ave" }
    city: { type: text }
```

Containers nest freely: a property or element is an ordinary field. Each leaf has an address spelled by its path (`address.city`, `cells.0.score`).

An editor labels a collapsed row, and a card, from its own values, first field first. Declare first the property that names the row.

### `max`: what the page holds

A form on a page holds a fixed number of rows or characters. `max:` says so: elements on an `array`, characters on `text` and `richtext`. On a number, `max:` [bounds the value](#number-bounds-min-and-max) instead.

```yaml
experience:
  type: array
  max: 37                 # the form's 37 ruled lines
  items:
    type: object
    properties:
      duty: { type: text, max: 350 }
```

A document over the cap gets a warning, not an error: it still renders, and the plate decides what happens to the surplus. Characters are counted in the plain text, without markup. On an `acroform` quill the cap is the form field's maximum length.

### Matrix: a vocabulary the author ticks

A `matrix` is a fixed vocabulary printed in full, where the writer ticks what applies and may annotate each tick:

```yaml
qualifications:
  type: matrix
  members:                      # ordered: id: Title
    fire_warden: Fire warden
    forklift: Forklift
  properties:                   # columns; omit for a plain checklist
    detail: { type: text, default: "" }
```

Member ids are `snake_case`; the title is for display. A document ticks a member by writing it, and unticks it by removing it. `false` is the same as absent.

```yaml
qualifications:
  forklift: true                  # held; columns take their defaults
  fire_warden: { detail: "2024" }
```

`qualifications.forklift` addresses the tick, and `qualifications.forklift.detail` its column. [Matrices](typst-backend.md#matrices) covers what the plate receives.

**`open: true`** lets a document add items beside the roster, each under a `snake_case` id with a `title`. An added item takes the same columns.

```yaml
qualifications:
  ladder: { title: Ladder, detail: Second step only }   # an added item
```

Name ids as their titles read (`joint_qualified_officer`, not `jqo`): the ids are all a model sees of the roster. The `acroform` backend does not support `open`.

## Layout in an editor

### Grouping

Group related fields under a top-level `object`. Its `title` and `description` label the group, which an editor draws as a frame:

```yaml
subject: { type: text }
addressing:
  type: object
  title: Addressing
  description: Who the memo is for and from.
  properties:
    memo_for: { type: array, items: { type: text } }
```

A group is data: the document nests its fields under the group's key (`addressing: { memo_for: [...] }`) and a plate reads `data.addressing.memo_for`. Moving a field between groups changes its address, a MINOR bump like a rename. Ungrouped fields draw above every group, so declare them first.

### UI hints

A field's `ui:` holds hints for an editor, not rules. `ui` holds no label and no shape: use the field's `title` and `shape`.

| Key | Sets |
|---|---|
| `blank_title` | The label of an `enum`'s blank in a picker. Set it only where an empty row would read badly |
| `compact` | `true` asks to share a row with its neighbours; `false` asks for a row of its own. It is a request, granted only where a neighbour packs too. On a `matrix`, `true` sets the members side by side |
| `layout` | `ui: { layout: table }` draws a typed table as a grid. Without it an editor shows one collapsed row at a time, which suits long prose |

```yaml
classification:
  type: enum
  values: [UNCLASSIFIED, CUI, SECRET]
  ui: { blank_title: "(no marking)" }
```

## Bibliography

A document has one bibliography, the works its text and its cards [cite](../authoring/markdown-syntax.md#references-and-citations). A quill whose plate draws it declares `bibliography:` on `document`:

```yaml
schema:
  document:
    bibliography:
      description: The papers and reports the study draws on.
      example: |
        @book{knuth1984, author = {Knuth, Donald}, title = {The TeXbook}, year = 1984}
    body:
```

A bare `bibliography:` is enough. It takes two keys: `description`, what the document cites, and `example`, made-up works for the [example document](#example). The plate chooses the citation style.

A writer puts the contents of a `.bib` file under `$bibliography` in the document's first block, and the plate reads it as [`$bibliography`](typst-backend.md#papers). An entry that does not read is left out with a warning. Its address is `document.bibliography`, so a quill that declares it has no field named `bibliography`.

Under a quill that declares none, a document keeps its bibliography, which draws a warning, and each citation prints as typed. An `acroform` quill declares none.

## Card kinds

Every entry of `schema:` but `document` is a card kind: a part a document repeats any number of times, in any order. A kind name is `snake_case`. A document opens a card on a line `# <kind> :: <title>` ([Title, fields and cards](../authoring/markdown-syntax.md#title-fields-and-cards)).

```yaml
schema:
  indorsement:
    label: Routing indorsement
    description: Chain of routing endorsements.
    body:
      description: The indorsement text.
    fields:
      from: { type: text }
```

`label` is what an editor calls the kind, as in an add-card menu. Without one it humanizes the kind's name. The name can stay while the label changes.

**Card or row.** A card is a part someone writes, in document order among other kinds, or one that holds flowing prose. A repeated record someone fills in is a row: an `array` of `object` on its parent. A section of rows, such as a résumé's jobs, or a page break needs no `body:`.

### Card-level `title`

Every card, the document included, can hold a title: one line of `richtext`. A kind declares `title:` when the plate prints it, and the plate reads it as `$title`. On a kind that declares none, a title names the card for its writer and prints nowhere.

```yaml
schema:
  finding:
    label: Finding
    title:
      description: The weakness in a few words.
      example: SQL injection in the login form
      max: 80
    body:
```

A bare `title:` is enough. It takes three keys: `description`, what the title says, and `example` and `max`, which mean what they mean on a [field](#field-properties). It takes no `default`: a blank title prints nothing. A new card starts with a title, [its `seed`'s or the kind's label](#card-level-seed). A kind that declares `title:` has no field named `title`, and an `acroform` quill declares none.

A `title:` of plain text, `title: Finding`, is read as the kind's `label`, so it stands beside no `label:`.

### Card-level `body`

A card takes body prose, the Markdown after its fields, only when its kind declares `body:`. A bare `body:` is enough. The body is always a `richtext` of `blocks`. Body text on a card whose kind has no `body:` does not render. `body:` takes two keys: `description`, what the body holds, and `example`, a made-up body for the [example document](#example).

### Card-level `seed`

`seed` is what a new card of the kind starts with: values for its fields, and an optional `$title` and `$body`. `document` takes none. The title is seeded under `$title` alone: a `title` key names a field, and fails the load on a kind that declares none by that name. `seed` has the same shape as a document's `$seed.<kind>`, so a block copies between the two unchanged.

```yaml
schema:
  indorsement:
    seed:
      signature_block:
        - FIRST M. LAST, Rank, USAF
        - Duty Title
      $body: Write the indorsement here.
    body:
    fields:
      signature_block: { type: array, items: { type: text } }
```

- A seeded value becomes the card's own content: it prints, and later changes to `seed` do not reach existing cards. What renders when nobody answers is a `default`.
- A new card of a kind that prints a title starts with one: the `$title` its seed gives, else the kind's `label`, else its name humanized. A label longer than the title's `max` is left out, and a card code adds with `addCard` holds only the fields it passes. `$title: ""` starts it untitled.
- A document's `$seed.<kind>` replaces it whole, `$title` and `$body` included; `$seed.<kind>: {}` seeds nothing but the label.

## `typst` section

The Typst backend compiles `plate.typ` at the quill root. The optional `typst` section names another file, by its path from the quill root:

```yaml
typst:
  plate_file: tpl/main.typ
```

Packages are vendored under `packages/`, not declared here ([Typst packages](typst-backend.md#typst-packages)). An `acroform` quill's section takes no keys.
