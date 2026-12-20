---
title: "PDF Form Backend (acroform)"
description: "Fill a PDF form you already have: ship the form's pages and a Form.yaml that places each field, and Quillmark fills them from the document."
---

The `acroform` backend fills in a PDF form you already have. You supply the form's pages and a file that says where each field goes. It compiles no Typst.

## The files a quill ships

An `acroform` quill has no plate. It ships two files beside `Quill.yaml`:

```
my-form/
├── Quill.yaml
├── form.pdf     # the form's pages, with its fillable fields removed
└── Form.yaml    # where each field goes and which document field fills it
```

- **`form.pdf`** is the background: the pages, rules, boxes and labels, with no form fields left in it. Quillmark refuses a background that still has form fields.
- **`Form.yaml`** places each field (`page`, `rect`) and names the document field that fills it (`schema_field`). The field's kind, options and tooltip come from the quill's schema, so `Form.yaml` does not repeat them.

Quillmark writes the fields fresh from `Form.yaml` over the background. `form.pdf` needs a classic cross-reference table; Quillmark refuses one that uses cross-reference streams, and `qpdf --object-streams=disable in.pdf form.pdf` rewrites it.

:::note[Where the files come from]
Quillmark checks a stripped `form.pdf` but does not make one: decrypting a source PDF, removing its fields and recording where they were is a separate step. The `sample_form` fixture in `crates/fixtures/resources/quills/sample_form/` is a worked example.
:::

## `Quill.yaml`

An `acroform` quill declares `backend: acroform`. It usually declares no `body:`, since a form is filled from fields. Fields are declared as for any quill:

```yaml
# yaml-language-server: $schema=https://quillmark.dev/schemas/quill.schema.json
quill:
  name: sample_form
  version: 0.1.0
  backend: acroform
  description: "Demo PDF form filled by the acroform backend."

schema:
  main:
    fields:
      full_name:
        type: text
        default: ""
        description: Full legal name of the applicant.

      comments:
        type: array
        items:
          type: text
        default: []
        description: "Free-form comments, one per line."

      agree:
        type: boolean
        default: false
        description: Whether the applicant agrees to the terms.

      favorite_color:
        type: enum
        values: [red, green, blue]
        default: red
        description: Favorite color.

      headline:
        type: richtext
        default: ""
        description: "One-paragraph headline."
```

The [Quill.yaml reference](quill-yaml-reference.md) lists every field type.

## `Form.yaml`

`Form.yaml` holds two lists. **`fields`** are bound: each names a `schema_field` and takes its widget kind from the schema. **`widgets`** are unbound: no document field fills them, a signer does, so each declares its own `type`.

```yaml
schema: quillmark/form@0.2.0

fields:
  - name: FullName
    schema_field: full_name
    page: 0
    rect: { x: 180, y: 100, w: 340, h: 20 }

  - name: Comments
    schema_field: comments
    page: 0
    rect: { x: 180, y: 140, w: 340, h: 80 }

  - name: Agree
    schema_field: agree
    page: 0
    rect: { x: 180, y: 240, w: 14, h: 14 }

  - name: FavoriteColor
    schema_field: favorite_color
    page: 0
    rect: { x: 180, y: 280, w: 340, h: 20 }

  - name: Headline
    schema_field: headline
    page: 0
    rect: { x: 180, y: 520, w: 340, h: 20 }

widgets:
  - name: Signature
    type: signature
    page: 0
    rect: { x: 180, y: 330, w: 340, h: 40 }

  - name: SignerRole
    type: choice
    options: [witness, notary, guardian]
    page: 0
    rect: { x: 180, y: 470, w: 340, h: 20 }
```

The file is YAML 1.2, where only `true` and `false` are booleans, so `options: [yes, no]` holds two strings. A generator may write JSON, as long as it writes no key twice and escapes control characters such as DEL (`\u007f`). A load error names its line and column.

:::caution[Quote text holding ` #` or `: `]
An unquoted ` #` starts a comment, so `tooltip: Box 14b #2` reads as `Box 14b` with no error, and an unquoted `: ` fails the load. Quote such a value: `tooltip: "Box 14b #2"`.
:::

### Bound field keys (`fields`)

| Key | Meaning |
|---|---|
| `name` | Required. The field's name in the PDF, unique across both lists. Entries naming the same `schema_field` become one field shown in several boxes, so editing either box in a viewer changes both. |
| `schema_field` | Required. The document field that fills this box. A path that does not resolve against the schema fails the load. |
| `page` | Required. 0-based page of `form.pdf`. |
| `rect` | Required. `{x, y, w, h}` in PDF points (1/72 inch) from the page's top-left corner. A box with no width or height, or wholly off its page, fails the load. |
| `tooltip` | Optional. The tooltip a viewer shows; defaults to the schema field's `description`. |
| `option` | Optional. One value of an `enum` field: the box becomes a radio button, checked when the field holds that value. Bind one box per value to lay out a printed group that answers one question; a viewer keeps the group exclusive. A variant container binds its discriminant, `classification.value`. A value outside the enum, or `Off`, fails the load. `option` needs `quillmark/form@0.3.0`, and a quill using it declares `requires: ">=0.127"`. |

### Unbound widget keys (`widgets`)

| Key | Meaning |
|---|---|
| `name` | Required. Unique across both lists. |
| `type` | Required. `text`, `checkbox`, `choice` or `signature`. |
| `page`, `rect` | Required. As for a bound field. |
| `tooltip` | Optional. |
| `multiline` | Text only. `true` for a multi-line box. |
| `options` | Choice only. The dropdown options, as strings. |

