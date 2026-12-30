# Quillmark Markdown Specification

> **Status**: Authoritative specification
> **Base**: [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/)
> **Implementation**: `crates/content/src/markdown/`, and `crates/core/src/document/` for the document and its cards

Quillmark Markdown is CommonMark in which two `#` lines at the left margin name
a part of the document: its title, on the first line, and `# <kind> ::`, a card.
A YAML block under the line holds that part's fields. The text of each part is
CommonMark with three declared deviations (§6.2) and a small, stable set of
extensions (§6.1). This document is the authoritative syntax standard.

## 1. Superset Statement

Every valid CommonMark 0.31.2 document parses to the same block / inline
structure under this spec, *except* for the deviations declared in §6.2 (raw
HTML, and a newline inside a paragraph, which is a line break) and the two lines
that split a document: a `# <kind> ::` line and the fields block under it or at
the top of the file (§3). Additionally, this spec defines:

- **Structured data**: the document's title, its cards and their fields (§3).
- **Extensions**: strikethrough, pipe tables, `<u>`, `<sup>` and `<sub>`
  (§6.1), figures (§6.9), and labels and references (§6.10).
- **Tables**: a GFM pipe table, or an HTML table in a subset that spells
  layout and merged cells (§6.8).
- **The `qm-*` carrier**: inline font runs, anchors and island tokens,
  spelled as custom HTML elements (§6.4).

Any renderer that reads CommonMark shows the file as written: a title, a
heading per card, and YAML in code blocks.

## 2. The Document

A document is a **root** followed by its **cards**, each a title, fields and
text:

```
Document = Root Card*
Root     = ("# " Title)? FieldsBlock Text
Card     = "# " Kind " ::" Title? FieldsBlock? Text
```

- **Root**: the document itself. Its fields block declares the quill that
  renders the document (`$quill`), so it is never left out.
- **Card**: a composable part of the document, of a kind its quill declares.
- **Text**: the markdown below a part's fields block, to the next card's line
  or the end of the file.

### 2.1 Worked Example

```
# document :: Flight Plan 12

~~~yaml
$quill: example@0.1.0
from: Orby
to: Dwight Space
~~~

This is the document's own text.

# endorsement :: Second endorsement

~~~yaml
from: Orby
role: reviewer
~~~

I have reviewed the contents and officially endorse this flight plan.

## Conditions

Clear weather.
```

The first line titles the document card, and the block under it binds the
document to the `example` quill at version `0.1.0`. The second `#` line opens a
card of kind `endorsement`, titled "Second endorsement". `## Conditions` is a
heading in that card's text.

## 3. Titles, Cards and Fields

### 3.1 The `#` Line

**The document card's line** is `# document :: <title>`, the first line of the
file that is not blank. An untitled document leaves it out; `# document ::`
reads as no title and is not written back. In its place a file may hold a bare
level-one heading, `# <title>` or a line underlined with `=`, which reads as the
title and is written as `# document :: <title>`. A `#` with no text after it is
no title.

**A card line** is `# <kind> :: <title>`, at column zero, with one `#`:

- `<kind>` is one word, followed by `::` with whitespace, or the end of the
  line, on both sides. The title is everything after that first `::`, so
  `# note :: Dawn :: again` is titled "Dawn :: again". It is optional: `# note ::`
  opens an untitled card.
- A kind matches `[a-z_][a-z0-9_]*`. `document` is reserved for the document
  card, and `main`, its name in a stored row, for no card. A line whose word is
  no card's kind, `# Chapter :: X`, `# main ::` or a second `# document ::`, is a
  parse error rather than a heading, on the first line of the file too. Whether a kind names anything a quill declares
  is the schema's question, not the parser's.
- `\::` keeps a heading a heading, and a bare title a title: a file that opens
  with `# Rust \:: paths` is titled "Rust :: paths".
- No blank line is needed above it. A `#` line ends a paragraph, a list and a
  quote, as in CommonMark. Inside a fenced code block it is code, and inside an
  HTML block or comment (CommonMark §4.6) it is HTML, which drops with a
  `parse::card_in_html` warning. A line of `qm-*` tags opens no such block, since
  its contents are markdown (§6.2).

A title is one line of formatted text: marks, inline equations and references
read as they do in a heading, and nothing on the line opens another block, so
`# 1. Scope` is titled "1. Scope". A label ending a card's line (§6.10),
`# note :: Dawn {#sec:dawn}`, is the card's and no part of its title, and may
stand with no title, `# note :: {#sec:dawn}`. A label on the document card's
line, or `.unnumbered` on either, is left out with a `parse::card_line_label`
warning. An image there
is its alt text, and a displayed equation its source, with a
`parse::dropped_construct` warning.

Any other `#` heading stays in the text, with a warning where it was likely
meant for one of these lines:

| Written | Warning |
|---|---|
| A `#` heading with a `::` whose words are no kind: `# two words :: X` | `parse::stray_heading` |
| A card line indented, inside a list or quote, underlined, or with more than one `#`: `## finding :: X` | `parse::card_line_too_deep` |

A heading's level is its number of `#`, one to six, in every text. A `#` line
that is neither the title nor a card line is a level-one heading of the text it
stands in, a card's included, and ends no card. A `richtext` field and a
markdown imported on its own hold no title or card lines, so a `#` there is
always a heading. Export writes a heading with as many `#` as its level.

### 3.2 The Fields Block

A part's fields are a YAML mapping in a fenced code block. The block is the
first line below the part's `#` line that is not blank, or the first of the
file where the document has no title.

- **Opener.** `~~~yaml`, at column zero. A bare `~~~`, a backtick fence with
  the info string `yaml`, and `yml` for `yaml` are accepted, and re-emit as
  `~~~yaml`. The info string's case is ignored. A fence with any other is code
  in the text.
- **Closer.** A run of the opener's character at column zero, at least as long
  as the opener, with nothing after it. An indented fence is payload: YAML
  requires a block scalar's content to be indented past its key, so a code
  sample inside a `|` value never ends the block. This tightens CommonMark,
  which lets a closing fence be indented one to three spaces; the canonical
  form (§9) uses a fence longer than any in the payload, which closes in one
  place under both readings.
- **Line endings.** `\n` and `\r\n` are equally accepted.
- **None.** A card with no fields needs no block. The root always has one, for
  its `$quill`.

A `~~~yaml` block at column zero anywhere else is code, with a
`parse::unattached_block` warning, since a card's `#` line was likely left out.
So is a bare `~~~` block, which warns where it holds a YAML mapping. A backtick
fence there is an ordinary code sample. The same warning names what stands first
under a card line and was likely meant for its fields: a `~~~` fence that is
indented or has another info string, a `~~~yaml` block whose closer is indented,
and a YAML mapping between two `---` lines.

