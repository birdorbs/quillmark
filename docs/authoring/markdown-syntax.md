---
title: "Markdown Syntax"
description: "Quillmark Markdown is CommonMark with a few GitHub Flavored Markdown extensions and three deviations. Learn what to write in a Quillmark document."
---

Write a document's body in [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/) Markdown. This page covers only what Quillmark adds, a few [GitHub Flavored Markdown](https://github.github.com/gfm/) extensions, and its three deviations: [raw HTML](#raw-html-is-not-rendered-except-u-and-br), [a newline](#a-newline-is-a-line-break) and [`~~~` fences](#a-column-zero--always-opens-a-card-yaml-block). The newline matters first: inside a paragraph it is a line break, not a space, so Markdown hard-wrapped at a fixed width prints ragged. Write each paragraph on one line.

The body is the text after each [card-yaml block](card-yaml.md), including each [card's](card-yaml.md#card-blocks). An image's `src` is the key of an attachment the app supplies, not a file path or a web address ([Writer-supplied images](../quills/typst-backend.md#writer-supplied-images)). The formal grammar and limits are in the [Markdown specification](https://github.com/birdorbs/quillmark/blob/main/prose/references/markdown-spec.md).

## GFM extensions

| Feature | Syntax | Notes |
|---|---|---|
| Strikethrough | `~~text~~` | As in GFM. |
| Pipe tables | `\| col \| col \|` with an alignment row | `:---`, `:---:`, `---:` align a column. |
| HTML tables | `<table>`, `<tr>`, `<th>`, `<td>` | Widths, placement, alignment and merged cells. See [Tables](#tables). |
| Underline | `<u>text</u>` | See [Raw HTML](#raw-html-is-not-rendered-except-u-and-br). |
| Task lists | `- [ ] open`, `- [x] done` | A checkbox, ticked for `[x]`. |
| Footnotes | `text[^1]` and `[^1]: note` | See [Footnotes](#footnotes). |
| Math | `$x^2$`, `$$\frac{a}{b}$$` | TeX. See [Math](#math). |

No other GFM feature is enabled, including extended autolinks.

## Footnotes

Put a reference `[^label]` in the text and a definition `[^label]: note` anywhere in the body. The note prints at the foot of the page, numbered by its place in the document, not by its label. Labels ignore case.

```markdown
The figure comes from the 2024 survey.[^src]

[^src]: Office of Budget, *Annual Survey*, 2024.
```

A note is inline text: a paragraph, list or quote inside a definition becomes a line of the note. A reference in a table cell, an image's alt text or another note drops, as do an unreferenced definition and a second definition of a label. A reference with no definition stays as written.

## Math

`$…$` sets an equation inside a line, and `$$…$$` one on its own line, both in TeX:

```markdown
The area is $\pi r^2$, and

$$\sum_{i=1}^{n} i = \frac{n(n+1)}{2}$$
```

No space may follow the opening `$` or precede the closing one, and braces inside must balance, so `$5 and $10` stays text. Two dollar amounts, a digit after each `$`, stay text too, as in `$20k-$30k`. Write `\$` for a literal dollar sign anywhere else, as in `\$5 or US\$ 7`. `%` comments out the rest of a line, as in TeX. Headings, table cells and footnotes hold equations too; in a pipe table, write each `|` inside one as `\|`. An equation in an image's alt text stays as its source text.

The Typst backend draws:

| Kind | TeX |
|---|---|
| Scripts and primes | `x^2`, `x_i`, `x_i^2`, `f'`, `{}^{14}C` |
| Fractions, binomials, roots | `\frac`, `\dfrac`, `\tfrac`, `\cfrac`, `\nicefrac`, `\sfrac`, `\over`, `\binom`, `\choose`, `\sqrt{x}`, `\sqrt[n]{x}` |
| Greek | `\alpha` … `\omega`, `\Gamma` … `\Omega`, the `\var` forms |
| Operators and relations | `\pm`, `\times`, `\cdot`, `\leq`, `\neq`, `\approx`, `\equiv`, `\in`, `\subseteq`, `\to`, `\Rightarrow`, `\iff`, … and `\not` before a relation |
| Labelled arrows | `\xrightarrow[below]{above}`, `\xleftarrow`, `\xleftrightarrow`, `\xRightarrow`, `\xLeftarrow`, `\xLeftrightarrow`, `\xmapsto`, `\xhookrightarrow`, `\xhookleftarrow`, `\xlongequal` |
| Large operators | `\sum`, `\prod`, `\int`, `\iint`, `\oint`, `\bigcup`, `\bigcap`, …, with `\limits` and `\nolimits` |
| Function names | `\sin`, `\cos`, `\log`, `\exp`, `\lim`, `\max`, `\min`, `\det`, … `\operatorname{name}`, and `\operatorname*{name}`, whose limits sit under it |
| Accents | `\hat`, `\bar`, `\vec`, `\dot`, `\ddot`, `\tilde`, `\check`, `\breve`, `\overline`, `\underline`, `\overbrace`, `\underbrace` |
| Fonts | `\mathbf`, `\boldsymbol`, `\mathrm`, `\mathit`, `\mathbb`, `\mathcal`, `\mathscr`, `\mathfrak`, `\mathsf`, `\mathtt`, `\mathbbm`, `\mathds`, and `\rm`, `\bf`, `\it`, `\sf`, `\tt`, `\cal` for the rest of a group |
| Text | `\text{…}`, `\textbf`, `\textit`, `\mbox` |
| Delimiters | `\left( … \right)`, `\middle\|`, `\big(` and its sizes, `\langle`, `\lfloor`, `\lceil`, `\{`, `\\|` |
| Spacing | `\,`, `\:`, `\;`, `\!`, `\quad`, `\qquad`, `~`, `\hspace{1em}`, `\mspace{18mu}`, `\phantom`, `\hphantom`, `\vphantom`, `\smash` |
| Boxes and strikes | `\boxed`, `\fbox`, `\cancel`, `\bcancel`, `\xcancel` |
| Stacks and tags | `\substack{a \\ b}`, `\tag{1}`, `\tag*{1}` |
| Environments | `matrix`, `pmatrix`, `bmatrix`, `Bmatrix`, `vmatrix`, `Vmatrix`, `cases`, `dcases`, `rcases`, `drcases`, `aligned`, `alignat`, `gathered`, `multlined`, `equation`, `IEEEeqnarray`, `array` |
| Other | `\dots`, `\cdots`, `\infty`, `\partial`, `\nabla`, `\forall`, `\exists`, `\emptyset`, `\pmod`, `\bmod`, `\displaystyle` |

`\label`, `\nonumber`, `\notag` and `\color` draw nothing, and `\textcolor` and `\colorbox` draw their content alone, each with a warning. Any other command prints as its own name, with a warning.

## Tables

Quillmark reads GFM pipe tables and HTML tables. A pipe table holds one header row, its cells and each column's alignment. Write anything more in HTML:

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

On `<table>`:

| Attribute | Value | Without it |
|---|---|---|
| `widths` | One weight per column: a positive whole number, or `auto` to fit the column to its content. Weights are relative, so `2 1` makes the first column twice as wide as the second. | Every column fits its content. |
| `aligns` | One text alignment per column: `none`, `left`, `center` or `right`, as a pipe table's delimiter row sets it. | Every column `none`. |
| `align` | Where the table sits: `left`, `center` or `right`. | The quill's placement. |

On `<td>` and `<th>`:

| Attribute | Value | Without it |
|---|---|---|
| `colspan` | The columns the cell spans, a whole number. | One column. |
| `rowspan` | The rows the cell spans, a whole number. | One row. |
| `align` | `left`, `center` or `right`. | The column's alignment. |
| `valign` | `top`, `middle` or `bottom`. | The quill's vertical alignment. |

- The rows in `<thead>` are header rows, and a header cell can span rows within them. Without `<thead>`, the table's opening rows of `<th>` cells are its header; with none, it has no header row.
- Leave out a cell that a span covers, as in HTML. In the example, the second body row holds two cells because `12 Nov` covers its first slot.
- A cell holds one line of inline Markdown: `<td>**Total**</td>` is bold, `<br>` breaks the line, and `<br><br>` or a `<p>` reads as one line break. Reference links work. A cell also reads `<b>`, `<strong>`, `<i>`, `<em>`, `<s>`, `<del>`, `<code>` and `<a href="…">`; one with another attribute, or left unclosed, drops. GitHub draws the grid and spans but shows a cell's Markdown as written.
- A blank line inside a table ends it, so keep its lines together. Text after `</table>` is ordinary Markdown.
- A document's tables hold at most 100 000 cells together; rows past that drop.
- `widths` or `aligns` with too few entries leaves the rest `auto` or `none`; extra entries are ignored.
- Unquoted values and missing `<tbody>`, `</td>`, `</th>` and `</tr>` tags are fine. `<tfoot>` rows read as the last body rows.
- A short row fills with empty cells. Any other tag or attribute, and text outside every cell (such as a `<caption>`), drops with a warning; `border`, `class`, `scope` and `style` drop silently.

Export writes a table as pipes when pipes can hold it, and as HTML otherwise, whichever the document used.

## `qm-*` tags

Markdown has no syntax for a font. Quillmark uses a `qm-span` tag pair, a custom HTML element that a browser or GitHub draws as just its contents. Any other `qm-` tag, such as `<qm-keep>`, drops with a warning and keeps what it wraps.

### Font family

A `qm-span` pair inside a line sets the font family of the text it wraps:

```markdown
The <qm-span family="Carlito">phrase sits in **bold <qm-span family="Arimo">sans</qm-span>**</qm-span> text.
```

| Attribute | Value | Without it |
|---|---|---|
| `family` | A font family the app's font library supplies, such as `Carlito`. Case does not matter. | The surrounding family. |

- It pairs as `<u>` does: inside a paragraph, heading, list item, table cell or footnote, across `**` or `~~`. Pairs nest, and the outer family resumes after an inner pair. On export, nested pairs come back side by side, one per run.
- A family the app lacks keeps the surrounding font, with a warning. An app lists the families a writer can pick with `engine.fontFaces(quill)`.
- Code spans, equations and footnote notes keep their own font; put a pair inside the note to set its font.
- A family applies to text, never to whole blocks: `qm-span` tags alone on lines around blocks drop with a warning, and the blocks stay.
- An attribute other than `family` drops, keeping the family. A tag with no family, or left open, drops and keeps what it wraps.

## Deviations from CommonMark

### Raw HTML is not rendered, except `<u>` and `<br>`

Quillmark recognizes raw HTML as CommonMark does, so it does not break the paragraph structure, but drops every tag except these: `<u>…</u>` underlines, `<br>` breaks a line, `<table>` makes a [table](#tables), and a `qm-span` pair sets [a font](#font-family).

```markdown
<u>This is underlined</u>, even <u>across word boundaries</u>.
<span style="color: red">The span's tags drop; its text stays.</span>
<!-- HTML comments are also dropped -->

<div align="center">

| The blank lines keep this table: | the div's tags drop |
|---|---|

</div>
```

Typst has no HTML renderer, and passing HTML through would invite injection into downstream tools.

- `<br>`, `<br/>` and `<br />`, in any case, break a line in a paragraph or a table cell: `| line one<br>line two |`. A `<br>` at a paragraph's start or right after another break adds nothing, and so does a newline right after a `<br>`. A `<br>` alone on a line opens an HTML block.
- Entities decode: `Fish &amp; chips, &#65;BC` reads `Fish & chips, ABC`.
- A line starting with a block tag such as `<div>`, `<center>` or `<details>` opens an HTML block that runs to the next blank line, and the Markdown inside it drops too. Put a blank line after the tag line to keep what follows. Embedded SVG draws nothing.
- A `<pre>`, `<script>`, `<style>` or `<textarea>` block drops whole, through the end of its closing tag's line.
- Comments drop. Text after `-->` on the same line stays.
- Each dropped tag warns, and so does a tag in a `richtext` field's value.

### A newline is a line break

CommonMark reads a newline inside a paragraph as a space. Quillmark reads it as a line break, and a blank line as a paragraph break:

```markdown
1st Lt Jane Doe
Flight Commander

A second paragraph.
```

prints two lines and then a paragraph, so an address or a signature block prints as written. Two trailing spaces or a trailing `\` still mean a line break. In a heading, a table cell or a footnote, a newline is a space.

A [`richtext` field](../quills/quill-yaml-reference.md#the-shape-of-a-text-field) follows the same rule within the shape its quill declares: a one-line field reads a newline as a space, and a field of lines reads `1.` or `-` at a line's start as text, not a list.

### A column-zero `~~~` always opens a card-yaml block

A `~~~` at column zero with a blank line above it opens a [card-yaml block](card-yaml.md), whatever follows it: `~~~python` opens a card, not Python code. Fence code with backticks:

````markdown
```python
print("hi")
```
````

A longer tilde run or a language tag does not escape. A tilde-fenced code block in a body fails to parse, and the error suggests the backtick fence. A `~~~` indented one to three spaces, or with no blank line above it, stays a code block.

## Out of scope

A body has no citations, bibliography, or labels for figures and equations to cross-reference. A paper, a thesis, or another document that needs them stays a Typst project ([Wrap a Typst Template](../quills/wrapping-typst-templates.md#when-to-wrap-and-when-not-to)); `npx quillmark adopt main.typ` then `npx quillmark render -f docx` turns that project into a Word file, as does [Typst to Word](https://quillmark.dev/typst-to-word/).

A link's or image's title (`[text](url "Title")`) drops silently. An image in a table cell or a footnote stays as its alt text. A construct the quill's backend cannot draw drops at render with a warning; see each backend's page.
