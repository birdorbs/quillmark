---
title: "Writing a Document"
description: "Write a Quillmark document by hand: YAML fields and cards between ~~~ lines, a Markdown body, and the syntax for tables, math, figures, footnotes and citations."
---

A Quillmark document is a text file: YAML fields between two `~~~` lines, then a Markdown body. It names a quill, a document template, which decides what fields there are and how the page looks. This one names a quill for project reports and holds one card, a part the document can repeat:

```
~~~
$quill: status_report
project: Harbor Migration
issued: 2026-01-15
state: at_risk
~~~

The cutover rehearsal slipped a week. **Production holds its date** if the data owners sign off by Friday.

~~~
$kind: milestone
title: Cutover rehearsal
due: 2026-02-02
~~~

Sign-off pending from the data owners.
```

Four mistakes account for most broken documents:

- **Fences are `~~~`**, alone on a line with no indent. `---` front matter does not work.
- **The `$` is part of the key**: `$quill`, `$kind`.
- **A newline prints as a line break.** Write each paragraph on one line.
- **Code in the body goes between backtick fences**, because `~~~` opens a card.

`npx quillmark check report.md` reports each problem with its line or field. The full grammar and its limits are in the [Markdown specification](https://github.com/birdorbs/quillmark/blob/main/prose/references/markdown-spec.md).

:::caution[Prettier breaks cards]
Prettier rewrites a `~~~` fence as a backtick fence, which does not open a card. In a project that runs Prettier, add each directory holding quills or documents to `.prettierignore`.
:::

## Fields and cards

The first block holds the document's own fields. Each later block starts a card, whose Markdown runs from its closing `~~~` to the next block. Leave a blank line above each opening `~~~`, except on the first line of the file.

The quill declares the fields and the card kinds. A field you leave out prints its default or a blank. A field or kind the quill does not declare draws a warning, and an undeclared field does not print.

### `$` keys

| Key | Holds |
|---|---|
| `$quill` | The quill, required in the first block. `status_report` takes any version, `status_report@2.1` any `2.1.x` and `status_report@2.1.0` that one ([Quill Versioning](../quills/versioning.md#how-writers-select-a-version)). An app may prefix a collection, as in `borb.status_report@2.1`. |
| `$kind` | The card's kind, required in every later block. |
| `$id` | A card's identity across edits. Leave it out of a new card, since Quillmark adds one, and keep the line a card already has. |
| `$seed` | Starting values for new cards, by kind, in the first block only ([Card-level `seed`](../quills/quill-yaml-reference.md#card-level-seed)). |
| `$ext` | A mapping of data for your own tools. It never prints. |

### Field values

Values are YAML:

```yaml
title: Quarterly review            # a comment is kept
subject: "Re: budget"              # quote a value holding ": " or " #"
zip: "02134"                       # quote digits that are text, and true, false, null and ~
count: 42
published: true
summary: |
  A value of
  several lines.
tags: [budget, draft]
author:
  name: Jane Doe
  email: jane@example.com
```

YAML reads an unquoted value by its shape, so `zip: 02134` prints `2134` and `version: 1.10` prints `1.1`, with no warning. A space and `#` start a comment, so `task: Approve item #12` loses its end.

A `text` field prints its value as typed. A `richtext` field holds the same Markdown as the body, within the [shape](../quills/quill-yaml-reference.md#the-shape-of-a-text-field) its quill declares.

## The Markdown body

A body is [CommonMark](https://spec.commonmark.org/0.31.2/) with these additions:

| Feature | Syntax |
|---|---|
| Strikethrough | `~~text~~` |
| Underline, superscript, subscript | `<u>text</u>`, `x<sup>2</sup>`, `H<sub>2</sub>O` |
| Line break | A newline, or `<br>` in a table cell |
| Task list | `- [ ] open`, `- [x] done` |
| [Footnote](#footnotes) | `text[^1]` and `[^1]: note` |
| [Math](#math) | `$x^2$`, `$$\frac{a}{b}$$` |
| [Figure](#figures) | `: Caption {#fig:x}` under an image, table or code block |
| [Reference, citation](#references-and-citations) | `@fig:x`, `[@key, p. 7]` |
| [Table](#tables) | Pipe tables, and `<table>` for widths and merged cells |
| [Font](#font-family) | `<qm-span family="Carlito">text</qm-span>` |

Figures, references, citations, superscript, subscript, and math in a table cell, a footnote or a one-line field need engine 0.154 or later.

An image's address is a file name such as `images/logo.png`, never a web address. The command line reads it from the document's folder, and an app supplies it as an attachment ([Writer-supplied images](../quills/typst-backend.md#writer-supplied-images)). Give every image alt text: `![The logo](images/logo.png)`.

A construct the quill's backend cannot draw is left out with a warning.

## Footnotes

```markdown
The figure comes from the 2024 survey.[^src]

[^src]: Office of Budget, *Annual Survey*, 2024.
```

The definition goes anywhere in the same body. A note is one run of inline text, numbered by its place in the document. A reference inside a table cell or another note is dropped.

## Math

`$…$` sets an equation inside a line, and `$$…$$` one on its own line, both in TeX:

```markdown
The area is $\pi r^2$, and

$$\sum_{i=1}^{n} i = \frac{n(n+1)}{2}$$
```

No space may follow the opening `$` or precede the closing one, so `$5 and $10` stays text. Write `\$` where a dollar sign could be misread, as in `\$5 or US\$ 7`. In a pipe table, write each `|` inside an equation as `\|`.

The Typst backend draws the usual LaTeX math: scripts, fractions, roots, Greek letters, relations, large operators, accents, font commands, sized delimiters and spacing. It also draws the matrix, `cases`, `aligned`, `gathered`, `multlined` and `array` environments, labelled arrows such as `\xrightarrow[below]{above}`, and `\substack`, `\tag`, `\boxed`, `\cancel`, `\text` and `\operatorname`. Any other command prints as its own name, with a warning.

## Figures

A paragraph starting `: ` under an image, a table or a code block captions it, with a blank line between them. The quill numbers the figure and places the caption.

```markdown
![A yellow disc](sun.png){width=60%}

: The Sun at noon. {#fig:sun}

As @fig:sun shows, it is round.
```

`{width=60%}` right after an image sets its width as a share of the space it sits in. The braces that end a caption take:

| Part | Meaning |
|---|---|
| `#fig:sun` | The label a reference names. `: {#fig:sun}` alone numbers a figure with no caption. |
| `.algorithm` | The kind: `figure`, `table`, `listing` or a word of your own, each numbered apart. Without it, the block decides. |
| `placement=top` | Floats to the `top` or `bottom` of a page, or to the nearer with `auto`. Leave it off a table longer than a page: a floated figure does not continue on the next page, and the rows that do not fit are lost with no warning. |
| `span=page` | Spans every column of a multi-column quill. |

To make one figure of several blocks, put them between `<qm-figure>` tags, each tag on its own line:

```markdown
<qm-figure columns="2">

![The Sun low in the east](dawn.png)

: Dawn. {#fig:dawn}

![The Sun low in the west](dusk.png)

: Dusk. {#fig:dusk}

</qm-figure>

: The Sun twice. {#fig:sky}
```

`columns`, 2 to 12, sets the blocks side by side; without it they stack. Each captioned block inside is a lettered part, so `@fig:dawn` prints as Figure 1(a).

## References and citations

A label in braces ends a heading, a display equation or a caption, after a space:

```markdown
## Methods {#sec:methods}

$$E = mc^2$$ {#eq:energy}

By @eq:energy in @sec:methods, mass is energy [@einstein1905, p. 640].
```

A label is ASCII letters and digits, with single `:`, `-`, `_` or `.` between them. `{.unnumbered}` in the same place takes the number off a heading or an equation.

| Write | For |
|---|---|
| `@fig:sun` | A label starting `sec:`, `fig:`, `tbl:`, `tab:`, `eq:`, `lst:` or `alg:` |
| `[@key]` | Any other label, or an entry of the quill's [bibliography field](../quills/quill-yaml-reference.md#bibliography) |
| `[@key, p. 7]`, `[see @key]` | A page or other words around it |
| `[@a; @b, ch. 2]` | Several at once |
| `@{key}`, `@{key} [p. 7]` | An author in the sentence: Smith (2020), Smith (2020, p. 7) |
| `[-@fig:sun]` | The number alone: `1` for `Figure 1` |

The quill decides how each prints. A key that names nothing prints as typed, with a warning, so an unfinished paper still renders. Handles such as `@nibs` and addresses such as `a@b.org` stay text.

## Tables

A pipe table holds one header row and each column's alignment. For widths, merged cells or placement, write HTML:

```markdown
<table widths="1 2 2" aligns="left left right" align="center">
<thead>
<tr><th colspan="3">FLIGHT X PERSONNEL</th></tr>
<tr><th>Date</th><th colspan="2">POC</th></tr>
</thead>
<tbody>
<tr><td rowspan="2" valign="middle">12 Nov</td><td>SSgt Doe</td><td>555-0101</td></tr>
<tr><td>SrA Roe</td><td>555-0102</td></tr>
</tbody>
</table>
```

| Attribute | On | Value | Without it |
|---|---|---|---|
| `widths` | `<table>` | One relative weight per column, a whole number, or `auto` to fit the content | Every column fits its content |
| `aligns` | `<table>` | One of `none`, `left`, `center`, `right` per column | `none` |
| `align` | `<table>` | Where the table sits: `left`, `center`, `right` | The quill's placement |
| `colspan`, `rowspan` | `<td>`, `<th>` | How many columns or rows the cell spans | 1 |
| `align` | `<td>`, `<th>` | `left`, `center`, `right` | The column's alignment |
| `valign` | `<td>`, `<th>` | `top`, `middle`, `bottom` | The quill's alignment |

- A cell holds one line of inline Markdown: `<td>**Total**</td>` is bold, and `<br>` breaks the line.
- Leave out a cell that a span covers. In the example, the second body row holds two cells because `12 Nov` covers its first.
- A blank line inside a table ends it, so keep its lines together.
- `style`, `class`, `border` and `scope` are ignored without a warning.

## Font family

A `qm-span` pair inside a line sets the font of the text it wraps:

```markdown
The <qm-span family="Carlito">phrase with **bold** in it</qm-span> stands out.
```

A family the app does not have keeps the surrounding font, with a warning. A pair works inside one paragraph, heading or cell, and not around blocks.

## Where it differs from CommonMark

**A newline is a line break.** An address or a signature block prints as written, and Markdown wrapped at a fixed width prints ragged:

```markdown
1st Lt Jane Doe
Flight Commander

A second paragraph.
```

In a heading, a table cell, a footnote or a one-line field, a newline is a space.

**A `~~~` with no indent and a blank line above it opens a card**, whatever follows it: `~~~python` is a card, not Python code.

**HTML tags drop, with a warning.** The exceptions are the tags on this page. Text inside a dropped inline tag stays. A line that starts with a block tag such as `<div>`, `<center>` or `<details>` takes everything to the next blank line with it, Markdown included, so leave a blank line after the tag:

```markdown
<div align="center">

| The blank lines keep this table: | the div's tags drop |
|---|---|

</div>
```

## What a body cannot hold

A body has no theorem or proof environments, no drawings such as TikZ or SVG, and no list of figures. A document that needs them stays a Typst project ([When to wrap](../quills/wrapping-typst-templates.md#when-to-wrap-and-when-not-to)).
