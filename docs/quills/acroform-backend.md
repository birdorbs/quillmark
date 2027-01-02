---
title: "Fill a PDF form"
description: "Fill a PDF form you already have: ship the form's pages and a Form.yaml that places each field, and Quillmark fills them from the document."
---

A PDF form quill fills in a PDF form you already have. It has no plate and compiles no Typst. Its backend is named `acroform`.

`adopt` writes the whole quill from a fillable or XFA PDF. It works out the box positions and removes the form's own fields:

```sh
npx quillmark adopt form.pdf -o my_form
```

The field names come from the PDF, so rename the unclear ones: the field's key in `Quill.yaml`, and the `schema_field` that names it in `Form.yaml`. [Claude Code](claude-code.md#from-a-pdf-form) can adopt the form and name the fields with you.

## The files a quill ships

```
my_form/
├── Quill.yaml
├── form.pdf     # the form's pages, with its fillable fields removed
└── Form.yaml    # where each field goes and which document field fills it
```

- **`form.pdf`** is the background: the pages, rules, boxes and labels. Quillmark refuses a background that still has form fields.
- **`Form.yaml`** places each field (`page`, `rect`) and names the document field that fills it (`schema_field`). The field's kind, options and tooltip come from the quill's schema.

Quillmark writes the fields fresh from `Form.yaml` over the background, and every field uses one style: a standard font in auto-sized black text.

If you prepare `form.pdf` with another tool and Quillmark refuses its cross-reference streams, `qpdf --object-streams=disable in.pdf form.pdf` rewrites it.

## `Quill.yaml`

The quill declares `backend: acroform`. A PDF form is filled a box at a time, so the quill declares only what a box can hold: its fields sit under `document`, with no card kinds, no `title:`, no `body:` and no `bibliography:`, and none is `richtext`, `datetime`, `image` or an array of anything but one-line `text` or objects. Anything else fails the load, which names every field at fault. Fields are otherwise declared as for any quill ([Quill.yaml reference](quill-yaml-reference.md)):

```yaml
quill:
  name: sample_form
  version: "0.1.0"
  backend: acroform
  description: "A new hire form."

schema:
  document:
    fields:
      full_name:
        type: text
        description: Full legal name of the new hire.
      agree:
        type: boolean
        description: Whether the new hire has read the handbook.
```

## `Form.yaml`

`Form.yaml` holds two lists. **`fields`** are bound: each names a `schema_field` and takes its widget kind from the schema. **`widgets`** are unbound: no document field fills them, a signer does, so each declares its own `type`.

```yaml
schema: quillmark/form@0.3.0

fields:
  - name: FullName
    schema_field: full_name
    page: 0
    rect: { x: 180, y: 100, w: 340, h: 20 }

  - name: Agree
    schema_field: agree
    page: 0
    rect: { x: 180, y: 240, w: 14, h: 14 }

widgets:
  - name: Signature
    type: signature
    page: 0
    rect: { x: 180, y: 330, w: 340, h: 40 }
```

:::caution[Quote text holding ` #` or `: `]
An unquoted ` #` starts a comment, so `tooltip: Box 14b #2` reads as `Box 14b` with no error, and an unquoted `: ` fails the load. Quote such a value: `tooltip: "Box 14b #2"`.
:::

### Bound field keys (`fields`)

| Key | Meaning |
|---|---|
| `name` | Required. The field's name in the PDF, unique across both lists. Entries naming the same `schema_field` become one field shown in several boxes, so editing one box in a viewer changes them all. |
| `schema_field` | Required. The document field that fills this box: a field name, with an optional array index or nested key, such as `full_name`, `comments.0` or `address.street`. |
| `page` | Required. 0-based page of `form.pdf`. |
| `rect` | Required. `{x, y, w, h}` in PDF points (1/72 inch) from the top-left corner of the page as a viewer shows it. |
| `tooltip` | Optional. Defaults to the schema field's `description`. |
| `option` | Optional. One value of an `enum` field: the box becomes a radio button, checked when the field holds that value. Bind one box per value to lay out a printed group, and a viewer keeps the group exclusive. An enum with `variants:` binds as `classification.value`. A quill using `option` declares `requires: ">=0.127"`. |

### Unbound widget keys (`widgets`)

| Key | Meaning |
|---|---|
| `name` | Required. Unique across both lists. |
| `type` | Required. `text`, `checkbox`, `choice` or `signature`. |
| `page`, `rect` | Required. As for a bound field. |
| `tooltip` | Optional. |
| `multiline` | Text only. `true` for a multi-line box. |
| `options` | Choice only. The dropdown options, as strings. |

A `signature` widget is an empty signature field, which a viewer that supports signing offers as a place to sign. Quillmark signs nothing: sign the output with Acrobat, pyHanko or another tool.

## Which widget a field becomes

A bound field's widget comes from its schema field, and its value from the document, with defaults filled.

| Schema field | Widget | Filled |
|---|---|---|
| `enum` | dropdown of its values | selected when the value matches an option exactly, else blank |
| `enum`, with `option` set | radio button for that value | checked when the field holds that value |
| `boolean` | checkbox | checked when `true` |
| a `matrix` member | checkbox | checked when the document holds the member |
| `text`, `number`, `integer`, `date` | text box | the value as text |
| array of one-line `text` | text box | one element per line |
| `object`, `matrix`, array of objects | none: bind the fields inside it | |

- A matrix member binds at its own address (`qualifications.forklift`), and its columns bind as text boxes beside it (`qualifications.forklift.detail`). An open matrix fails to load, since a PDF form has no box for an item a document adds.
- A text box is multi-line when the schema field's `shape` is `lines`, when it binds an array, or when its value holds a line break.
- A `max:` on a `text` field caps what a person can type in a viewer.
- An unanswered `integer` renders `0`. A number box that should rest empty until answered declares its type optional, `integer?` or `number?`.
- A schema field no box binds shows in the form editor and prints nowhere on the form, so `npx quillmark check` warns `acroform::field_without_box`. Leave the warning for a field an app fills and the page never shows.

The output has only the pages `form.pdf` has. Quillmark adds no continuation page.

## Output

A PDF form quill renders PDF, always as a fillable form and always whole, and PNG, one picture per page of the filled form. A PNG render takes a page selection and a `ppi`, as a Typst quill does. SVG and Word are refused. A live preview draws the filled form.

A long value shrinks to fit its box, and warns when it would print below 6 pt. Most PDF viewers show each value as Quillmark drew it, until someone edits the box. The viewer then draws that box itself, at a size of its own and in its own fonts, so a letter such as "ễ" can drop out of a box edited in Chrome. Preview on a Mac always draws the boxes itself. A one-line value that nearly fills its box keeps a fixed size so that Preview shows all of it, and a longer value typed there in a viewer is cut off rather than shrunk.

Latin, Greek and Cyrillic letters all print, Vietnamese and Polish names included. Any other character, such as CJK or emoji, prints as `?`, with a warning.
