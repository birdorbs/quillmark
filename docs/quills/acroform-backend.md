---
description: "Fill existing PDF forms from Markdown with quillmark's acroform backend: a stripped background PDF, a Form.yaml that places each widget, and no Typst."
---

# PDF Form Backend (acroform)

The `acroform` backend fills an existing PDF form. Where the Typst backend draws pages from a plate, `acroform` stamps a fresh AcroForm onto a background PDF and binds the document's values into its widgets. It compiles no Typst.

## The two-asset model

An `acroform` quill ships **two assets at its root** instead of a plate:

```
my-form/
├── Quill.yaml
├── form.pdf     # the stripped background: pages + chrome, no form fields
└── Form.yaml    # the value-free field reconstruction spec
```

- **`form.pdf`**, the *stripped background*: the normalized form with its `/AcroForm`, widget annotations, and page `/Annots` removed (pure pages, rules, boxes, and labels).
- **`Form.yaml`**, the value-free **placement + binding** layer: where each widget sits (`page`, `rect`) and which schema field it binds (`schema_field`). Everything intrinsic (widget kind, choice options, multiline, tooltip) is *derived* from the quill schema, not restated here.

At load the backend binds each field's value from your document data and writes the AcroForm **fresh** from `Form.yaml` onto the background. It never reconciles a form already in `form.pdf`: a background that still carries one is refused (`pdf::existing_acroform`), since a second `/AcroForm` on the catalog is a dict the spec does not define and the old widgets would stay live in the page `/Annots`.

A catalog `/AcroForm null`, or a reference to a `null` or missing object, is no form (ISO 32000-1 §7.3.9), and the fresh `/AcroForm` replaces it. Nulling the key strips the catalog entry alone, as PyMuPDF's `xref_set_key` does, and leaves the old widgets in the page `/Annots`. A page whose `/Annots` hold a `/Subtype /Widget` is refused as `pdf::existing_acroform` too, and the message names the page.

The background's cross-reference data is a classic `xref` table. One held in a cross-reference stream, or a hybrid file whose trailer names `/XRefStm` or whose `/Prev` chain reaches such a stream, is refused as `pdf::xref_stream`: objects inside an object stream are invisible to the stamp. `qpdf --object-streams=disable in.pdf form.pdf` writes a classic table.

A tagged background stays tagged: each widget joins its structure tree as a `Form` element. A tree in a shape the stamp leaves as written, a `/ParentTree` of `/Kids`, or a `/K` array held in an object of its own where the widgets would join it, keeps the widgets out of it, and the PDF render warns `pdf::widgets_untagged`.

!!! note "Where the assets come from"
    quillmark checks a stripped `form.pdf` and does not produce one: decrypting, stripping and extracting a source PDF is a separate step. The `sample_form` fixture in `crates/fixtures/resources/quills/sample_form/` is a worked example.

## `Quill.yaml`

An `acroform` quill declares `backend: acroform` and has no plate. Its body is usually disabled, since a form is filled from fields. Fields are declared as for any quill:

```yaml
# yaml-language-server: $schema=https://quillmark.dev/schemas/quill.schema.json
quill:
  name: sample_form
  version: 0.1.0
  backend: acroform
  description: "Demo PDF form filled by the Typst-free acroform backend, over every field type it binds."

schema:
  main:
    body:
      enabled: false
    fields:
      full_name:
        type: text
        default: ""
        description: Full legal name of the applicant. Binds the FullName text field.

      comments:
        type: array
        items:
          type: text
        default: []
        description: "Free-form comments; each element becomes one line of the Comments field."

      agree:
        type: boolean
        default: false
        description: Whether the applicant agrees to the terms. Binds the Agree checkbox.

      favorite_color:
        type: enum
        values:
          - red
          - green
          - blue
        default: red
        description: Favorite color. Binds the FavoriteColor dropdown.

      headline:
        type: richtext
        default: ""
        description: "One-paragraph richtext bound to the Headline text field; lowered to plain text."
```

See the [Quill.yaml Reference](quill-yaml-reference.md) for the full field-type vocabulary.

## `Form.yaml`