**`$kind` in a block is a parse error** (`parse::kind_in_block`), in a fields
block, quoted or not, and as a line of any column-zero `~~~` block. A card once opened with a `~~~` block
that declared its `$kind`, and reading such a file as text would lose its
cards. The error shows the `#` line to write. Show such a file as a sample in
a backtick fence.

### 3.2.1 `---` Is CommonMark's

A `---` line is a thematic break or a setext-heading underline throughout. A
document opening with `---` front matter has no fields block and fails with
`parse::missing_quill` (§10), whose message names the fence to write instead.

### 3.3 System Metadata (`$`)

A block's YAML payload may contain **`$`-prefixed reserved keys** that carry
system metadata. The set is **closed**: only `$quill`, `$id`, `$ext`, `$seed`
and `$bibliography` are accepted, and any other `$`-prefixed key is a parse error. `$kind`
and `$title` name what the `#` line writes, and their errors say so. These keys
are read by the same YAML parser that handles the rest of the payload and are
then taken out of the field set (§3.4).

In the typed model, the `$` entries are typed variants of the payload-item list
(`PayloadItem::Quill`, `PayloadItem::Id`, and `PayloadItem::Meta` keyed by
`MetaKey::Ext` / `MetaKey::Seed`), interleaved in source order with user fields
and YAML comments, and read through `card.quill()`, `card.id()`, `card.ext()`
and `card.seed()`. The bibliography is the document's own, read through
`document.bibliography()`. The kind and the title are the card's own, read through
`card.kind()` and `card.title()`; the root's kind is `document`, by position.

- **`$quill: <name>@<version>`**: binds the document to a quill (see §3.5
  for the version-selector forms). The root must declare it; no card may.
- **`$id: <card-id>`**: names a card across writes. A card id is 1
  to 64 of `[A-Za-z0-9_-]`, opening with a letter or digit, and unique in the
  document. The root may not declare it: the root is `document`. A value
  that is not a string is read as its JSON text, so `$id: 7` is the id `7` and `$id: 0x1F` the id `31`:
  quote an id YAML reads as a number. A null `$id` (`$id:`, `~`) is no `$id`. A card that omits `$id` is
  minted one: `c` and five base32 letters, the first of a fixed sequence that
  no card holds, so equal markdown parses to equal ids. A card spelling an id
  outside the grammar, or one an earlier card holds, is minted one in its place,
  with a `parse::card_id_reminted` warning at the card. Like `$ext` it never
  appears in the plate JSON.
- **`$ext: <mapping>`**: an opaque, optional **mapping** reserved for
  out-of-band extension data (UI editor state, agent annotations, …).
  Required to be a YAML mapping (object); scalars and sequences are
  rejected. Contents are carried verbatim through Markdown and storage
  DTO round-trips, and **never** appear in the plate JSON consumed by
  backends. Bespoke consumers namespace their state inside the
  map, as an editor does under `$ext.editor`.
  An empty `$ext: {}` is preserved as a distinct, explicit declaration.
- **`$seed: <mapping>`**: an optional **mapping keyed by card kind**, present on
  the **root only**; a card carrying `$seed` is a parse error, exactly like
  `$quill`. Each entry is a *sparse
  overlay*: the user fields (plus an optional reserved `$title`, a string or
  title content, and `$body` string) that a newly-added card of that kind starts with (`overlay › absent`, the body
  `overlay › empty`). The title is seeded under `$title` alone; a `title` key
  names a field. Required to be a YAML
  mapping; scalars and sequences are rejected. Like `$ext` it carries verbatim
  through Markdown and storage DTO round-trips and **never** appears in the
  plate JSON consumed by backends; unlike `$ext` the seeding layer interprets
  it. Overlays are validated advisorily by
  `Quill::validate` and never gate render. An empty `$seed: {}` is preserved.
- **`$bibliography: <BibTeX>`**: the works the document cites, on the **root
  only**; a card carrying one is a parse error. A string, carried verbatim. A
  sequence or mapping is a parse error. A null or blank one is no bibliography
  and is not written back. A backend reads its entries at render, so malformed
  BibTeX is no parse error. It reaches the plate JSON as `$bibliography` where
  the quill declares `bibliography:`.

- `$` metadata entries may appear at any position within the payload, and
  may be interleaved with data fields. The emitter preserves source order
  (see §9); newly constructed metadata that does not have a source-order
  is emitted in the canonical key order `$quill`, `$id`, `$ext`, `$seed`.
  `$bibliography` keeps no position: it is emitted last, below the fields.
- A duplicate `$key` within a single block is a parse error (a YAML mapping
  cannot carry two entries under the same key).
- An invalid `$quill` reference is a parse error.
- A `$`-prefixed key whose value type is wrong for the key (e.g. a sequence
  under `$quill`, a scalar under `$ext`) is a parse error.
- **YAML comments on `$` lines.** Inline trailing comments (`$quill: foo  #
  bound at build`) and adjacent own-line comments round-trip through the
  unified payload-item list: the same mechanism that preserves comments
  on data fields (§3.4). Both flavors survive parse → emit → parse.

### 3.4 Data Payload

User-defined fields sit in the same YAML payload as the `$` metadata keys
(§3.3); after metadata extraction, the remaining mapping entries are the
data payload.

- **`title`.** A top-level `title` is the part's title, whose place is the `#`
  line: it is read as if it stood there (§3.1), with a `parse::title_in_block`
  warning, and the `#` line's title is the one kept where both are written. A
  value no title can hold, such as a mapping or two lines, stays a field.
- **Field names.** Every field name matches `/^[A-Za-z_][A-Za-z0-9_]*$/`. The
  pattern excludes `$`, so a data field name can never collide with any
  `$`-prefixed system key. Lowercase is the canonical, recommended convention,
  but uppercase ASCII letters are accepted and preserved verbatim; case is
  significant, so `author` and `Author` are distinct fields.
- **Whitespace-only payload.** A block whose payload (after metadata
  extraction) is only whitespace yields an empty field set.
- **Booleans.** A plain scalar is a boolean only when it spells `true` or
  `false` all lowercase, capitalized or all uppercase. Any other casing, such
  as `tRue`, and YAML 1.1's `y`, `n`, `yes`, `no`, `on` and `off`, in any
  case, are strings.
- **Numbers.** A plain scalar resolves by the YAML 1.2.2 core schema: a
  decimal integer with an optional sign (`0012` is 12), an unsigned `0o`
  octal or `0x` hexadecimal, or a float (`1.50`, `.5`, `1e3`). Any other
  spelling, such as YAML 1.1's `0b11` and `1_000`, `0X1F` or `-0x1F`, is a
  string. A non-finite float (`.inf`, `.nan`, `1e999`) and an integer past
  64 bits (below -9223372036854775808 or above 18446744073709551615) fail the
  parse: no JSON number holds them.
- **No merge keys.** YAML 1.2 has no merge: `<<` is an ordinary key holding
  its value, as `"<<"` is.
