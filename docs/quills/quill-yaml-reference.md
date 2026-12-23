---
title: "Quill.yaml Reference"
description: "Every key of Quill.yaml: quill metadata, field types and constraints, card kinds, UI hints and the typst section."
---

`Quill.yaml` names a quill and declares the fields a document holds. [Creating Quills](creating-quills.md) is the hands-on introduction; this page lists every key.

```yaml
# yaml-language-server: $schema=https://quillmark.dev/schemas/quill.schema.json
quill:
  name: sample_memo
  version: "0.1.0"
  backend: typst
  description: Typeset USAF Official Memorandum

schema:
  main:                     # the document itself
    fields:
      subject:
        type: text
        description: Be brief and clear.
    body:
      description: The memo's paragraphs.
  indorsement:              # a card kind
    fields:
      from: { type: text }

typst:
  plate_file: plate.typ     # optional
```

A file has three sections: `quill` (required), `schema` and the backend's own section, such as `typst`. Fields are declared on a card, so the document's own fields go under `schema.main.fields`, never at the root.

The file is read strictly: an unknown key, a malformed `ui:` block or a field that does not parse is an error. `npx quillmark check <quill_dir>` reports every error in one pass.

## Editor support

[`quill.schema.json`](../schemas/quill.schema.json) is the JSON Schema of `Quill.yaml`. An editor running the YAML language server, such as VS Code with the Red Hat YAML extension, completes keys and flags typos when the file's first line names it:

```yaml
# yaml-language-server: $schema=https://quillmark.dev/schemas/quill.schema.json
```

It checks the file's shape. Rules on values, such as a `default` matching its `type` or a valid license, are checked when the quill loads, so `quillmark check` has the final word.

## `quill` section

| Key | Sets |
|---|---|
| `name` (required) | The quill's id: `snake_case` (`^[a-z][a-z0-9_]*$`), at most 64 characters |
| `backend` (required) | The rendering backend: `typst` or `acroform` |
| `description` (required) | What the quill is for, shown in a gallery or quill picker. Not empty. It titles a Typst PDF when the plate names no title |
| `version` (required) | `MAJOR.MINOR.PATCH`, quoted, bumped by what the change costs a stored document ([Quill Versioning](versioning.md)) |
| `author` | Who made the quill. Default `"Unknown"` |
| `license` | The quill's license, as an SPDX expression |
| `homepage` | Where the quill's source or docs live: an absolute `http` or `https` URL naming a host |
| `requires` | The oldest Quillmark the quill loads on: `">=MAJOR.MINOR"` or `">=MAJOR.MINOR.PATCH"` |
| `exclude` | Gitignore patterns for files in the quill's directory that are not part of the quill |
| `ui` | Card UI for `main`, used only when `main.ui` is absent |

`quill.description` describes the package. The document's own label is `main`'s `title` and `description`.

**`requires`** is quoted, since a bare `>` opens a YAML folded scalar. An older release refuses the quill with one error before any other check, so keys it does not know yet are not reported as typos. Spell it exactly as above, with no extra spaces.