`Form.yaml` carries two populations: **bound `fields`** that reference a `schema_field` and inherit their widget kind from the schema, and **unbound `widgets`** with no schema field (a signer fills them), which declare their own `type`:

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

  # Box 3 on the printed form: the terms checkbox.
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

  - name: SignerInitials
    type: text
    page: 0
    rect: { x: 180, y: 390, w: 120, h: 20 }

  - name: SignerConfirms
    type: checkbox
    page: 0
    rect: { x: 180, y: 430, w: 14, h: 14 }

  - name: SignerRole
    type: choice
    options: [witness, notary, guardian]
    page: 0
    rect: { x: 180, y: 470, w: 340, h: 20 }
```

The file is read as `Quill.yaml` is: YAML 1.2, where only `true` and `false` are booleans, so `options: [yes, no]` holds two strings. JSON is YAML 1.2, so a generator may write JSON into `Form.yaml` unchanged, with three exceptions:

- A string holding DEL, a C1 control other than U+0085, U+FFFE or U+FFFF written raw is refused by the parser. Escape such a character (`\u007f`).
- A key written twice in one object is refused, whatever the key.
- A `rect` value past `f32` range, such as `1e39`, is refused.

A YAML error, one of those three, or a key missing from an entry fails the load as `acroform::invalid_form_spec`, located at its line and column in `Form.yaml`.

!!! warning "Quote text holding ` #` or `: `"
    An unquoted ` #` starts a comment, so `tooltip: Box 14b #2` reads as `Box 14b` with no error, and an unquoted `: ` fails the load. Quote such a value: `tooltip: "Box 14b #2"`.

A bound field carries no `type`, `options` or `multiline`: `FullName` is a text box because `full_name` is a `text`, and `FavoriteColor` a dropdown of the `enum`'s values. The schema is the one place a field's kind is written.

### Bound-field keys (`fields`)