- **YAML comments.** Both own-line comments (`# …` on their own line) and
  inline comments (`field: value  # note`) are supported on data fields and
  round-trip through `toMarkdown`. Comments inside nested YAML values
  (arrays, maps) are also preserved: the pre-scan reads each nested comment's
  container and slot from the YAML parser's event stream, and the emitter
  re-injects it there. The YAML's structure places a comment, whatever its
  indentation: a sequence written at its key's column, or a comment indented
  less than the block it sits in, keeps its slot.
  - Indentation decides only where the structure leaves a choice. After a
    collection's last child, a comment indented past the key holding the
    collection is inside it, and so is one at or past the first key or dash of
    a sequence item's collection; any other belongs to the collection around
    it. A comment indented under `key: []`, `key: {}` or a bare `key:` is
    inside that empty value, and so is one under a bare key whose tag reads
    as null, `key: !!null` or `key: !custom`. Under `key: !!str` or `key: !`
    the value is an empty string, and the comment follows the entry.
  - A comment inside a flow collection or on a multi-line scalar's line is the
    trailer of the entry holding the value, or follows it when one already
    trails it. A trailer on a sequence item's dash line is the item's, though
    the line holds the item's first key.
- **Tags.** A YAML tag on any node (`!include`, `!env`, a core `!!str`) is
  dropped with a `parse::unsupported_yaml_tag` warning: on a block value, a
  sequence element, a key, or a node inside a flow collection. The value is
  kept, and the tag does not round-trip. The warning carries the node's rooted
  `path` (`document.addr.street`, `document.to[0]`), or none under a `$` key, whose
  value has no document address. A core tag (`!!str 5`) takes effect as the
  value is read before it drops.

### 3.5 Version Selectors

The `$quill` value is `<name>` or `<name>@<version>`, where `<name>` is a quill
name or `<collection>.<name>`, and `<version>` is one of:

| Form | Meaning |
|---|---|
| `name@2.1.0` | exact version |
| `name@2.1` | any `2.1.x` |
| `name` | any version (`@version` omitted) |

Each version segment is ASCII digits. `name@2`, `name@latest` and `name@` fail
as `parse::invalid_quill_reference`: a lone major is no selector, and a
reference with no selector omits the `@`.

Quill and collection names match `/^[a-z][a-z0-9_]*$/`, at most 64
characters each. The selector is a pin, not a
resolver: this spec fixes the surface syntax accepted on the `$quill` line,
and matching a partial selector against a set of installed versions belongs to
a layer above Quillmark.

## 4. Splitting a File

One pass over the lines splits a file into its root and its cards.

1. The first line that is not blank is the document card's line or a bare title
   where §3.1 reads it as one. The first line below it that is not blank, or that first line itself
   where it is no title, must open the root's fields block. A document whose
   root has no closed fields block fails with `parse::missing_quill` (§10).
2. Below it, every card line (§3.1) outside a fenced code block or an HTML
   block ends the text above it and opens a card, whose fields block is the first line below it that
   is not blank, where that line opens one (§3.2).
3. Everything else is text.

Fenced code blocks are read as CommonMark reads them, containers included: a
fence inside a list item or block quote closes when its container does, without
a closing fence and without a warning. A column-zero line ends every container,
so such a block never covers a card line below it; only a code block opened at
the top level does. One that is never closed runs to the end of the file, with
a `parse::unclosed_code_block` warning. A card's fields block that is never
closed is such a code block.

The blank line above a card line belongs to neither text.

## 5. Data Model

Parsing yields the `Document` model: the root plus zero or more cards, in
document order. Each holds a kind, a title, its fields and its text. System
metadata rides on the closed set of `$`-prefixed keys (§3.3); user fields sit
flat alongside them and cannot collide, because field names exclude the `$`
sigil.

- The root's fields and a card's fields may share names freely; each part is its
  own scope.
- A title is a formatted line of content, and text is content blocks. Markdown
  is how both are written, not how they are stored.

How Quillmark serialises this model onto the wire for backends (the plate JSON)
lies outside this markdown standard.

## 6. Markdown Content

Titles and text (the root's and every card's) are rendered as CommonMark
0.31.2 with the extensions and deviations below.

### 6.1 Extensions

| Feature | Syntax | Notes |
|---|---|---|
| Strikethrough | `~~text~~` | GFM rules: word-bounded delimiter runs only. |
| Pipe tables | GFM pipe-table syntax with alignment rows | Supports `:---`, `:---:`, `---:` alignment. |
| HTML tables | `<table>`, `<thead>`, `<tbody>`, `<tr>`, `<th>`, `<td>` | A subset carrying column widths, placement, cell alignment and merged cells (§6.8). |
| Underline (HTML) | `<u>text</u>` | Allowlisted HTML (see §6.2). The only syntax for underline; handles intraword and arbitrary-range cases. |
| Task lists | `- [ ] open`, `- [x] done` | GFM rules: the marker opens a list item's first paragraph. A list item's `checked`. |
| Footnotes | `text[^1]` and a `[^1]: note` definition | GFM rules. A `footnote` island at the reference, holding the note (§6.5). |
| Superscript, subscript (HTML) | `<sup>text</sup>`, `<sub>text</sub>` | Allowlisted HTML, read as `<u>` is (§6.2). |
| Math | `$tex$` inline, `$$tex$$` display | pulldown-cmark's math rules, except that two dollar amounts are text. A `math` island holding the TeX (§6.6). |
| Figures | `: caption` under a block | A `figure` container and its `caption` block (§6.9). |
| Labels and references | `{#label}`, `[@key]`, `@fig:x`, `@{key}` | A `label` on what it ends, and a `ref` island (§6.10). |

### 6.2 Declared Deviations from CommonMark

**Raw HTML produces no output of its own, except an inline `<u>…</u>`, which
renders as underline, an inline `<sup>…</sup>` or `<sub>…</sub>`, a superscript
or a subscript, an inline `<br>`, which is a hard break, an HTML block
opening `<table>`, which §6.8 reads as a table, and the `qm-*` carrier §6.4
defines.** The parser recognises HTML per CommonMark §4.6 / §6.6 and discards
the HTML itself. What else an HTML block holds depends on its type:

| HTML block (CommonMark §4.6) | What imports |
|---|---|
| Type 6 opening `<table>` | Each table it holds, as §6.8 reads it. |
| Type 6 or 7 holding only tag lines, a `qm-*` tag among them | Nothing of its own; its carrier tags read as §6.4 reads them. |
| Any other type 6 or 7: a tag line such as `<div>`, `<center>`, `<details>` or `<span>` tight against markdown | Nothing: the block drops whole, to the next blank line, as CommonMark runs it, a carrier tag in it included. |
| Types 1–5: `<pre>`, `<script>`, `<style>` or `<textarea>`; a comment; a processing instruction; a declaration; CDATA | Nothing: the block drops whole. Text after a comment's `-->` on its last line imports as a line of its own, unless it opens a fence or a type 1–5 block it does not close on that line. |

