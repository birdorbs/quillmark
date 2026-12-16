---
title: "Editor Regions"
description: "Keep each mark on a rendered page linked to the field that printed it, so a click in a live preview opens that field: qm.ink and qm.region."
---

In a live preview, a click on the page opens the field that printed it. This page shows how a plate keeps that link. A quill rendered only to files can skip it: nothing here changes the output.

A click finds a field through one of three things the plate writes:

- **Generated ink**: a `text` or `richtext` field, and any field printed through [`qm.ink`](#print-with-ink).
- **A claim**: [`qm.region`](#tying-composed-content-to-a-field) around content the plate composes.
- **A widget**: a [form field](typst-backend.md#binding-to-a-schema-field) bound with `field:`.

The rule: **compute with `qm.data.x`, print with `qm.ink(..)`, claim composed ink with `qm.region(..)`.**

## Print with `ink`

`qm.ink(dict, key)` prints the field at `key` of `dict`: `qm.data`, a card, a typed dictionary or table row, or a [`roster`](typst-backend.md#matrices) row's `value`. `key` is one or more address steps: `"owner"`, `"address.city"`, `"tags.0"`.

```typst
#let action(item) = [#qm.ink(item, "owner"), due #qm.ink(item, "due", "[month]/[day]")]

#for item in qm.data.actions.filter(a => a.status == "open") {
  action(item)
}
```

The ink keeps its field however far it travels: through a function, a loop, a `filter` or `sort`, a package.

| Address holds | `qm.ink(x, "<key>")` |
|---|---|
| `enum`, `integer`, `number`, `boolean` | content printing what `#x.<key>` prints |
| `text`, `richtext` | the content `x.<key>` already is |
| `date`, `datetime` | its default display (`2026-03-04`); for a pattern, `qm.ink(x, "<key>", ..)` |
| an array of those | an array of their ink; one element by its own address, `"tags.0"` |
| a blank value | `none` |
| a typed dictionary, a table, a matrix | `none`: address a value inside, `qm.ink(x, "address.city")` |

An address the schema does not have fails the render, and so does a pattern on an address that is not a date.

Styling that wraps ink keeps the link: `upper`, `text(..)`, `strong`, `align`, a `box`. Computing from the value breaks it (`calc.round`, `.slice(..)`, `+` with a string); [claim](#tying-composed-content-to-a-field) that result instead.

`qm.data`, every card and every typed dictionary carry `$path`, their address prefix. A plate that loops over a typed dictionary's keys, compares one whole, or spreads it into a call (`f(..row)`) skips `$`-prefixed keys.

## Dates: print through `qm.ink`

`qm.ink(x, "<date>", ..args)` prints the date with the same patterns as `datetime.display`, and the printed date stays click-to-edit. It gives `none` for a blank date. Use `qm.data.<field>`, the `datetime`, for comparison, arithmetic and packages; a date printed from it with `.display(..)` is not clickable.

## What carries no region

A value the plate prints itself is not linked to any field, however the read is spelled: `#qm.data.count`, `#str(qm.data.count)`, `#qm.data.issued.display(..)`, `#qm.str(qm.data.subject)`, a cell in a computed table. It renders correctly, so nothing warns. Print it through [`qm.ink`](#print-with-ink), or claim it with [`qm.region`](#tying-composed-content-to-a-field). `npx quillmark check --regions ./my-quill doc.md` lists every filled field no click reaches.

## Tying composed content to a field

`qm.region(field, body)` links content the plate composes, such as a banner, a package's address block or a computed number, to a field:

```typst
#let banner(level) = box(stroke: 1pt, inset: 6pt)[#upper(level)]

#qm.region("classification")[#banner(qm.data.classification)]

#for row in qm.data.expenses {
  qm.region(row.at("$path") + "amount")[#calc.round(row.amount, digits: 2)]
}
```

A click on the banner now opens `classification`. The call changes nothing about layout or output.

| Parameter | Meaning |
|---|---|
| `field` | Required, positional string. A schema address: a field name, an array element like `"refs.2"`, or a card path built from the card's `$path` |
| `body` | Required, positional content. Returned unchanged; its ink is claimed |

An unknown address fails the render.

### What it claims

A claim takes only ink no field already owns:

```typst
#qm.region("recipient")[
  #line(length: 2in)                       // claimed for `recipient`
  #qm.data.body                            // a richtext field: stays `body`
  Prepared by #qm.ink(qm.data, "author")   // stays `author`
]
```

- A claim placed in a header or footer takes that ink. A claim crossing a page break leaves the header, footer and background it crosses alone, but takes that page's `foreground`; wrap a watermark there in `pdf.artifact`.
- A footnote or float is never claimed from outside. Put the `qm.region` inside it: `#footnote[#qm.region("citation")[...]]`. Likewise wrap the content of a `#place`, not the `place` call.
- Emit the call's result whole. A claim split apart, say through `.children`, is dropped with a warning.

Each call claims on its own, so a claim per card gives one region per card. A card's `$path` ends in a separator, so appending a field name or `$body` spells that card's address:

```typst
#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind", default: none) == "note" {
    qm.region(card.at("$path") + "$body", render-card(card))
  }
}
```

Only a card kind with a `body:` has a `$body` address. A card's own fields need no claim: print them with `qm.ink(card, ..)`.

## The address an app reads

A plate spells an address in plate space; `session.regions()`, `session.fieldAt(..)`, `Diagnostic.path` and `quillmark check --regions` report it as a document path. Plate space counts cards by kind, a document path by position in the document. With cards `note`, `annotation`, `note` in that order:

| Plate space (`qm.region`, `qm.ink`) | Document path |
|---|---|
| `classification` | `main.classification` |
| `refs.0.org` | `main.refs[0].org` |
| `$body` | `main.body` |
| `$cards.note.0.topic` | `cards.note[0].topic` |
| `$cards.note.1.topic` | `cards.note[2].topic` |
| `$cards.annotation.0.text` | `cards.annotation[1].text` |
| `$cards.note.1.$body` | `cards.note[2].body` |

`cards.note[2]` is the document's third card; `$cards.note.1` is its second `note`. Key an editor's click map on the document path, never on the plate's spelling.