| Key | Required | Notes |
|---|---|---|
| `name` | yes | The field's `/T` entry: unique across **both** `fields` and `widgets`. Bound fields naming one `schema_field` are widgets of one field, which takes the first one's `name`, so a value printed in two boxes stays one value when someone edits either box in a viewer. The boxes with an `option` are one radio field, and the rest one field of the kind the schema gives. |
| `schema_field` | yes | The document field this widget binds to. Resolved against the quill schema at load; a dangling path is a load error (`acroform::dangling_binding`), not a silent blank. |
| `page` | yes | 0-based page index into `form.pdf`. |
| `rect` | yes | `{x, y, w, h}` in **PDF points** (1/72"), **top-left origin**, page-relative (see below). A box with no width or height, or wholly off its page, is a load error (`acroform::invalid_field_rect`). |
| `tooltip` | no | Overrides the widget's `/TU`. When omitted, the field inherits the schema field's `description`. |
| `option` | no | One value of an `enum` field. The widget is a radio button whose on-state is named by that value, checked when the field holds it, and its `/TU` defaults to the field's description followed by the value. Bind one per value to lay out a printed group of boxes that answers one question: the boxes binding one field are one radio field, so a viewer keeps them exclusive, and a person cannot untick the answer once there are two or more. A variant container binds its discriminant, `classification.value`. A field that is not an `enum`, a value outside it, or the value `Off`, the name a PDF gives every button's off-state, is a load error (`acroform::invalid_option`). `option` is `quillmark/form@0.3.0` vocabulary: quillmark before 0.127 ignores it and draws a dropdown in the box, so a quill using it declares `requires: ">=0.127"`. |

### Unbound-widget keys (`widgets`)

An unbound widget has no `schema_field`, so it cannot inherit a kind: it declares one.

| Key | Required | Notes |
|---|---|---|
| `name` | yes | The widget's `/T` entry: unique across both populations. |
| `type` | yes | One of `text`, `checkbox`, `choice`, `signature`. |
| `page` | yes | 0-based page index into `form.pdf`. |
| `rect` | yes | Same top-left geometry as a bound field. |
| `tooltip` | no | The widget's `/TU`. |
| `multiline` | text only | `true` for a multi-line text box. |
| `options` | choice only | The dropdown options, as bare strings. |

### Widget-kind projection

A bound field's kind is derived from the **capability of the resolved schema field**, not its `type` token. The projection is total, or the quill fails to load:

| Resolved schema field | Widget kind |
|---|---|
| has `enum` values | **choice**, options = the enum values |
| has `enum` values, with the field's `option` set | **radio button**, checked for that value |
| `boolean`, or a `matrix` member (its tick) | **checkbox** |
| `text`, `richtext`, `number`, `integer`, `date`, `datetime` | **text** |
| array of the above (scalar or prose) | **text**: elements joined with newlines |
| `object`, `matrix`, or array of objects | **load error** `acroform::unbindable_field` |

A container has no widget shape of its own; the value positions inside it do, and each binds at its own address. A matrix member's own address is its tick, a checkbox at `qualifications.flight_cc` checked when the document holds the member, and its columns are text widgets beside it (`qualifications.flight_cc.detail`). An open matrix fails to load (`quill::open_matrix_unsupported`): a form has no widget for an item a document adds.

A text widget bound to a `text` or `richtext` field declaring `max:` carries it as `/MaxLen`, so a viewer stops input at the cap. A value already past the cap stamps without `/MaxLen`, since a viewer would otherwise cut the value the document holds. The widget counts as a viewer does, in UTF-16 units of the drawn text, so a value under the cap that holds a character outside the Basic Multilingual Plane, such as an emoji, can also stamp without it. `validate` warns `validation::over_length` on a value past the cap either way. A scalar array's `max:` counts elements, so the joined widget carries none.

`multiline` on a text widget comes from the schema field's `shape`, `lines` or `blocks` (a scalar array is always multiline), and a value holding a newline (a richtext of two paragraphs, a block scalar) widens it to multiline whatever the schema said, so the file shows every line the preview does.

A text widget takes a richtext value's plain text: the backend draws paragraphs and nothing else. A heading, rule, code block, list, quote, definition, table, image, footnote or equation in a content field warns `backend::declined_construct` at `validate` and at render, once per field and construct. The text of a heading, code block, list, quote or definition still lands as lines; a rule, table, image, footnote or equation lands as nothing.

### Top-left coordinates

`rect` measures `x` and `y` from the top-left corner of the page as a viewer shows it: the page's `/CropBox` intersected with its `/MediaBox`. A background cropped or shifted away from `(0,0)`, as `pdfcrop` leaves one, needs no adjustment, and the backend flips to PDF's bottom-left origin itself.

A page whose canvas box is under a point per side carries no canvas to place anything on, and loading refuses it with `pdf::degenerate_page_box`.

### Schema versioning and unknown keys

`schema` is `quillmark/form@<version>`. The current format is `quillmark/form@0.3.0`, which adds a bound field's `option`, and a `0.2` file reads unchanged. An unknown key is ignored, so the format grows under a later minor. A version below `0.2` or under another major fails to load with `acroform::invalid_form_spec`.

### Styling

The background draws everything visible, and each widget is a transparent input over it. The backend sets every widget in one style, a standard font and auto-sized black text, and `Form.yaml` carries no fonts, colors or borders.

## Binding values

For every bound field, the backend reads its `schema_field` from the document's data and coerces it to the widget's kind.

- **The data is what a Typst plate sees**: validated, with defaults and blanks filled.
- **Addressing** is a shallow path rooted at a schema field name, optionally with an array index or nested key: `full_name`, `comments.0`, `address.street`. The path is validated against the schema at load: a `.N` segment requires an array, a `.key` segment requires an object, and any miss is a `acroform::dangling_binding` load error naming the failing segment.
- **Coercion is type-directed:**

| Type | Binding |
|---|---|
| `text` | String value; numbers/bools stringify; an **array joins with newlines** (one element per line: the multiline fill). Empty → blank. |
| `checkbox` | `true` → checked; otherwise unchecked. Binds a `boolean` field, which reaches here already coerced, or a matrix member, checked when the document holds it. With `option`, binds an `enum` and is checked when its value equals `option`. |
| `choice` | The value must match one of `options` exactly, else the field is left blank. |
| `signature` | Never bound: always an empty, signer-fillable widget. |

- **Unbound = blank.** A field with no `schema_field`, or whose bound value is absent or `null`, renders empty.

### Card-instance addressing

A `schema_field` rooted at the reserved `$cards` key binds one card instance from the document's `$cards` array (the same array the Typst plate iterates), **by kind + index**:

- `$cards.indorsement.1.from`: the `from` field of the second card whose `$kind` is `indorsement`, skipping intervening cards of other kinds.

An absolute index (`$cards.0.from`) is refused: the card at a position varies per document, so only the kind says which schema field a slot binds. A form lays out a fixed number of card slots this way, each a bound field on its own page.

!!! warning "Static forms only"
    `acroform` stamps over the pages `form.pdf` has. It appends no continuation page, so a document carrying more cards than the form has slots leaves the extra ones off the page.

## Signature fields

A `type: signature` entry under `widgets` is an unsigned signature widget, which a reader that supports form signing presents as a place to sign. quillmark performs no cryptography: sign the output with Acrobat, pyHanko or another signing tool.

## Output formats

The backend renders PDF alone, always an interactive form. SVG and PNG fail with `backend::format_not_supported`, and a page selection with `backend::page_selection_not_supported`. A live preview still paints: the canvas draws the same stamp as the PDF.

Each widget is a real field carrying `/NeedAppearances` **and** a baked `/AP` appearance stream drawing its current value. The two split the work: a viewer that synthesizes appearances (Acrobat, Chrome/pdfium, Preview.app, pdf.js's forms layer) rebuilds each value from `/V` and `/DA`, refitting it as the user types; a consumer that synthesizes nothing (a raster pipeline, Ghostscript, the canvas) draws the baked stream and shows the value rather than an empty box.

The baked stream fits the value as a viewer's auto-size does: a one-line value shrinks until it fits the box's width, and a multiline value breaks at spaces into lines of the box's width, shrinking until they fit its height, down to 4 pt. A value that does not fit even at 4 pt is cut off at the box's edge, and the session warns `acroform::text_overflow` at its field.

A checkbox bakes both of its states, checked or not: `/AP << /N << /Yes … /Off … >> >>`, with `/AS` and `/V` naming the current one. `Yes` draws the check mark and `Off` draws nothing, the background owning the box itself. A later stage that fills the delivered PDF toggles a box by renaming `/AS` and `/V`, as pypdf does, with no appearance to regenerate. A radio button bakes the same two states under its own on-state, `/AP << /N << /green … /Off … >> >>`, and the radio field's `/V` names the value the document holds, or `Off` when no button stands for it.

### Baked-appearance fidelity limits

The `/V` a stamped field carries is always the value, and a synthesizing viewer renders from it. The baked stream approximates it in three ways:

- **Non-WinAnsi characters draw as `?`.** The stream encodes text as WinAnsi (CP1252). Any code point outside that range (CJK, emoji, and many symbols) is substituted with `?`, while `/V` keeps full Unicode (UTF-16BE). A field whose value is `日本語` shows correctly in Acrobat but as `???` on the canvas. The session warns `acroform::unencodable_text` at each such field, with how many characters it draws as `?`.
- **Justification is not applied.** The stream draws from the box's left edge; `/Q` (the `align` dial) moves the text only in a viewer that re-synthesizes.
- **Overflow is clipped.** A value wider or taller than its field box is clipped to the box by the appearance's `/BBox`, whereas a synthesizing viewer wraps or scrolls it. A canvas can therefore look truncated where the same field in Acrobat is complete.

### Regions sidecar

Field geometry comes from a session's `regions()`, or from a one-shot render that asks for it (`RenderOptions::regions` in Rust, `regions=True` in Python, `{ regions: true }` in JavaScript), which fills `RenderResult.regions`. Either way it is one entry per schema-bound field, keyed on its schema field path:

```rust
pub struct RenderedRegion {
    pub field: String,            // schema field path
    pub page: usize,              // 0-based
    pub rect: [f32; 4],           // [x0, y0, x1, y1], PDF pt, bottom-left origin
    pub span: Option<[usize; 2]>, // scalar [start, end) of the covered content; None for a scalar/widget
}
```

`regions()` reads the compiled session and renders nothing, so an app fetches the geometry once and overlays it on whatever it shows. A widget with no `schema_field` has no region.
