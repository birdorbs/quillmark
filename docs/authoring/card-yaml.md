---
title: "card-yaml Blocks"
description: "A Quillmark document's fields are YAML between ~~~ lines: the first block names the quill, and each later block starts a card."
---

A document's fields are YAML between two `~~~` lines. The first block names the quill, and each later block starts a card.

```
~~~
$quill: my_format
title: My Document
author: Jane Doe
date: 2025-01-15
tags: ["important", "draft"]
~~~

# Document content starts here
```

- Open and close the block with a line of exactly `~~~` at column zero. Not `---` front matter, and not a backtick fence.
- `$quill:` names the quill that renders the document. The `$` is part of the key.
- Every other line is `field: value`. Quote a value that contains `: `, as in `subject: "Re: budget"`.
- Fence code in the body with backticks: a `~~~` at column zero after a blank line opens a card-yaml block.

:::caution[Prettier breaks cards]
Prettier rewrites a `~~~` fence as a backtick fence, which no longer opens a card. In a project that runs Prettier, add each directory holding quills or documents to `.prettierignore`.
:::

## Block structure

A block has three parts:

1. **Opening fence**: `~~~` at column zero. Any text after it, such as `~~~card-yaml` or `~~~yaml`, is accepted and written back as a bare `~~~`.
2. **Fields**: one YAML mapping. Each key appears once (`1` and `"1"` count as the same key). The `$` keys below are reserved; every other key is a field.
3. **Closing fence**: a tilde run at least as long as the opener, so `~~~~` needs `~~~~` to close.

The Markdown body starts after the closing fence and runs to the next block or the end of the document.

An opener needs a blank line above it, unless it is the document's first line. Without one, the `~~~` is an ordinary code block. Every other column-zero `~~~` opens a block, even `~~~~` or `~~~rust`, so fence code with backticks.

## `$` keys

A block may hold up to five reserved keys, anywhere in the block. Any other key starting with `$` is an error.

- **`$quill: <name>@<version>`** names the quill. The first block must have it; no other `$` key is required.
- **`$kind: <kind>`** names a card's kind. The first block's kind is always `main`, so `$kind: main` is optional there and any other value is an error. Every later block must name a kind declared in the quill's `schema:`, written as `[a-z_][a-z0-9_]*` and never `main`. A card of an undeclared kind still renders, but its fields go unchecked, the plate may ignore it, and validation warns.
- **`$id: <card-id>`** identifies a card across edits, so a rewrite or a comment can find it wherever it moves. Leave it out of a new card and Quillmark adds one (`c3kq9f`); keep the line a card already has. Your own id must be 1 to 64 letters, digits, `_` or `-`, start with a letter or digit, and be unique in the document; otherwise it is replaced, with a warning. The first block takes no `$id`.
- **`$ext: <mapping>`** holds data for your own tools, such as editor state, that must not reach the rendered output. It must be a mapping, and it survives Markdown and stored JSON. Namespace your keys inside it (`$ext.editor`, `$ext.agent`). `$ext.editor.title` is the conventional key for a card's display name in an editor.
- **`$seed: <mapping>`** sets per-kind starting values, keyed by card kind, and is allowed only in the first block ([card-level `seed`](../quills/quill-yaml-reference.md#card-level-seed)). Like `$ext`, it never reaches the rendered output.

### Version selectors

`$quill: my_format@2.1` selects any `2.1.x`, `@2.1.0` that version alone, and a bare name any version. [Quill Versioning](../quills/versioning.md#how-writers-select-a-version) has the full rules.

A quill name is `[a-z][a-z0-9_]*`, at most 64 characters. It may carry the collection the quill comes from, as in `$quill: borb.sample_memo@1.2`; the host resolves the collection, and Quillmark matches the quill by the name after the `.`.

## Field values

Values are standard YAML, checked against the quill's [schema](../quills/quill-yaml-reference.md#field-types).

```yaml
title: Simple String
quoted: "String with special chars: $%^"
multiline: |
  This is a
  multiline string
count: 42
price: 19.99
published: true
tags: ["tech", "tutorial"]
authors:
  - Alice
  - Bob
author:
  name: John Doe
  email: john@example.com
```

YAML reads an unquoted value by its shape, before the schema sees it. A decimal, a `0o` octal, a `0x` hexadecimal or a float is a number, so a `text` field holds `zip: 02134` as `2134`, `ver: 1.10` as `1.1` and `code: 0x1F` as `31`. Quote a value whose digits are text. Spellings such as `0b11`, `1_000`, `0X1F` and `-0x1F` stay text, which a `number` or `integer` field refuses. Quote these too:

| Written | Result | Write instead |
|---|---|---|
| `ext: .inf` or `.nan`, in any case | The parse fails | `ext: ".inf"` |
| `id: 1e999`, or an integer past 64 bits | The parse fails | `id: "1e999"` |
| `text: Approve Item #12` | `Approve Item`: a space then `#` starts a comment | `text: "Approve Item #12"` |

A word needs no quotes unless it is `true`, `false`, `null` (all lowercase, capitalized or all uppercase) or `~`. `yes`, `no`, `on`, `off`, `y`, `n` and odd cases like `tRue` stay text.

Schema field names are lowercase. A key the schema does not declare, such as an uppercase one, stays in the document, and validation warns, suggesting the closest declared field.

## Comments

YAML comments, on their own line or after a value, are kept when the document is saved:

```yaml
# An own-line comment.
title: My Document  # an inline comment
```

## YAML tags

Custom tags such as `!include` or `!env` are not supported: the tag drops with a warning and the value stays. A core tag such as `!!str` takes effect, so `k: !!str 5` reads `"5"`, a string, and then drops with the same warning.

## Card blocks

Every block after the first is a card: a repeatable record that names its `$kind` beside its fields. The Markdown after its closing fence, up to the next block, is the card's body. A card whose kind declares no `body:` renders without its body, and validation warns.

```
~~~
$quill: my_quill@1.0
title: Main Document
~~~

# Introduction

Some content here.

~~~
$kind: products
name: Widget
price: 19.99
~~~

Widget description.

~~~
$kind: products
name: Gadget
price: 29.99
~~~

Gadget description.
```

The quill declares card kinds and their fields in `Quill.yaml` under `schema:` ([Card kinds](../quills/quill-yaml-reference.md#card-kinds)).

## Saving

When Quillmark writes a document back to Markdown, each block uses bare `~~~` fences, keeps its keys and comments in the order written, and normalizes YAML quoting. The first block gains `$kind: main` if it lacked one, and each card gets its `$id`.