A line holding only open and close `qm-*` tags is a tag line wherever
it stands, in the containers CommonMark puts it in, a lazy
continuation line's included. In a paragraph or a list item's text it ends the
text above it, and the text under it is a paragraph of its own, read as
CommonMark reads it there. In an HTML block where no line of other tags borders
it, §7 sets it apart from the markdown lines beside it, which read as blocks of
their own. A line in a heading, a footnote definition, a mark or a link keeps
CommonMark's reading, as does a carrier tag sharing its line with text or with
a tag outside the carrier (§6.4).

A line holding only tags, carrier or not, on the line after a pipe table's
rows ends the table rather than adding a row.

The allowlist is inline: `<u>` or `<br>` alone on its line opens an HTML block
like any other tag. An inline `<u>` pairs with a `</u>` as HTML pairs them,
inside its paragraph, heading, list item's text or table cell: a `</u>` closes
the innermost `<u>` still open, whatever marks lie between, so an underline
crosses `**` or `~~` freely. A `<u>` carrying an attribute drops and still
takes its `</u>`, and one still open where its text ends drops. Export writes
`<u>` and `</u>` outside the emphasis delimiters closing and opening where they
stand, so a tag never sits at a delimiter run's edge, where its `<` or `>`
would change the run's flanking; a delimiter run spanning that position stays
open around the tag. `<sup>` and `<sub>` read and write as `<u>` does. An import reports each dropped opening tag by its lowercase name, under
`parse::dropped_construct`, and a block holding no other opening tag under its
first where it drops text with it, `qm-anchor` included; any other closing
tag, a comment, the content of a type 1–5 block and any other `qm-anchor`
report nothing. A `qm-island` token reports as §6.4 sets out.

Rationale: Typst has no HTML renderer, and arbitrary passthrough would create
an injection vector for downstream HTML-producing tooling; `<u>` is an
exception because no CommonMark-native syntax covers underline, as `<sup>` and
`<sub>` are, and `<br>`
because a pipe-table row is one source line, with no room for a native hard
break. Every HTML block keeps CommonMark's reading, which the import reports,
once §7 has set each run of carrier tag lines apart: HTML asks for no blank line
around a tag, and neither does the carrier.

**A newline inside a paragraph is a line break.** CommonMark reads it as a
soft break, which renders as a space. Here it is the break CommonMark spells
with two trailing spaces or a trailing `\`, and those spellings and an inline
`<br>` read the same. A blank line is still a paragraph break. A heading is
one line, so a break in one is a space, and so is a newline in a table cell or
a footnote's note. Export writes a line break as a newline. Rationale: a
writer who presses Enter means a new line, in a field's YAML block as in a
body, and a value that folded its lines printed an address or a signature
block as one line. The rule is the one GitHub comments and issue forms read
by.

No other syntax deviates from CommonMark. Delimiter-run semantics for `*`,
`_`, `**`, `__`, and `~~` follow CommonMark and GFM exactly: in particular,
`__text__` renders as strong emphasis, identical to `**text**`.

### 6.3 Limited or Out of Scope

The following are parsed where CommonMark or pulldown-cmark already
handles them, but produce limited or no Quillmark-specific output:

- Images (`![alt](src)`): parsed into an `image` island carrying `{src, alt}`,
  which stores and round-trips to markdown; a title drops. `src` names an
  attachment key the host supplies, never a path or a network address. An
  image in a table cell or a footnote's note keeps its alt text there and drops
  reported as `image`.
- HTML comments: accepted syntactically, not rendered (see §6.2).
- `<br>` (any case, with attributes or a closing `/`) inside a paragraph or a
  table cell: a hard break. In a paragraph, one at its block's start or right
  after another break is dropped; in a heading it is a space. A newline
  beside a `<br>` or a CommonMark hard break is the same break, so `a<br>` on
  one line and `b` on the next read as `a`, a break, `b`. One alone on its
  line, a blank line above it, opens an HTML block (§6.2) and drops. Outside a
  table, export writes a newline; inside a cell it writes `<br>`.

### 6.4 The `qm-*` Carrier

A `qm-*` tag spells what CommonMark has no syntax for: a run's font family
(`qm-span`), an anchor (`qm-anchor`) and an island markdown cannot spell
(`qm-island`). Each is a CommonMark raw-HTML tag and a valid custom-element
name, which an HTML renderer draws as its children.

**Names.** A carrier tag's name is `qm-` and a name matching
`[a-z][a-z0-9]*(-[a-z0-9]+)*`: `qm-span`, `qm-sig`, `qm-a1-b`. CommonMark tag
names admit no `:`, so the prefix stands where XML would write a namespace
(`quill:span`). A tag name reads ASCII-case-insensitively, as HTML names do,
and the canonical spelling is lowercase. `qm-`, `qm-a--b` and `qm-9` are
outside the grammar, raw tags like any other (§6.2).

**Attributes.** A name matches `[a-z][a-z0-9_]*` and is none of `style`,
`class`, `id`, `href` and `src`, nor any name opening `on`, so the carrier
never holds markup a downstream HTML renderer would act on (§6.2's
rationale). An attribute outside that grammar, or one repeating a name already
read, is refused by name. A value reads double-quoted, single-quoted or
unquoted, and decodes `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and decimal or
hexadecimal references to a Unicode scalar value, `&#0;` reading as U+FFFD as
CommonMark reads it; any other `&` is text.

**Tag lines.** A line holding only `qm-*` tags in the grammar, none
self-closing, is a tag line wherever it stands (§6.2), set apart from the
markdown beside it (§7). Inside a line of text, a table cell's included, or
beside a tag outside the carrier in a block tight against markdown, a carrier
tag drops like any raw tag; `qm-anchor` and `qm-island` read inside a line as
their own entries below set out.

**Canonical spelling.** A carrier tag is written with its attributes sorted by
name, each value double-quoted, with `&`, `<`, `>` and `"` as `&amp;`, `&lt;`,
`&gt;` and `&quot;`, and a `|`, a control character, a bidi control or a line
separator in a value as a hexadecimal reference (`&#x7C;`): a `|` ends a table
cell, a line ending ends the tag's line, and §7 rewrites the rest.

**Any other name.** A `qm-<name>` tag other than `qm-span`, `qm-anchor` and
`qm-island` carries nothing. An open tag drops, reported under `parse::dropped_construct`
by its tag name (`qm-keep`), its attributes with it; a close tag drops without a
report; and what lies between imports as written. A pair of such tag lines
around a paragraph, `<qm-keep>` tight above it included, leaves the paragraph
as if the tags were absent.

**`qm-span`** is an inline pair whose attributes set formatting of the text it
wraps, whatever quill reads the document. Each attribute is a mark of its own,
and `family` is the one it carries:

| Attribute | Value | Default |
|---|---|---|
| `family` | a font family's name: not empty, no space at either edge, and no control character, bidi control or line separator | the surrounding text's family |

```markdown
Pay <qm-span family="Carlito">**today**, as <qm-span family="Arimo">§4</qm-span> sets out</qm-span>.
```

- A pair pairs as `<u>` does (§6.2): inside its paragraph, heading, list
  item's text, table cell or footnote, a `</qm-span>` closes the innermost
  `<qm-span>` still open, whatever marks lie between. An inner pair sets its
  family over its own text and the outer family resumes past it, so nested
  pairs import as flat marks, one family per character.
- A family stores as written and names no font file. A backend resolves it at
  render, and text in a family none of its fonts holds keeps the surrounding
  family. The Typst backend sets no family over a code span, math or a table,
  whose cells take pairs of their own, and a footnote's note keeps its own
  family.
- An attribute other than `family` drops alone, reported as
  `qm-span[<name>]`, as does a family outside its spelling. A tag setting no
  family, a self-closing tag and a pair still open where its text ends drop,
  reported as `qm-span`.
- Export writes one pair per family mark and never nests pairs, so the
  example above comes back as three pairs side by side. A pair sits outside
  `<u>` and the emphasis delimiters closing and opening where it
  stands, as `<u>` is (§6.2).
- A `qm-span` tag line wraps nothing: its tags drop, the open tag reported as
  `qm-span`, and the blocks between them stay. A family is a run's, never a
  block's.

**The annotated read** is the markdown an LLM or another writer reads and
writes back: the plain export with an anchor tag at each anchor's start and
an island token for each island whose markup does not read back as itself.
Both tags are reserved: no stored element carries their names. A cold import
drops both and mints nothing from them. A revise, which imports the markdown
as an edit of the value stored at its address, reads them against that value:
the stored value is the side map, and the markdown stays the one carrier.

**`qm-anchor`**, `<qm-anchor ref="ID"></qm-anchor>`, stands where the anchor
`ID` starts. A cold import drops it without a report, inline or alone on its
line, unless its line drops markdown with it (§6.2). A revise reads each inline
tag in prose:

- A tag the writer kept pins: the anchor starts where the tag stands. Where
  its start was elsewhere, it ends where the diff carries its stored end, when
  that lands on the tag's line after the tag, and otherwise spans its stored
  length, cut at the line's end.
- A tag the writer dropped leaves the anchor to the diff, which carries it
  with its text or drops it with its text.
- A tag whose `ref` names no anchor the stored value holds in prose, and a
  second tag naming one anchor, drops reported as `qm-anchor[ref]`.
- A tag carrying `at` pins nothing. The read writes `at="span"` where an
  anchor's start sits inside a code span or a link, whose start the tag moves
  to, and `at="line"` where the line's tags move to its end.
- A tag in a table cell, a footnote's note, an image's alt text or a code
  block pins nothing.

The annotated read writes one inline at each anchor's start:

- after the delimiters of the marks closing there and before those opening
  there;
- at a code span's or link's start, for an anchor inside one, with
  `at="span"`;
- in no code block, block island's line, table cell, note or empty line, an
  anchor in a cell or a note listed with no tag;
- at the end of a line whose tags in place would change what it imports to,
  each with `at="line"`, and nowhere on a line where the end changes it too.

```markdown
A <qm-anchor ref="c1"></qm-anchor>**flagged** phrase.
```

**`qm-island`**, `<qm-island ref="ID"></qm-island>`, stands for the stored
island `ID` with its type and props as stored: a table's spans, widths and
keys Quillmark does not name, an equation's TeX its dollars cannot write, an
image's props beyond `src` and `alt`. The annotated read writes it in place of
the markup of each island that does not read back as itself, an anchor in a
cell aside, and writes every other island as markup. A revise reads each
inline token in prose as that island, a table's taking a line of its own; a
writer moves an island by moving its token, and copies one by writing it
twice, its cells' anchors staying on the copy that continues the stored
island alone. A token whose `ref` names no island the stored value holds drops
reported as `qm-island[ref]`, and one in a table cell, a footnote's note or an
image's alt text, where no island sits, drops reported as `qm-island`. A cold
import drops every token, reported as `qm-island`.

```markdown
See <qm-island ref="isl-2"></qm-island> for the merged cells.
```

### 6.5 Footnotes

A footnote reference imports as a `footnote` island at its slot, inline in its
paragraph, holding its definition's note in the slot `note` as a table cell
holds its text: one paragraph, the note's paragraphs and line breaks joined by
hard breaks (`U+2028`). Each reference holds
its own copy, so a note cited twice is two footnotes. The copies past each
note's first share one budget per import, `MAX_NOTE_COPIES` (1 000 000)
characters, so a long note cited many times cannot multiply into the content;
a reference past it stays as its `[^label]` text. A label matches its
definition as GFM matches it, case-insensitively.

What the island cannot hold drops, reported under `parse::dropped_construct`:

| Spelling | Reported as |
|---|---|
| A definition nothing references, or a second definition of one label | `footnote` |
| A reference in a table cell, an image's alt text or a note | `footnote` |
| A reference past the budget the copies of the notes share | `footnote:size` |
| A heading, list, code block, block quote, table or rule in a note, which keeps its text as lines of the note | `footnote[<block>]`: `heading`, `list`, `code`, `quote`, `table`, `rule` |
| An image in a note, which keeps its alt text | `image` |

Export numbers the references `[^1]`, `[^2]`, … in reading order and writes
each note as a definition after the body, a line break as `<br>`. Link text
holds no reference, so a link over one writes as two links, one each side of
it.

### 6.6 Math

`$tex$` is an inline equation and `$$tex$$` a display one, each a `math`
island at its slot holding the TeX between the dollars as written, a display
one with `display: true`. The rules are pulldown-cmark's: an opening `$` is
not followed by whitespace and a closing `$` not preceded by it, the braces
inside balance, and `\$` is a dollar sign that opens nothing, so
`$5 and $10` is text. Quillmark adds one: where a digit follows both `$`s of
what would be an inline equation, they are two dollar amounts, so `$20k-$30k`
is text. `$5x$` and `$\pm$3` are equations. An amount's `$` can still open one
that a later `$` closes. A `%` opens a TeX comment, which storage drops to the
end of its line. Inside a fields block `$` is reserved as the
prefix for system-metadata keys (§3.3).

A table cell and a footnote's note hold an equation as prose does, and a pipe
cell spells each `|` of its TeX `\|`, as GFM asks of any `|` in a cell. An
equation in an image's alt text keeps its source as text, reported under
`parse::dropped_construct` as `math`.

Export writes `$tex$` or `$$tex$$`, with an empty comment between an inline
equation that starts with a digit and a digit after it (`$2x$<!---->5`). It
writes each `$` of the text in a paragraph, cell, note or alt text as `\$` where
that text holds another `$` or an equation, so a lone `$5` stays as written. A
`tex` the dollars cannot read back as itself (an unescaped `$`, unbalanced
braces, an empty inline equation) an authored write refuses. Import keeps such
an equation's source as text, reported as `math`, where the TeX left once its
edge whitespace drops is one: `$ $` around a Unicode space reads empty.