### Which widget a field becomes

A bound field's widget comes from its schema field. A field no row fits fails the load.

| Schema field | Widget |
|---|---|
| has `enum` values | dropdown of those values |
| has `enum` values, with `option` set | radio button for that value |
| `boolean`, or a `matrix` member | checkbox |
| `text`, `richtext`, `number`, `integer`, `date`, `datetime` | text box |
| array of the above | text box, one element per line |
| `object`, `matrix`, array of objects | none: bind the fields inside it |

A matrix member binds as a checkbox at its own address (`qualifications.flight_cc`), checked when the document holds the member, and its columns as text boxes beside it (`qualifications.flight_cc.detail`). An open matrix fails to load, since a form has no box for an item a document adds.

A text box is multi-line when the schema field's `shape` is `lines` or `blocks`, when it binds an array, or when its value holds a line break. A `max:` on a `text` or `richtext` field caps what a writer can type in a viewer.

A text box shows a richtext value as plain paragraphs. Headings, code blocks, lists, quotes and definitions land as plain lines; rules, tables, images, footnotes and equations are left out, and `validate` warns about each.

### Coordinates

`rect` measures from the top-left corner of the page as a viewer shows it. A cropped or shifted background, as `pdfcrop` leaves one, needs no adjustment.

### Schema version

`schema` is `quillmark/form@<version>`. The current format is `quillmark/form@0.3.0`, which adds `option`; a `0.2` file reads unchanged. Unknown keys are ignored. A version below `0.2` or under another major fails to load.

### Styling

The background draws everything visible, and each widget is a transparent box over it. Every widget uses one style, a standard font in auto-sized black text, and `Form.yaml` carries no fonts, colors or borders.

## How values bind

Each bound field reads its `schema_field` from the document, after validation and with defaults filled, as a Typst plate sees it.

A `schema_field` is a path from a schema field name, with an optional array index or nested key: `full_name`, `comments.0`, `address.street`. A `.N` segment needs an array and a `.key` segment an object, and a miss fails the load, naming the segment.

| Widget | Value |
|---|---|
| text | The value as text; an array joins one element per line. Empty is blank. |
| checkbox | Checked when the value is `true`, when a matrix member is present, or, with `option`, when the enum holds that value. |
| choice | Selected when the value matches an option exactly; otherwise blank. |
| signature | Never filled. |

A field whose value is absent or `null` renders empty.

### Card-instance addressing

A `schema_field` that starts with `$cards` binds one card from the document, by kind and index: `$cards.indorsement.1.from` is the `from` field of the second `indorsement` card, whatever other cards sit between. A position alone (`$cards.0.from`) is refused, since which card sits there varies by document. A form lays out a fixed number of card slots this way.

:::caution[Static forms only]
`acroform` fills only the pages `form.pdf` has. It adds no continuation page, so cards beyond the form's slots are left off.
:::

## Signature fields

A `type: signature` widget is an empty signature field, which a viewer that supports signing offers as a place to sign. Quillmark does no cryptography: sign the output with Acrobat, pyHanko or another signing tool.

## Output formats

The backend renders PDF only, always as a fillable form. SVG, PNG and page selections are refused. A live preview still draws the filled form.

Each field holds its value, and the PDF also carries a drawn image of it for viewers that do not draw fields themselves. A long value shrinks to fit its box, down to 4 pt; one that still does not fit is cut off. Either way, a value that fits only below 6 pt, too small to read in print, warns that it does not fit.

In a viewer that draws fields itself (Acrobat, Chrome, Preview, pdf.js) the value shows exactly. A viewer that does not, such as a raster pipeline, Ghostscript or the live preview, shows the drawn image, where:

- characters outside Windows-1252 (CJK, emoji, many symbols) draw as `?`, with a warning;
- alignment is not applied: text starts at the box's left edge;
- overflow is clipped at the box's edge.

### Field regions

An app that overlays the form can get each bound field's position from a session's `regions()`, or from a render that asks for them (`regions: true` in JavaScript, `regions=True` in Python). Each region names its `field` path, its 0-based `page` and its `rect` as `[x0, y0, x1, y1]` in PDF points from the bottom-left corner. An unbound widget has no region.

### Widgets

An app that fills the form on the page reads the live session's `widgets()`, in JavaScript. It lists every box the reader can fill, bound fields then unbound widgets, each in the order `Form.yaml` declares them: its `field` as a document path, its `page` and `rect` as a region gives them, the form's `tooltip`, and its `kind`, one of `text`, `checkbox`, `radio`, `choice` or `signature`. A text or choice widget names its `face`, a checkbox or radio whether it is `checked`, and a radio its `option`. A widget bound into a card slot the document has not filled has no `field` and names the slot as `vacant`: the card kind, the slot's ordinal and the field inside the card.

`fit(index, text)` sets any text in the text or choice widget at that index as the page would draw it: the font `size`, the first line's `x` and `baseline` in points from the box's bottom-left corner, the `leading`, the wrapped `lines` and whether the text `overflows` the box. An app that types over the box places its text by it, so the letters do not move when the page redraws.

A schema field no box binds has nowhere on the page to be answered, so `quillmark check` warns `acroform::field_without_box` for each. It stays a warning: a field a host or an import fills, and the page never shows, is legitimate. A number box whose field should rest empty until answered declares its type optional, `integer?` or `number?`, since an unanswered `integer` renders `0`.
