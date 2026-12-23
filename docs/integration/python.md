---
title: "Python API"
description: "The API reference for the quillmark Python package: Engine, Quill, Document, the typed writer and reader, render results, content functions and errors."
---

Every class, method and function of the [`quillmark`](https://pypi.org/project/quillmark/) package on PyPI. For a first render, start at [Render from Code](index.mdx#a-first-render).

```bash
pip install quillmark
```

```python
from quillmark import Document, Engine, OutputFormat, Quill

engine = Engine()
quill = Quill.from_path("my_quill")

doc = Document("my_quill")
w = quill.writer(doc)
w.set("title", "Hello, Quillmark")
w.revise("The body, in *Markdown*.")

result = engine.render(quill, doc, OutputFormat.PDF)
result.artifacts[0].save("document.pdf")
```

| Class | Is |
|---|---|
| [`Engine`](#engine) | The renderer. One serves a whole process. |
| [`Quill`](#quill) | A loaded quill. It makes, checks and converts documents. |
| [`Writer`](#writer) | Writes a document's fields by their declared types. From `quill.writer(doc)`. |
| [`Reader`](#reader) | Reads them back. From `quill.reader(doc)`. |
| [`Document`](#document) | One document: storage, cards, content and anchors. It knows no schema. |
| [`RenderResult`](#renderresult-and-artifact) | What a render returns. |
| [`QuillmarkError`](#errors) | What every refusal raises. |

The package ships type stubs. A card, a schema and a [content value](#content-values) are plain dicts.

## `Engine`

`Engine(fonts=None)` makes a renderer. `fonts` is a list of font files as bytes (`.ttf`, `.otf`, `.ttc`, `.otc`), which set only the text a writer gives a [font family](../authoring/markdown-syntax.md#font-family).

| Method | Does |
|---|---|
| `render(quill, doc, format=None, …)` | Renders the document and returns a [`RenderResult`](#renderresult-and-artifact). Without a `format`, the backend's first. |
| `supported_formats(quill)` | The `OutputFormat`s the quill's backend writes. |
| `registered_backends()` | The backends in this build, `"typst"` and `"acroform"`, in no fixed order. |
| `font_faces(quill)` | The font faces a writer can pick from, each a dict of `family`, `weight`, `style`, `index` and `data`. |

`OutputFormat` is `PDF`, `SVG`, `PNG` or `DOCX`. `render` also takes:

| Argument | Default | Sets |
|---|---|---|
| `ppi` | `144` | The resolution of a PNG. |
| `pages` | every page | The pages to render, as a list of indices from 0. |
| `regions` | `False` | Whether the result carries each field's [place on the page](#renderresult-and-artifact). |
| `today` | the local date | The render date, a `datetime.date`, which a [`today`](../quills/quill-yaml-reference.md#today) field prints. |
| `title` | the quill's own | The [document title](../quills/typst-backend.md#document-title) of a PDF or Word file. |
| `attachments` | none | A dict of [image key](index.mdx#images-from-your-code) to bytes. |

A render releases the GIL while it compiles. [Operations](operations.md) covers threads, memory and time limits.

## `Quill`

### Load a quill

| Method | Does |
|---|---|
| `Quill.from_path(path)` | Loads a quill directory or a `.quill` file. |
| `Quill.from_bundle(bytes)` | Loads the bytes of a `.quill` file. |
| `to_bundle()` | Returns the quill as `.quill` bytes. |

| Property | Is |
|---|---|
| `quill_ref` | `"name@version"`. |
| `backend_id` | `"typst"` or `"acroform"`. |
| `metadata` | The `quill:` section of `Quill.yaml`, as a dict. |
| `schema` | The document schema, as a dict ([its shape](../quills/quill-yaml-reference.md#reading-the-schema-programmatically)). |
| `authoring_schema` | The JSON Schema of a document written as JSON, for [a language model](llm.md). |
| `warnings` | What the load found short of refusing the quill, a list of `Diagnostic`. |

### Make a document

| Method | Returns |
|---|---|
| `parse(markdown)` | The document a Markdown file holds, with its fields read by the quill's schema. |
| `from_authoring(value)` | The document a JSON dict of `fields`, `body` and `cards` holds. |
| `empty_document()` | A blank document of this quill. |
| `seed_document()` | A starter: one card of each kind, each holding its [`seed`](../quills/quill-yaml-reference.md#card-level-seed). |
| `example_document()` | The starter with every declared `example` filled in, or `None` where the quill declares none. |
| `seed_main()` | The main card of the starter, as a dict. |
| `seed_card(card_kind, overlay=None)` | One starter card, as a dict, or `None` for a kind the quill does not declare. `overlay` takes `doc.seed_overlay(kind)`. |

### Work on a document

| Method | Does |
|---|---|
| `writer(doc)` | Returns the document's [`Writer`](#writer). |
| `reader(doc)` | Returns the document's [`Reader`](#reader). |
| `validate(doc)` | Checks the document and returns a list of diagnostic dicts. An error among them blocks a render; an empty list is a clean document. |
| `conform(doc)` | Brings a document that did not come from `parse`, such as a stored one, to its stored form in place. Returns diagnostic dicts for the values that do not fit. |
| `references(doc)` | The image keys the document names, for `render`'s `attachments`. |
| `to_authoring(doc)` | The document as the JSON dict `from_authoring` reads. |

A field declares no `required:`, and one left unset draws no diagnostic. It renders as its [`default:`](../quills/quill-yaml-reference.md#default), or blank.

## `Writer`

`quill.writer(doc)` writes into `doc`. [The typed writer](index.mdx#the-typed-writer) explains what it accepts and refuses.

```python
w = quill.writer(doc)
w.set_all({"title": "On Taro", "author": "Ada"})
w.revise("A **taro** essay.")
w.add_card("quotes", {"author": "Basho"}, "An old pond.")
w.set("author", "Issa", card=0)
```

| Method | Does |
|---|---|
| `set(name, value, card=None)` | Writes one field and keeps the comment anchors on text that stays. Returns a dict of `dropped_anchors` and `warnings`, the Markdown the field cannot hold. |
| `set_all(fields, card=None)` | Writes several fields, all or none, and returns the same dict. The error carries a diagnostic per bad field. |
| `revise(text, field=None, card=None, *, base_hash=None)` | Rewrites the body, or a `richtext` or `text` field, and keeps the comment anchors on text that stays. Returns a [receipt](#receipts). |
| `add_card(kind, fields=None, body=None, at=None)` | Adds a card at the end, or at index `at`. Returns a dict of its `id` and `warnings`. |
| `remove_card(index)` | Removes a card and returns it, or `None` where there is none. |
| `revise_document(markdown, *, base_hash=None)` | Replaces the whole document and keeps the anchors on text that stays. Returns a dict of `dropped_anchors`, `warnings` and `from`, the index each card had before, or `None` for a new one. |
| `hash()` | The document's hash, the `base_hash` of `revise_document`. |
| `hash_at(field=None, card=None)` | The hash of the body or a field, the `base_hash` of `revise`. |
| `document` | The document it writes to. |

Pass the hash you read as `base_hash`, and a write over a newer value raises `edit::stale_base` instead of overwriting it.

### Which card

`card=None` is the main card. An `int` is a card's index and a `str` is its `$id`, which stays with the card when others move. An index counts from 0 at the front, and a negative one addresses no card.

## `Reader`

`quill.reader(doc)` reads fields by their declared types. It never converts a value ([Reading fields back](index.mdx#reading-fields-back)).

```python
r = quill.reader(doc)
r.get("title")              # 'On Taro'
r.get()                     # the body, as Markdown
r.get("author", card=0)     # 'Issa'
```

| Method | Returns |
|---|---|
| `get(field=None, card=None)` | The body or a `richtext` field as Markdown, a `text` field as a string, any other field as stored, or `None` where it is unset. |
| `get_content(field=None, card=None)` | The body or a text field as a [content value](#content-values). |
| `get_content_at(name, path, card=None)` | The same for a value inside an array or object field, with `path` a list of keys and indices such as `["items", 0]`. |
| `document` | The document it reads. |

## `Document`

`Document(quill_ref)` is blank: a `$quill` reference, an empty body and no cards. Its methods need no quill, so none of them checks a field against a schema.

### Store and convert

| Method | Does |
|---|---|
| `to_stored()` | Returns the document as versioned JSON, the form to [store](persistence.mdx). |
| `Document.from_stored(json)` | Loads it back. |
| `Document.storage_version_of(json)` | The version tag of stored JSON, or `None` where it has none. |
| `Document.current_storage_version()` | The newest tag this release writes. |
| `Document.parse(markdown)` | Reads Markdown without a quill. Prefer `quill.parse`, which also reads each field by its type. |
| `to_markdown(*, annotated=False)` | Returns the document as Markdown. `annotated=True` returns a dict of `markdown` that spells out each anchor and the `anchors` themselves. |
| `hash()` | The hash of the stored form. |
| `clone()` | A copy. |
| `equals(other)` | Whether two documents hold the same, as `==` does. |
| `Document.markdown_rules()` | The rules of Quillmark Markdown as text, for a prompt. |
| `Document.quill_ref_hint()` | The grammar of a `$quill` reference as text. |

### Read

| Member | Is |
|---|---|
| `quill_ref` | The `$quill` reference. `set_quill_ref(ref_str)` changes it. |
| `main` | The main card, as a dict of `kind`, `quill`, `payload_items`, `ext`, `seed` and `body`. |
| `cards` | The other cards, a list of dicts of the same shape. |
| `card(index)` | One of them. |
| `card_count` | How many there are. |
| `warnings` | What the parse or load warned of, a list of `Diagnostic`. |

These are snapshots: changing a dict does not change the document.

### Cards and fields

| Method | Does |
|---|---|
| `move_card(from_idx, to_idx)` | Moves a card. |
| `remove_card(index)` | Removes a card and returns it, or `None` where there is none. |
| `remove_field(name, card=None)` | Removes a field and returns its value, or `None` where it is unset. |
| `unchecked.insert_card(card, at=None)` | Inserts a card dict, as `cards` or `quill.seed_card` returns one, and returns its `$id`. |
| `unchecked.store_field(name, value, card=None)` | Stores a field without checking it against a schema. |

To set a field, use the [`Writer`](#writer). `unchecked` is for storage and migration tools that hold no quill.

### Your own data

| Method | Does |
|---|---|
| `store_ext(value, card=None)` | Replaces a card's `$ext`, a dict of your own that never renders ([an example](index.mdx#addressing-cards-for-re-render)). |
| `remove_ext(card=None)` | Removes it and returns it. |
| `store_seed_overlay(card_kind, overlay)` | Sets the values new cards of a kind start with in this document. |
| `seed_overlay(kind)` | Returns them, or `None`. |
| `remove_seed_overlay(card_kind)` | Removes them and returns them. |

### Edit content in place

These work on the body, or on a content field named by `field`. A write names a card by its `$id`, never an index.

| Method | Does |
|---|---|
| `read(field=None, card=None)` | Returns the [content value](#content-values). |
| `to_markdown_at(field=None, card=None, *, annotated=False)` | Returns it as Markdown. |
| `hash_at(field=None, card=None)` | Returns its hash, the `base` of a write. |
| `revise(markdown, field=None, card=None, base=None)` | Rewrites it from Markdown and keeps the anchors on text that stays. |
| `replace(content, field=None, card=None, base=None)` | Replaces it with a content value. |
| `apply(change, field=None, card=None, base=None)` | Applies a change, a dict of `steps`, all of them or none. |

### Receipts

`apply`, `replace` and both `revise` methods return a dict:

| Key | Holds |
|---|---|
| `applied` | The change made, which [`invert`](#content-functions) undoes. |
| `hash` | The new hash, the next write's base. |
| `dropped_anchors` | The anchors whose text the write removed. |
| `moved_anchors` | The anchors that moved, each with a `reason`. |
| `warnings` | A list of `Diagnostic`. |
| `minted` | The new id of each record the change added under a placeholder id. |

### Comment anchors

An anchor marks the text a comment is about. The document holds the anchor, and your app holds the comment under the anchor's `id`.

| Method | Does |
|---|---|
| `anchor_contexts()` | Returns a selector for every anchor: a dict of `id`, `path`, `card_id`, `quote`, `prefix` and `suffix`. |
| `anchor_context(id)` | Returns one, or `None`. |
| `reattach(selectors, changes=None)` | Puts dropped anchors back where their quote is found exactly once. Returns a dict of the `reattached` and `orphaned` selectors. `changes` maps a path to the `applied` of the write that dropped them. |

## `RenderResult` and `Artifact`

| `RenderResult` | Is |
|---|---|
| `artifacts` | A list of `Artifact`: one for a PDF or Word file, one per page for SVG and PNG. |
| `format` | The `OutputFormat`. |
| `warnings` | A list of `Diagnostic`: what `quill.validate` warns of, then what the compile did. |
| `regions` | With `regions=True`, a list of dicts placing each field: `field`, `page`, `rect` as `[x0, y0, x1, y1]` in PDF points from the bottom left, and `span`, the characters covered, or `None`. |

| `Artifact` | Is |
|---|---|
| `save(path)` | Writes the file. |
| `bytes` | Its bytes, copied on each read. |
| `format` | Its `OutputFormat`. |
| `mime_type` | Its MIME type, such as `application/pdf`. |

## Content values

A body, a `richtext` field and a `text` field are stored as content: a dict of `text` and `blocks`, with `containers`, `marks`, `anchors`, `islands` and `codec` where it has any. Offsets count code points, as Python strings do. Most code never touches one, since the writer takes Markdown and the reader returns it.

### Content functions

| Function | Does |
|---|---|
| `import_markdown(markdown, *, shape=None)` | Returns a dict of the `content` and its `warnings`. `shape` is `"line"`, `"lines"` or `"blocks"`, as [a field declares it](../quills/quill-yaml-reference.md#the-shape-of-a-text-field). |
| `export_markdown(content, *, annotated=False)` | Returns the content as Markdown. |
| `diff(before, after)` | Returns the change that takes one content value to another. |
| `invert(change, before)` | Returns the change that undoes `change`. |
| `normalize(content)` | Returns the content in its one canonical spelling. |
| `is_inline(content)` | Whether it is a single paragraph. |
| `is_lines(content)` | Whether it is paragraphs alone. |
| `is_plain(content)` | Whether it is paragraphs with no formatting. |
| `repair(raw)` | Mends a value merged from several editors. Returns a dict of `content`, `repairs` and `change`. |

## Errors

A refusal raises `QuillmarkError`. Its `diagnostics` list is never empty, and the first is an error.

```python
from quillmark import QuillmarkError

try:
    quill.writer(doc).set("titel", "On Taro")
except QuillmarkError as exc:
    for d in exc.diagnostics:
        print(d.code, d.path)    # edit::unknown_field main.titel
```

A `Diagnostic` has a `severity`, `code`, `message`, `path`, `hint`, `location` and `args`, and `str(d)` is the text the command line prints. [Diagnostic Codes](../reference/diagnostic-codes.md) lists every code and what each attribute holds. `severity` is `Severity.ERROR` or `Severity.WARNING`, and `location` is a `Location` of `file`, `line` and `column`.

A `path` is `main.<field>` for a field of the main card, `cards.<kind>[<i>].<field>` for one of another card, and `cards[<i>]` for a card that is not there.

An argument the package cannot read at all, such as a float that is not finite, a value with no JSON form or a malformed quill reference, raises `ValueError`.