### 6.7 Definition Lists

A definition list is not read. A paragraph and a line opening `: ` under it
are one paragraph of two lines, and export writes a line opening `:` as it
stands.

### 6.8 Tables

A table is written in one of two spellings, each table wholly in one: a GFM
pipe table, or an HTML table in the subset below. Import reads both into one
table island. Export picks the spelling from what the island holds, never
from how the source wrote it, so a plain `<table>` re-exports as pipes.

**Pipes or HTML.** Export writes a pipe table exactly when the table has one
header row and holds no `widths`, no placement, and no cell `align`,
`valign`, `colspan` or `rowspan`. Column alignment rides the delimiter row,
and a `<br>` in a cell is inline HTML GitHub renders, so neither forces HTML.
Any other table writes as HTML, and one that loses its last such key writes
as pipes again. A cell is one paragraph, its lines parted by hard breaks, so
no cell writes as several. Each `<br>` in a cell or a note is a break of its
own, so `<br><br>` leaves a blank line in either spelling and reads back as
written.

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

**The subset.** The elements are `table`, `thead`, `tbody`, `tfoot`, `tr`,
`th` and `td`, read ASCII-case-insensitively, with these attributes:

| Tag | Attribute | Value | Default |
|---|---|---|---|
| `table` | `widths` | whitespace-separated column weights, each a decimal integer from 1 to 2⁵³ − 1 or `auto` for an auto-fit column | every column `auto` |
| `table` | `aligns` | whitespace-separated column alignments, each `none`, `left`, `center` or `right` | every column `none` |
| `table` | `align` | the table's placement: `left`, `center` or `right` | the plate's placement |
| `td`, `th` | `colspan`, `rowspan` | the columns or rows the cell covers, a whole number from 1 | `1` |
| `td`, `th` | `align` | the cell's horizontal alignment: `left`, `center` or `right` | its column's |
| `td`, `th` | `valign` | the cell's vertical alignment: `top`, `middle` or `bottom` | the plate's |

- Any other tag outside a cell drops alone, reported under
  `parse::dropped_construct` by its lowercase name (`caption`). Any other
  attribute, one repeating a name already read, and a value outside its
  spelling drop alone, reported as `<tag>[<attribute>]` (`td[nowrap]`,
  `table[widths]`). `border`, `class`, `scope` and `style` only style a table,
  and drop silently. An enumerated value reads ASCII-case-insensitively.
- Weights are relative and store as written: `2 4` lays out as `1 2` does. A
  `widths` or `aligns` shorter than the table pads with `auto` or `none`, and
  a longer one drops its extra entries.
- `aligns` is each column's alignment, so a cell's `align` is an override
  that stays when its column's changes.
- `align` places the table in the flow, beside no text, where a browser
  floats a `<table align="left">` or `"right"` and wraps text around it.
- The `thead` rows are the header rows, any number of them. A table with no
  `thead` takes as its header rows the rows opening its first body group, its
  `tbody` tag written or not, whose cells are all `<th>`, as many as no
  `rowspan` among them reaches past, and otherwise has none. A `<th>` in a body row reads as a `<td>`.

**Covered cells are left out**, as in HTML. Import resolves the rows into the
rectangular grid a table island holds, as HTML's table model forms one:

- The `thead` rows come first and the `tfoot` rows last, the body's between
  in source order. Each cell lands in the next slot of its row no span
  covers.
- The grid is as wide as its widest row, its spans included. A table holding
  no cell imports nothing.
- A `rowspan` stops at the end of its row group, silently. A `colspan` past
  1000 reads as 1000, as HTML reads it. A span reaching a slot an
  earlier span covers stops short of it, silently, as normalization settles
  one.
- A row short of the grid's width pads with empty cells, each such row
  reported as `table:row`.
- Each slot a span covers stores as an empty cell.

**Lenient where writers are.** An unquoted value (`colspan=2`), a row directly
under `<table>` with no `tbody`, and an omitted `</td>`, `</th>` or `</tr>`
read as HTML reads them. `tfoot` rows read as body rows after the body's.
Text outside every cell, a `<caption>`'s say, drops, reported as
`table:text`, and a comment between rows drops silently.

**Cells hold inline markdown.** CommonMark reads a `<table>` as a raw HTML
block and parses no markdown inside it, so import scans the subset itself and
reads each cell's content as one line of inline markdown: `<td>**Total**</td>`
is bold. A line break in a cell's source is a space, as HTML reads one, and a
`<br>` is the cell's line break. A `<p>` boundary inside a cell, the run of
`<p>` and `</p>` tags, the whitespace around it and a `<br>` right before it,
is one line break too, and one at the cell's edge is nothing. A subset tag inside a comment, an
angle-bracketed link destination or after a backslash is the cell's text. A
code span never reaches past a subset tag, so a stray backtick is the cell's
text rather than a span that merges cells, rows or the prose after the table,
and a code mark over a subset tag exports the tag as escaped text between the
spans either side.
A reference link resolves against the document's link reference
definitions, as in a pipe table's cell.
An equation is one, as in a pipe table's cell, but one whose TeX holds a subset
tag, which would close the cell, keeps its source as text, reported as `math`. A
footnote reference is its text.

**Cells read HTML's formatting tags as marks.** A cell, and only a cell,
reads `<b>` and `<strong>` as strong, `<i>` and `<em>` as emph, `<s>` and
`<del>` as strike, `<code>` as a code span holding its source verbatim, and
`<a href="…">` as a link, its `href` entity-decoded and admitted as a markdown
link's destination is. Each pairs with the close tag of its name that ends
it as HTML nests tags, inside the markdown marks it opened in; an inner tag
still open where its outer one closes stays unpaired. An `a` inside a link or
holding one stays unpaired. A tag carrying an attribute, an `a` carrying any
but `href`, a self-closing tag and one left unpaired drop as §6.2 drops a tag,
reported. A cell a pair reads in holds what its markdown spelling (§9)
reads back as, so a mark markdown cannot spell, an emph over whitespace or
one closing between punctuation and a letter, drops and its edge whitespace
falls outside it: the import is a fixed point of a re-import, as it is for
markdown. Prose keeps §6.2's reading: there the markdown spelling is the one
authors write, and in a cell they write HTML because the whole table is HTML.
Export writes the marks as markdown, so these tags are an import spelling
only, as a pipe table's is. GitHub draws the grid and the spans but
shows cell markdown literally.