**`license`** is one line, with ids spelled as the [SPDX License List](https://spdx.org/licenses/) spells them and `AND`, `OR`, `WITH` in uppercase: `MIT`, `Apache-2.0 OR MIT`, `GPL-3.0-or-later WITH Classpath-exception-2.0`. A license not on the list is `LicenseRef-<name>`. Write `OR`, not `/`, and do not use `NOASSERTION`. A deprecated id such as `GPL-3.0` loads with a warning.

**`homepage`** holds no user name or password, no port above 65535 and no invisible characters.

`license` and `homepage` reach neither the plate nor the authoring schema; they appear on `Quill.metadata`.

**`exclude`** lists quoted gitignore patterns read from the quill root: `"*.pdf"` matches at any depth, `"/notes.md"` at the root alone, `"drafts/"` a directory, and `"!cover.pdf"` keeps a file an earlier pattern left out. Loading, rendering and packing the quill all skip those files. A plate that reads an excluded file fails, and the hint names the pattern.

```yaml
quill:
  name: paper
  version: "0.1.0"
  backend: typst
  description: A conference paper
  exclude: ["*.pdf", "*.docx", "drafts/"]
```

Some paths are never part of a quill: `.git`, `target`, `node_modules` and `out` at the quill root, and any `.gitignore`. `out/` is where a tool run inside the quill writes its output, such as `quillmark render` with no `-o`. `Quill.yaml` is always part of the quill.

### Example document

A quill's example document shows it filled in. It is built from `Quill.yaml`: each field's [`example`](#example) and each `body.example`, written over the seeded document (`Quill.example_document()`). Its values are made up. Starter content writers keep belongs in a template, not an example.

- A field with no `example` is left out and renders its default. A typed table with none gets one row of its columns' examples, a matrix its first member with its columns' examples, and a `variants:` enum the variant its `example` names.
- An `example` wins over a card kind's `seed` where both name a field.
- A quill that declares no example has no example document. A file named `example.md` is an ordinary file.
- `quillmark check` renders it after the empty and seeded documents, and any diagnostic on it, a warning included, fails the check.

## `schema` section

`schema:` declares what a document holds, one entry per card: `main`, the document itself, and each [card kind](#card-kinds). Every entry takes the same keys: `fields`, and optionally `title`, `description`, `ui` and `body`. A card kind also takes `seed`. A document names each the same way: `$kind: main` on its first block, `$kind: <name>` on a card.

So that a forgotten `main:` is caught, `fields`, `body`, `title`, `description`, `ui` and `seed` cannot be card-kind names.

Field keys are `snake_case` (`^[a-z][a-z0-9_]*$`), and `body` is reserved for the card's own body. Fields display in the order they are declared, at every depth. A card declares at most 1000 top-level fields; nested properties, `items` and variant fields count toward the field that holds them.

### Field properties

| Key | Sets |
|---|---|
| `type` (required) | The [field type](#field-types). A trailing `?` makes it [optional](#optional-fields-t) |
| `title` | The field's label, where the humanized key reads wrong (below) |
| `description` | Help text for the writer |
| `default` | What the field renders when nobody answers it ([`default`](#default)) |
| `example` | A made-up value for the [example document](#example-document) ([`example`](#example)) |
| `values` | `enum` (required): the choices ([enums](#enums)) |
| `variants` | `enum`: fields that exist only for one choice ([variants](#variants-fields-that-exist-only-for-one-choice)) |
| `items` | `array` (required): the element's field schema |
| `properties` | `object` (required) and `matrix`: the nested field schemas |
| `members` | `matrix` (required): the roster, `id: Title` ([matrix](#matrix-a-vocabulary-the-author-ticks)) |
| `open` | `matrix`: whether a document may add items. Default `false` |
| `shape` | `text` and `richtext`: `line` (default), `lines` or `blocks` ([shape](#the-shape-of-a-text-field)) |
| `min`, `max` | `number` and `integer`: the least and greatest value ([number bounds](#number-bounds-min-and-max)) |
| `max` | `array`, `text` and `richtext`: how many elements or characters the page holds ([`max`](#max-what-the-page-holds)) |
| `ui` | Editor hints ([UI hints](#ui-hints)) |

**`title`** is the label an editor shows and the name a person uses for the field. Without one, consumers humanize the key (`@quillmark/svelte` shows `memo_for` as "Memo for"), so declare it only where that reads wrong. It is literal text with no `{field}` placeholders. An array's `items` takes none; the array's own title names the list.

```yaml
memo_for:
  type: array
  title: To
  items: { type: text }
```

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

An unanswered field renders its `default`, else its [blank](typst-backend.md#blank-values), else `none` when its type is [optional](#optional-fields-t). A blank `default` (`""`, `[]`, `{}`) renders the same as none; `0` and `false` are values and print.

A `default` sits on a value: a leaf, an `array` or a `matrix`. An `object` takes none; give its properties defaults instead. Each property's default applies whether or not the document writes the object, so `address: {}` changes nothing. An `array` keeps its own `default`, since `items` fixes the element type but not the count, and each element it supplies is completed against `items`.

Nothing is required: there is no `required:` key, and an unanswered field still renders. A sample value is an `example`; a format hint is `description` text.

### `example`

A made-up value showing what an answer looks like. It never answers the field: an unanswered field still renders its `default` or blank.

```yaml
signer:
  type: array
  items: { type: text }
  description: "Line 1: name as signed. Line 2: duty title."
  example:
    - JANE Q. DOE, Capt, USAF
    - Chief, Knowledge Operations
```

- It must pass the field's checks, as a `default` must, and a `richtext` example must import without losing anything.
- It may sit beside a `default`, and on an optional field.
- It goes on any field at any depth. An `object` takes none; its properties hold their own. A `variants:` enum's example is the member alone.
- A table's `example` is its rows; a matrix's is the members it holds.

## Field types

| Type | Holds |
|---|---|
| `text` | Literal, unformatted text: `*a*` stays four characters. One line unless `shape` says otherwise. A plate that computes with it reads [`qm.str`](typst-backend.md#text-as-a-str) |
| `richtext` | Formatted text, written as Markdown. One line unless `shape` says otherwise |
| `enum` | One of the strings in `values`, or the [blank](#the-blank-values-is-for-choices-not-for-the-absence-of-one) |
| `number` | A number, integer or decimal |
| `integer` | A whole number within 64 bits; a larger one takes `number` |
| `boolean` | `true` or `false` |
| `date` | `YYYY-MM-DD`, or [`today`](#today) |
| `datetime` | `YYYY-MM-DDThh:mm[:ss]`, with no offset, no fractional seconds and a `T` separator |
| `array` | An ordered list of `items` |
| `object` | A map of named `properties` |
| `matrix` | The held members of a fixed roster ([matrix](#matrix-a-vocabulary-the-author-ticks)) |
| `image` | A picture the writer supplies, `{src, alt}` ([below](#image)) |
| `bibliography` | The works a document cites, as BibTeX ([below](#bibliography)) |

`date` and `datetime` do not overlap: a date takes no time, a datetime needs one, and neither is truncated. A field holding both kinds of value has no correct type; normalize the values or split the field. A value outside its grammar fails the render, and `quill.validate(doc)` names the field.

Where a `text` field is declared, a bare `true`, `47` or `1.50` in a document reads as its text (`true`, `47`, `1.5`).

### Choosing among `enum`, `text`, and `richtext`

1. Is the set of allowed values closed? Then it is an `enum`: a stored id the plate branches on.
2. Otherwise it is open text. Should Markdown format it (`richtext`: `*a*` becomes emphasis) or stay literal (`text`)?

A name, a URL or a reference key is `text`. Then pick the [shape](#the-shape-of-a-text-field).

Changing a field's type reinterprets every stored value at the next load, with no warning; `text` to `richtext` is lossy, since stored delimiters become markup. A type change is a new quill version ([Quill Versioning](versioning.md)). Changing a date field's type rewrites nothing either: a stored value the new grammar rejects fails at render, so fix stored documents first with `quill.reader(doc).get(..)` and `quill.writer(doc).set(..)`.

### The shape of a text field

`type` says how characters are read; `shape` says how much the value holds. Each shape holds everything the one before it does.

| `shape` | Holds | A newline |
|---|---|---|
| `line` (default) | One line | A space in `richtext`; refused in `text` |
| `lines` | Lines and paragraphs | A line break; a blank line is a paragraph break |
| `blocks` | Also headings, lists, quotes, code and tables | As `lines` |

| Declaration | Holds |
|---|---|
| `{ type: text }` | One literal line |
| `{ type: text, shape: lines }` | Literal lines |
| `{ type: richtext }` | One formatted line |
| `{ type: richtext, shape: lines }` | Formatted lines: an address, a signature block |
| `{ type: richtext, shape: blocks }` | Formatted paragraphs, lists and other blocks |

Inline formatting and `$…$` equations work in every `richtext` shape; a `$$…$$` display equation takes `shape: blocks`. Block syntax a shape does not hold prints as typed: in a `line` or `lines` field, `1. Alpha` and `- Bravo` are text, not a list. `text` holds no blocks, so it does not take `shape: blocks`. The document body is a `richtext` of `blocks`.

Trailing whitespace on a `text` value is dropped, including the newline a YAML `|` block keeps. A line break stored in a one-line `text` renders as a space, with a warning.

### `today`

A `date` value may be the word `today`, in a document or as a `default`. The document stores `today`, and the render supplies the date:

```yaml
issued:
  type: date
  default: today
```

The CLI and the bindings use the local date unless given one: `quillmark render --today 2026-03-14`, `engine.render(quill, doc, opts, "2026-03-14")` in WASM, `engine.render(..., today=date(2026, 3, 14))` in Python. A plate's `datetime.today()` returns the same date. A document that writes a date pins it.

### Optional fields: `t?`

An unanswered `number` reaches the plate as `0` and a `boolean` as `false`, which read as answers. Append `?` to the type when the plate must tell "nobody answered" apart:

```yaml
quorum:
  type: integer?        # none when unanswered
```

| Declaration | Unanswered, the plate reads |
|---|---|
| `type: t` | The type's [blank](typst-backend.md#blank-values); `none` for a `date` or `datetime` |
| `type: t` with `default` | The default; `none` for a `date` or `datetime` defaulting to `""` |
| `type: t?` | `none` |

- Any value takes `?`: every scalar type, `text`, `richtext`, `date`, `enum`, `array` and `matrix`. An `object` and an `enum` with `variants:` do not; mark the fields inside them.
- A `t?` field takes no `default`.
- A written value is kept: `0`, `false`, `""` and `[]` are answers. On an `enum?`, `""` is the blank and reads `none`.

### Number bounds: `min` and `max`

A `number` or `integer` takes `min:`, `max:` or both. Each bound is itself allowed.

```yaml
tax_rate:
  type: number
  min: 0
  max: 100
quantity:
  type: integer
  min: 1
  default: 1
```

A value outside its bounds is an error, `validation::out_of_range`, and the document does not render, as with an `enum` value that is not in `values`. Bound what the plate cannot draw or the document cannot mean, such as a font size of 0 or a tax rate of 2000. A credit note's negative quantity is a real value, so leave that open.

- A `default`, `example` or `seed` outside the bounds fails to load.
- An unanswered number renders `0`. Where the bounds leave `0` out, declare a `default` or make the type [optional](#optional-fields-t), or the quill fails to load.
- An `integer`'s bounds are whole numbers.
- There is no rule across fields, such as an end after a start.

### Image

An `image` field holds `{src, alt}`. `src` is a relative path such as `images/logo.png`, naming an attachment the host supplies ([key grammar](typst-backend.md#writer-supplied-images)), and `alt` describes the picture. A bare string is read as `src`. A plate draws it with [`qm.image`](typst-backend.md#images). It takes no `default` or `example`, and an `acroform` quill does not support it.

### Bibliography

A `bibliography` field holds BibTeX, the contents of a `.bib` file, and its entries' keys are what the document [cites](../authoring/markdown-syntax.md#references-and-citations):

```yaml
references: |
  @book{knuth1984, author = {Knuth, Donald}, title = {The TeXbook}, year = 1984}
```

A plate draws it with Typst's [`bibliography`](typst-backend.md#papers). An entry that does not read is left out, and so is a field of an entry where that field alone is at fault; each warns. A field naming an `@string` the source does not define, as IEEE's `IEEE_J_AC` is, is one, so include the definition. An `acroform` quill does not support it.

## Enums

`values:` lists the choices, and only `enum` takes it. A value is an id: what a document stores and what the plate reads. Spell it as a stable token (`separate_page`, not `Separate page`), since renaming one invalidates every document holding it. Where the text is itself the standard, as a marking such as `UNCLASSIFIED` is, the id is that text. A Typst plate maps each id to display words, and a PDF form dropdown shows the ids. The `@quillmark/svelte` picker shows each id humanized, as it does a key (`net_30` reads "Net 30", `separate_page` "Separate page"), and writes the id itself.

```yaml
format:
  type: enum
  values: [standard, informal, separate_page]
  default: standard
```

### The blank: `values:` is for choices, not for the absence of one

Every `enum` also accepts the blank, `""`, which means nobody has chosen. Quillmark supplies it: do not include `""` in `values:`. An enum with no `default` renders its blank, not its first choice, so reordering `values:` never changes what an unanswered document renders. `default: ""` is legal and renders the same.

Where "none" is itself a decision the document should record, make it a choice (`waived`, `n_a`). The blank means nobody chose; a choice means someone chose "none". [`ui.blank_title`](#ui-hints) labels the blank in a picker. A plate covers the blank beside the choices: [Blank values](typst-backend.md#blank-values).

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

- The field's `default` names the choice alone (`default: ""`, `default: CUI`); each variant field carries its own `default`.
- A plate reads a variant's fields inside the branch that selects it, where each is present and blank-filled ([Typst Backend](typst-backend.md)):

  ```typst
  ..if qm.data.classification.value == "CUI" {
    (controlled_by: qm.data.classification.controlled_by, poc: qm.data.classification.poc)
  },
  ```

- Switching to another choice keeps the answers in the document, with a warning, and they stop rendering. Switch back and they return. Remove the field to drop them.
- A variant field may have any type a card field has, but no `variants:` of its own, and none is named `value`.
- `variants:` goes on an enum that is a card field or an object's property, not inside an array, a matrix or another variant. It keys only on declared choices, never `""`.
- Several variants may declare the same field name only if they declare it identically. Share a field set with a YAML anchor.

## Arrays and objects

An `array` declares its element under `items:`. Each element is checked against it.

```yaml
tags:
  type: array
  items: { type: text }
sections:
  type: array
  items: { type: richtext, shape: blocks }
```

A typed table is an `array` whose `items` is an `object`:

```yaml
cells:
  type: array
  items:
    type: object
    properties:
      category: { type: text }
      score: { type: number }
```

An `object` holds named `properties`:

```yaml
address:
  type: object
  properties:
    street: { type: text, default: "5000 Forbes Ave" }
    city: { type: text }
```

Containers nest freely: a property or element is an ordinary field. Each leaf has an address spelled by its path (`contact.address.city`, `grid.0.0`). A document may write a single value where an array is declared: `tags: one` means `tags: [one]`.

An editor labels a collapsed row from its own values, first property first, so declare first the property that names the row.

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

A document over the cap gets a warning, not an error: it still renders, and the plate decides what happens to the surplus. A `default` or `seed` over the cap fails to load. Each declaration carries its own cap.

Characters are counted in the plain text: markup, tables and images do not count, a line break counts as one, and trailing line breaks, or a one-line `text`'s trailing spaces, do not count. An unquoted number counts as its text, so `ssn: 1234567890` is ten characters. On an `acroform` quill the cap is the form field's maximum length.

Neither takes a `min:`, since no field is required.

### Matrix: a vocabulary the author ticks

A `matrix` is a fixed vocabulary printed in full, where the writer ticks what applies and may annotate each tick:

```yaml
qualifications:
  type: matrix
  members:                      # ordered: id: Title
    sq_cc_candidate: Sq/CC Candidate
    flight_cc: Flight CC
  properties:                   # columns; omit for a plain checklist
    detail: { type: text, default: "" }
```

Member ids are `snake_case`; the title is for display. `held` and `title` cannot be column names. A document ticks a member by writing it, and unticks it by removing it:

```yaml
qualifications:
  flight_cc: true                 # held; columns take their defaults
  sq_cc_candidate: { detail: "2024" }
```

A mapping is held whatever it holds, `{}` included; `false` is the same as absent. A document never writes `held`, and a member the roster does not declare is refused.

The plate receives the held members in roster order, each with its columns. [`qm.roster`](typst-backend.md#matrices) gives it every member, held or not. A column's `default` is what a ticked member's unanswered column renders. A `default` on the matrix is the set an unanswered document holds; `matrix?` renders `none`; otherwise it renders `{}`. `qualifications.flight_cc` addresses the tick, and `qualifications.flight_cc.detail` its column.

#### Open rosters: items the author adds

`open: true` lets a document add items beside the roster, each under a `snake_case` id with a `title`:

```yaml
qualifications:
  wing_ig: { title: Wing IG, detail: 81 TRW }   # an added item
```

- An added item takes the same columns. Its `title` is one line of `text` and must not be blank.
- The plate receives the held roster members, then the added items sorted by id. `qm.ink(row.value, "title")` prints an added item's title with its click-to-edit region; `row.title` prints it plainly.
- Name ids as their titles read (`joint_qualified_officer`, not `jqo`): the ids are all a model sees of the roster.
- An id the roster later declares becomes that member, with no migration; its stored `title` then warns until removed.
- Titles are not compared: an added item titled like a roster member prints beside it.
- The `acroform` backend does not support `open`.

### Grouping

Group related fields under a top-level `object`. Its `title` and `description` label the group, which an editor draws as a frame:

```yaml
schema:
  main:
    fields:
      subject: { type: text }
      addressing:
        type: object
        title: Addressing
        description: Who the memo is for and from.
        properties:
          memo_for: { type: array, items: { type: text } }
          memo_from: { type: array, items: { type: text } }
```

A group is data: the document nests its fields under the group's key (`addressing: { memo_for: [...] }`) and a plate reads `data.addressing.memo_for`. Moving a field between groups changes its address, a MINOR bump like a rename. Ungrouped fields draw above every group, so declare them first. Grouping is optional.

### UI hints

A field's `ui:` holds hints for an editor, not rules. Hints never reach the authoring schema, so anything a writer must know goes in `title` or `description`. `ui` holds no label and no shape: use the field's `title` and `shape`.

| Key | Sets |
|---|---|
| `blank_title` | The label of an `enum`'s blank in a picker |
| `compact` | `true` asks to share a row with its neighbours; `false` asks for a row of its own |
| `layout` | `table` draws a typed table as a grid |

**`blank_title`** is worth setting only where an empty row would read badly. An editor keeps the blank selectable, since choosing it is how a writer clears the field. A stored `""` is an answer and wins over a `default`.

```yaml
classification:
  type: enum
  values: [UNCLASSIFIED, CUI, SECRET]
  ui: { blank_title: "(no marking)" }
```

**`compact`** is a request, granted only where a neighbour packs too. Without it, `date`, `datetime`, `enum`, `integer`, `number` and `boolean` pack, and the other types take a full row. A `text` field packs only with `compact: true`. An `array`, an `object`, an `enum` with `variants:`, and a `lines` or `blocks` field never pack. On a `matrix`, `compact: true` sets the members side by side. Properties of a card-level object follow the same rule; fields inside array rows, variants, matrices and tables ignore it.

```yaml
rank:
  type: text
  ui: { compact: true }
```

**`layout: table`** goes only on a typed table, and every column must be a leaf (not an `array`, `object` or `matrix`). Without it an editor shows one collapsed row at a time, which suits long prose. An editor falls back to rows where the columns do not fit.

```yaml
tours:
  type: array
  ui: { layout: table }
  items:
    type: object
    properties:
      unit: { type: text, default: "" }
      duration: { type: integer, default: 0 }
```

## Card kinds

Every entry of `schema:` but `main` is a card kind: a block a document repeats any number of times, in any order. A kind name matches `[a-z_][a-z0-9_]*`. A document writes a card as a `~~~` block with `$kind: <kind>` ([card-yaml Blocks](../authoring/card-yaml.md#card-blocks)).

```yaml
schema:
  indorsement:
    title: Routing indorsement
    description: Chain of routing endorsements.
    body:
      description: The indorsement text.
    fields:
      from: { type: text }
```

| Key | Sets |
|---|---|
| `title` | The kind's label in a picker or add-card menu. Literal text; the key, stored as `$kind`, can stay while the title changes |
| `description` | Help text on the card's purpose |
| `fields` | The card's fields, as `main`'s |
| `body` | The card's prose; without it the card takes none ([below](#card-level-body)) |
| `seed` | What a new card starts with ([below](#card-level-seed)) |
| `ui` | Holds only the deprecated `groups` registry; group with an [`object`](#grouping) instead |

`main` takes the same keys except `seed`. `quill.ui` applies to `main` only when `main.ui` is absent; even `ui: {}` replaces it.

An editor labels a card from its own values, first field first, so declare first the field that names it.

A card is a part someone writes, in document order among other kinds, or one that holds flowing prose. A repeated record someone fills in is a row: an `array` of `object` on its parent, which reaches the plate as `card.rows`. A kind with no `body:` gets a warning pointing at that shape; ignore it for a card that exists for its position, such as a page break.

### Card-level `body`

A card takes body prose, the Markdown after its fields, only when its kind declares `body:`. A bare `body:` is enough. The body is always a `richtext` of `blocks`.

| Key | Sets |
|---|---|
| `description` | What the body holds, for the writer |
| `example` | A made-up body for the [example document](#example-document); it must import without losing anything |

```yaml
schema:
  main:
    body:
      description: Plain paragraphs, numbered for you.
      example: |
        Each group reviews every office of record it owns.
```

Body text on a card whose kind has no `body:` does not render, and `quill.validate(doc)` warns.

### Card-level `seed`

`seed` is what a new card of the kind starts with: values for its fields and an optional `$body`. It has the same shape as a document's `$seed.<kind>`, so a block copies between the two unchanged.

```yaml
schema:
  indorsement:
    seed:
      signature_block:
        - FIRST M. LAST, Rank, USAF
        - Duty Title
      $body: Write the indorsement here.
    fields:
      signature_block: { type: array, items: { type: text } }
```

- A document's `$seed.<kind>` replaces it whole, `$body` included; `$seed.<kind>: {}` seeds nothing.
- A seeded value becomes the card's own content: it prints, and later changes to `seed` do not reach existing cards. What renders when nobody answers is a `default`.
- A placeholder prints until replaced; a format hint goes in `description`.
- Each value must pass its field's checks, and `$body` needs a declared `body:`. A seed must change something: an empty seed, a blank `$body`, or a value equal to what the field renders unanswered is refused.
- `main` takes no `seed`.

## `typst` section

The Typst backend compiles `plate.typ` at the quill root. The optional `typst` section names another file:

| Key | Sets |
|---|---|
| `plate_file` | The plate's path from the quill root, with `/` between steps. Default `plate.typ` |

```yaml
typst:
  plate_file: tpl/main.typ
```

The path is relative: no leading `/`, no `..` step and no `\`. `./` and doubled slashes drop. `quillmark check` checks that the plate exists. An empty `typst:` section is the same as none. A quill using a key a later release adds declares that release in [`requires`](#quill-section). Packages are vendored under `packages/`, not declared here ([Typst Backend](typst-backend.md#typst-packages)).

An `acroform` quill's section takes no keys.

## Reading the schema programmatically

Quillmark derives a public schema from `Quill.yaml`, with `ui` hints kept as written:

- Rust: `QuillConfig::schema()` (JSON) or `QuillConfig::schema_yaml()` (YAML)
- Python: `quill.schema` (a dict)
- WASM: `quill.schema` (JSON)

`enum` `values` appear as declared, without `""`. The authoring schema carries each field's `title`, `description`, `default` and `example` (as `examples`), a number's `min` and `max` as `minimum` and `maximum`, any other `max` as `quillmark:maxItems` or `quillmark:maxLength`, and a matrix roster as `quillmark:roster`. It never carries `ui`.