**A table is one HTML block.** CommonMark ends a type 6 block at a blank
line, so a blank line inside a `<table>` ends the table there: the cut table
closes its open rows, reported as `table`, and what follows reads as ordinary
markdown, its own HTML block dropping as §6.2 reads one. A `<table>` inside an
open one ends it the same way. This holds inside a quote or list item, where
the block's text arrives with container prefixes stripped. What follows a
`</table>` in its block, on its line or the next, the repair sets apart as
markdown of its own (§7 step 5), so prose written tight under a table, a
second table or a wrapper's close tag reads as written.

**A document's tables hold at most `MAX_TABLE_CELLS` (100 000) slots
together**, each table's rows, the header among them, times its columns. A
grid pads every row to its width, so a few bytes can ask for millions of
slots, and many small tables as many as one large one; the rows past the
slots the tables before them leave drop, reported as `table:size`, and a
table whose first row alone is wider drops whole. Pipe and HTML tables draw
on the same bound. A revise's tables share the slots its stored value's
tables hold where those pass `MAX_TABLE_CELLS`, so a revise imports every row
its read writes; each table still holds at most `MAX_TABLE_CELLS`.

**Export** writes the `<table>` tag, its `thead` and `tbody`, and each row on
a line of its own, inside the containers the table sits in. The attributes
come in the order `widths`, `aligns`, `align` and `colspan`, `rowspan`,
`align`, `valign`, each double-quoted and only away from its default. A
header row's cells are `<th>` and a body row's `<td>`. A cell's text is
escaped as in a pipe table's cell, but for `|`, so no `<` reads as a tag and
no `&` as an entity on the way back.

### 6.9 Figures

A figure is a container holding one object, a paragraph that is one image, a
table or a code block, and at most one caption, its attributes `label`,
`placement` (`top`, `bottom` or `auto`) and `span` (`page`). The object decides
whether it counts as a figure, a table or a listing.

**A caption is a paragraph opening `: ` directly after the block it captions**,
in the same container, which makes a figure of the two. An attribute block
(§6.10) ending the caption holds the figure's attributes: `#label`,
`placement=` and `span=page`.

```markdown
![A yellow disc](sun.png)

: The Sun at noon. {#fig:sun placement=top}
```

- A paragraph opening `: ` anywhere else is text: after a paragraph, after a
  block already captioned, in a table cell or a note, and under a `Term`
  (§6.7).
- A comment or a dropped HTML block between the two changes nothing.

A figure counts toward the nesting limit (§8). Export writes the caption last
wherever it is stored, and `: {#label}` for a figure with attributes and no
caption, which imports with an empty one. A stored figure container that holds
anything else, or has neither a caption nor an attribute, reads as the blocks
inside it, its caption as a paragraph, and exports as them.

### 6.10 Labels and References

**An attribute block** is `{` and `}` around parts parted by whitespace, each a
`#label`, a `.class` or a `key=value`. It reads only where every part is one its
place takes, and otherwise the whole block is text:

| Place | Takes |
|---|---|
| Ending a heading, after a space | `#label`, `.unnumbered` |
| Ending a card's line, after a space | `#label` (§4) |
| Ending a caption, after a space | What §6.9 lists |
| After a display equation, spaces between or none | `#label`, `.unnumbered` |
| Directly after an image | `width=N%`, 1 to 100 |

A label is ASCII letters and digits with single `:`, `-`, `_` or `.` characters
between them, at most 64.

**A reference** is a `ref` island naming one key or more:

| Spelling | Holds |
|---|---|
| `[@key]` | One key |
| `[@a, p. 7; @b]` | Keys parted by `;`, each with the plain text after it, past a comma |
| `@{key}`, `@{key} [p. 7]` | `form: prose`, one key, and the plain text in the brackets after it, spaces between or none. Brackets holding an `@` or a `;` are none of it |
| `@fig:x` | One key, a label opening `sec:`, `fig:`, `tbl:`, `tab:`, `eq:`, `lst:` or `alg:`, not after a letter or a digit |

A key is Pandoc's citation key: letters, digits and `_` with single punctuation
characters among `:.#$%&-+?<>~/` between them, at most 256. A spelling outside
the table is text, `@nibs` and `a@b.org` among it, and so is one holding a
backslash-escaped `@`, bracket or brace, or anything before a key, as `[see @a]`
and `[-@a]` do. Emphasis, code and links inside the brackets of a group leave it
text.

A reference sits wherever an inline equation does (§6.6), a table cell and a
note included. In link text, a code span and an image's alt text it is text.
What a key names is the render's question, not the import's: a key nothing
holds imports the same.

Export writes a lone key with one of the prefixes above bare, any other in
brackets, and escapes an `@`, `[` or `{` of the text that would open a
reference or an attribute block.

## 7. Input Normalization

Before CommonMark parsing, each body region is normalized:

1. **Line-ending canonicalization.** `\r\n` and bare `\r` sequences are
   converted to `\n`. YAML scalars receive this treatment from the YAML
   parser itself; the body region does not, so this step ensures both
   layers agree. Authors editing on Windows or pasting from sources that
   emit CR-bearing line terminators otherwise leave bare `\r` bytes in
   the body, which some backends render as visible garbage.
2. **Bidi control stripping.** Remove U+061C, U+200E, U+200F,
   U+202A–U+202E, U+2066–U+2069. These invisible characters can
   desynchronize delimiter runs when copy-pasted from bidi-aware sources.
   Remove U+FFFC, which the content holds an island's place with.
3. **Line-separator spacing.** Replace U+000B (LINE TABULATION), U+000C
   (FORM FEED), U+0085 (NEXT LINE), U+2028 (LINE SEPARATOR) and U+2029
   (PARAGRAPH SEPARATOR) with a single U+0020 space. CommonMark reads none
   of them as a line ending, but a backend lexer may, in which case the
   text after one is read as a block marker the author never wrote and two
   in a row split the paragraph. All five are Unicode whitespace, so a
   space keeps the words they part apart.
4. **NUL replacement.** Replace U+0000 with U+FFFD, as CommonMark §2.3 asks.
5. **Parser-guided repair.** The text is parsed, edited inside the spans that
   parse locates, and parsed again; text in a fenced or indented code block is
   never edited.
   - On a comment's last line, text after its `-->` moves to a line of its
     own, keeping the line's indent.
   - In a type 6 block opening `<table>` (§6.8), what follows the first
     `</table>` closing a table that anything but whitespace follows gets a
     blank line above it, on a line of its own keeping the line's indent
     where it shared the `</table>`'s line.
   - Neither edit lands where what it sets apart opens a fence or a type 1–5
     HTML block it does not close on its line, but for a fence after a
     `</table>` that a later line of its block closes: it is set apart with
     the rest of the block under it.
   - A pipe-table row holding only tags gets a blank line above it, ending the
     table.
   - In a block where an inline equation spans two dollar amounts (§6.6), its
     opening `$` and each other `$` of the block's text are escaped as `\$`, so
     its text is read as markdown. An HTML table's cell (§6.8) takes this repair
     as it is read.
   - In a type 6 or 7 HTML block outside a footnote definition that does not
     open `<table>`, a run of tag lines (§6.4), that no line of other tags borders gets a
     blank line above it where a line of text precedes it in the block and one
     below it where a line of text follows. A line holding only an HTML
     table's tags (§6.8) counts as a line of text here. The block's last line of text gets
     one below it where the next line would continue it lazily. A line of the
     run, or the line of text under it, indented an indented code line's four
     columns loses its indent.

   A blank line written inside a container carries the container's `>`
   markers, and one closes split-off text the next line would otherwise
   continue lazily. Split-off text that opens another comment is repaired by
   a further round.

Normalization is applied identically to the root body and every card
body. It is not applied to YAML payload values.

A character reference can still spell a character steps 1–4 rewrite. Decoded
in text, in a link or image destination or in an image's alt text, it is
rewritten the same way, and a destination drops a line ending. A carrier
attribute keeps it (§6.4).

## 8. Limits

Conforming parsers MUST enforce these limits and MUST surface a parse
error when any is exceeded:

| Limit | Value |
|---|---|
| Document size | 10 MiB |
| YAML payload size per block | 1 MiB |
| Field count per block, `title` aside | 1000 |
| Card count per document | 1000 |

A conforming parser MUST also bound YAML nesting depth, at whatever depth
its YAML parser accepts, so that deeply nested input is refused rather than
exhausting the stack. The depth itself is the parser's to choose.

A block is refused as a YAML parse error when, with its aliases expanded, its
scalar and tag bytes pass twice the block's bytes plus 4 KiB, or its nodes pass
the block's bytes plus 4 KiB, so a block's value stays linear in its source.

A block whose comments and tags record more than 64 bytes of path per byte of
the block, plus 64 KiB, is refused as `parse::invalid_structure`: each comment
and tag records the path of the collection holding it, each level costing its
key's bytes and a fixed overhead, and the bound keeps that memory linear in the
block.

The document size bounds every markdown import, not only a parse: a body or
field's revise and a bare import refuse markdown past 10 MiB too
(`edit::input_too_large`).

Markdown block nesting depth (12) is enforced at import time by the
markdown→content parser (`Document::parse`): at every point of a body, the
list items and quotes open there number at most 12. Marks and `<u>`
count nothing: the Typst emitter wraps a run in at most seven show rules, its
mark kinds, raw and a font run's `context`, so 12 quotes at four apiece leave
Typst's show-rule depth of 64 room for them. The Typst backend re-checks at render as a
backstop for content built without importing.

## 9. Emission Contract

`toMarkdown` always emits the **canonical form** of the root and every card:

```
# document :: <title>

~~~yaml
<payload items in source order>
~~~

<text>

# <kind> :: <title>

~~~yaml
<payload items in source order>
~~~

<text>
```

- An untitled document has no title line, and an untitled card's line ends at
  `::`. A title stands on its line alone, its literal characters escaped as a
  heading's are.
- The payload is the typed `$` system metadata, user data fields and YAML
  comments, interleaved in source order. YAML comments (own-line and inline,
  including those adjacent to `$` lines) survive the round-trip. YAML quoting is
  normalised.
- The fence is `~~~yaml` and `~~~`, or a longer run where a payload line opens
  with one as long.
- A card with an empty payload has no block, unless its text opens with a block
  its line would read as its fields; an empty block then stands above the text.
- A text's heading is written with as many `#` as its level (§6.2). One that
  would read as a card line spells its `::` as `\::`.

**Empty containers.** An empty mapping emits as `key: {}` and an empty
sequence as `key: []`, at every nesting level and under `$ext` / `$seed`
alike. Neither collapses to a bare `key:`, which reads back as null.

**Multi-line strings.** A string spanning lines emits as a `|` literal block
scalar, `|-` when it ends without a newline, its lines indented past the key,
at every nesting level. It emits double-quoted with `\n` escapes where a block
would not read back as the same string or would not survive an editor: a first
line opening on whitespace, whitespace ending a line, more than one trailing
newline, or a `\r`, control character, U+2028, U+2029 or U+FEFF.

Programmatically constructed metadata that does not have a source-order
emits in the canonical key order `$quill`, `$id`, `$ext`, `$seed`:
the typed mutators (`set_quill` / `set_id` / `set_ext` / `set_seed`) insert at these positions.

### 9.1 Canonical Idempotence

A document in canonical form round-trips byte-equal under both
`toMarkdown ∘ parse` and `fromStored ∘ toStored`:

- **`toMarkdown(parse(canonical)) == canonical`**: the canonical
  form is a parse-emit fixed point.
- **`toMarkdown(parse(arbitrary)) == toMarkdown(parse(
  toMarkdown(parse(arbitrary))))`**: at most one round-trip
  canonicalises any valid input; further round-trips are no-ops.
- **`toStored(fromStored(toStored(x))) == toStored(x)`** for any in-memory
  `Document x`: JSON serialization is byte-deterministic within a schema
  version.
- **The Markdown and JSON forms agree:** `toMarkdown(fromStored(toStored(x)))
  == toMarkdown(x)` for every `Document x` produced by
  `parse(arbitrary)`. The two persistence formats canonicalise to
  the same in-memory model.

Arbitrary (non-canonical) input parses successfully when it satisfies §1–8
and converges to the canonical form on the first emit. Type fidelity (a
quoted `"42"` survives as a string, an unquoted `42` survives as an
integer) is preserved, along with the source positions of `$` metadata
keys and YAML comments; fence-marker length and quoting style are not.
The canonical form is what consumers should content-hash, content-address,
or compare for equality.

## 10. Errors

Parse errors include:

- The document's root has no closed fields block (`parse::missing_quill`). The
  message names the first mistake it finds: a block never closed, with its
  opener's line and any line that looks like its closer; `---` front matter;
  fields with no fence; an indented fence; a fence with another info string; or
  text or a card above the block.
- The root's fields missing `$quill`.
- A card's fields declaring `$quill`, `$seed` or
  `$bibliography`, or the root's declaring `$id`.
- `$kind` in a block (`parse::kind_in_block`), and `$title`.
- A card line whose word is no card kind (§3.1).
- A duplicate `$key` within a single block (caught by the YAML parser as a
  duplicate mapping key).
- An unknown `$key` outside the closed set `{quill, id, ext, seed}`.
- An invalid `$quill` reference.
- A `$` metadata key whose value type is incompatible with the key.
- A data-field name failing `/^[A-Za-z_][A-Za-z0-9_]*$/`.
- Invalid YAML inside any block payload.
- A payload that is YAML but not a mapping: a string, number, boolean or
  sequence (`parse::payload_not_mapping`), located at the opener's line. An
  empty or null payload is an empty mapping.
- Any §8 limit exceeded.

## 11. References

- [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/)
- [GitHub Flavored Markdown](https://github.github.com/gfm/): pipe tables
  and strikethrough.
