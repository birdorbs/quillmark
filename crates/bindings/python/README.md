# Quillmark

Quillmark makes PDF and Word documents from your Python data. You design a template once, in [Typst](https://typst.app), and declare the fields it takes. Then your code fills in the fields, Quillmark checks them, and you get a finished invoice, letter, certificate or report.

![An invoice template's typed fields, the values filled in, the error raised when a quantity is the word "six", and the finished invoice with its totals calculated.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png)

[Try it in your browser](https://play.quillmark.dev/) · [Documentation](https://quillmark.dev/) · [Example templates](https://quillmark.dev/gallery/) · [GitHub](https://github.com/birdorbs/quillmark)

## Why use it

- **Bad data stops before the page.** Every field has a type, so a misspelled name or a word where a number belongs raises an error that names the field.
- **Layout stays out of your code.** Fonts, margins and page breaks live in the template. Your Python only passes values.
- **One template, several formats.** The same document renders to PDF, Word (`.docx`), SVG or PNG.
- **It fills existing PDF forms too.** Point a template at a [form you already have](https://quillmark.dev/quills/acroform-backend/).
- **Nothing else to install.** The engine is inside the package, so there is no browser, LaTeX or Microsoft Word to set up.

Comparing it with HTML to PDF, Word templates or a PDF library? See [Why Quillmark](https://quillmark.dev/getting-started/why/), which also says when it is the wrong tool.

## Install

```bash
pip install quillmark
```

It needs Python 3.10 or later. There are prebuilt wheels for Linux, Windows (x64) and Apple silicon Macs; other platforms build from source, which needs a Rust toolchain.

## Quick start: a certificate for each person

A template is called a **quill**. It is a folder with two files. Make a folder named `certificate` and put both in it.

`certificate/Quill.yaml` declares the fields:

```yaml
quill:
  name: certificate
  version: 0.1.0
  backend: typst
  description: A certificate of completion

schema:
  main:
    fields:
      name: { type: text }
      course: { type: text }
      hours: { type: integer }
      awarded: { type: date }
```

`certificate/plate.typ` lays them out on the page:

```typst
#import "@local/quillmark-helper:0.2.0" as qm
#let field(name) = qm.ink(qm.data, name)

#set page(width: 8in, height: 4.5in, margin: 0.4in, fill: rgb("#f3efe6"))
#set text(fill: rgb("#1c2522"))

#rect(width: 100%, height: 100%, stroke: 1.5pt + rgb("#2c5845"))[
  #set align(center + horizon)
  #text(13pt, fill: rgb("#2c5845"), smallcaps[Certificate of Completion])

  #text(36pt, field("name"))

  completed #field("hours") hours of *#field("course")*

  #field("awarded")
]
```

Next to the folder, save this as `make_certificates.py` and run it:

```python
from quillmark import Document, Engine, OutputFormat, Quill

people = [
    {"name": "Ada Lovelace", "course": "Analytical Engines", "hours": 12, "awarded": "2026-03-14"},
    {"name": "Alan Turing", "course": "Computable Numbers", "hours": 8, "awarded": "2026-03-15"},
]

engine = Engine()
quill = Quill.from_path("certificate")

for person in people:
    doc = Document("certificate")
    quill.writer(doc).set_all(person)
    result = engine.render(quill, doc, OutputFormat.PDF)
    result.artifacts[0].save(f"{person['name']}.pdf")
```

You get `Ada Lovelace.pdf` and `Alan Turing.pdf`:

![The certificate made for Ada Lovelace: 12 hours of Analytical Engines, dated 2026-03-14, on cream paper inside a green border.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/certificate.png)

For Word files instead, use `OutputFormat.DOCX` and save with a `.docx` name. If you change an `hours` value to `"twelve"`, the script stops before rendering that certificate and tells you which field is wrong:

```text
QuillmarkError: field 'hours' could not be coerced to its schema type: string is not a valid integer
```

## Where to go next

| To | Read |
|---|---|
| Fill templates from a CSV, add images, or write long text in Markdown | [Render from Code](https://quillmark.dev/integration/) |
| Design your own template with a live preview | [Creating Quills](https://quillmark.dev/quills/creating-quills/) |
| Have a language model fill in the fields | [Fill Documents from an LLM](https://quillmark.dev/integration/llm/) |
| Look up a class or method | [API reference](https://github.com/birdorbs/quillmark/blob/main/crates/bindings/python/README.md#api-reference), below |

## Project status

Quillmark is in production at [TongueToQuill](https://tonguetoquill.com), which has exported 150K+ documents for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

It is pre-1.0, so any release can change the API. Pin the version you install, and read the [stability statement](https://github.com/birdorbs/quillmark#status) and [changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md) before you upgrade. Questions and bugs go to [GitHub issues](https://github.com/birdorbs/quillmark/issues).

Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache-2.0.

## API reference

The package is typed: it ships `py.typed` and stubs for the whole surface.

Field I/O flows through `quill.writer(doc)` and `quill.reader(doc)`, the
schema-bound writer and reader. `Document` carries the quill-free surface:
parse, storage, structure, `$ext` / `$seed`, and `remove_field`. Names follow
`snake_case`, and the shared model (the `Document` / `Card` shapes,
`Diagnostic`s, the storage DTO) is identical to the npm package [`@quillmark/wasm`](https://www.npmjs.com/package/@quillmark/wasm)'s.

### `Engine`

```python
engine = Engine()
engine.registered_backends()              # ['typst', 'acroform'] (order not guaranteed)
engine.render(quill, doc, OutputFormat.PDF)      # ppi=, pages=, regions=, title= optional
                                          # today=datetime.date, default the local date
                                          # attachments={key: bytes}, the images quill.references(doc) names
engine.supported_formats(quill)           # [OutputFormat.PDF, ...] (raises if backend unregistered)
```

### `Quill`

```python
quill = Quill.from_path("path/to/quill")  # a quill directory or a .quill file; pure config load: no backend resolved here
quill = Quill.from_bundle(data)           # a .quill bundle's bytes, the zip of a quill's file tree
data  = quill.to_bundle()                 # this quill's file tree as .quill bundle bytes

quill.backend_id            # "typst" (declared backend)
quill.schema                # structured dict of the quill's document schema
quill.authoring_schema      # JSON Schema of the authoring document an LLM writes
quill.metadata              # `name`, `version`, `backend`, `author`, `description`, then `license`, `homepage` when declared
quill.quill_ref             # "name@version"
quill.warnings              # the load's advisory diagnostics ([] = loaded clean)

doc     = quill.parse(markdown)           # parse + conform to the quill's schema, the primary ingestion path
diags   = quill.conform(doc)              # the same walk in place on a transported document ([] = in its stored form)
diags   = quill.validate(doc)             # list of diagnostic dicts ([] = valid): validation::*,
                                          # parse::dropped_construct, backend::declined_construct
keys    = quill.references(doc)           # the attachment keys doc's images name, each once, in order
empty   = quill.empty_document()          # the empty Document: $quill + $kind: main, nothing committed
doc     = quill.from_authoring(reply)     # an LLM's JSON document, conformed like parse
reply   = quill.to_authoring(doc)         # the document as JSON: rich text as Markdown strings
seed    = quill.seed_document()           # starter Document: one card per kind, each its kind's seed
example = quill.example_document()        # the seed with every declared example committed; None without one
main    = quill.seed_main()               # just the $kind: main card (dict, like doc.main)
card    = quill.seed_card("note")         # one starter composable card (dict), None if kind undeclared

writer  = quill.writer(doc)               # schema-bound typed writer
reader  = quill.reader(doc)               # schema-bound interpreted reader
```

### `Writer`: `quill.writer(doc)`

Resolves each field's type from the bound quill, so a name the schema does not
declare is a typo (`UnknownField`), not a fallback. Holds both handles by
reference and owns neither: bind, write, discard.

```python
w = quill.writer(doc)
w.set("title", "On Taro")                 # typed-commit one field (mismatch raises now)
w.set_all({"title": "T", "author": "A"})  # atomic batch; one diagnostic per bad field
w.revise("A **taro** essay.")             # body write: no field is the body (edit semantics, anchors ride the diff)
w.revise("make it **bold**", "bio")       # typed *and* anchor-preserving content write (codec by declared type)
w.add_card("quotes", {"author": "Basho"}, "…", at=None)  # make + typed commit + insert (at appends/inserts)
                                          # set and set_all return the parse::dropped_construct
                                          # warnings their markdown raised: [Diagnostic, ...]
                                          # add_card returns {"id", "warnings": [Diagnostic, ...]}
                                          # revise returns its receipt:
                                          # {"delta", "warnings": [Diagnostic, ...], "dropped_anchors": [{"id", "line"}]}
w.revise_document(markdown)               # whole-document write: cards align by $kind and text, anchors ride the diff,
                                          # then conform; returns {"dropped_anchors": [{"id", "path", "line"}],
                                          # "warnings": [Diagnostic, ...], "from": [int | None]}, clears doc.warnings
w.remove_card(0)
w.set("author", "Issa", card=0)           # every verb takes card=: None is main, an int the composable card
```

### `Reader`: `quill.reader(doc)`

The read twin of `Writer`. `get` reads each field in the values form: every
content leaf in its type tree as its codec's text (a richtext leaf to markdown, a
text leaf to its literal text), everything else as stored, never coerced.
`get_content` is the same read at the other end of the codec, handing back the
field's `Content` as a dict whichever write stored it.

```python
v = quill.reader(doc)
v.get("bio")                              # richtext → markdown str; scalar → as stored; absent or present-null → None
                                          # undeclared name raises UnknownField; undecodable content raises FieldDecode
v.get_content("bio")                      # the `Content` dict {text, blocks, containers?, marks?, anchors?, islands?, codec?}; absent → None
                                          # a type that is not a content leaf raises FieldNotContent
v.get("author", card=0)                   # a card field, interpreted by its $kind schema
doc.to_markdown_at(card=0)                # a card body's markdown, quill-free
doc.card(0)["kind"]                       # the composable card's $kind
```

### `RenderResult` / `Artifact`

```python
result.artifacts            # [Artifact, ...]
result.warnings             # [Diagnostic, ...]: quill.validate's but backend::declined_construct,
                            # then the compile's, backend::declined_construct among them;
                            # the load's stay on doc.warnings
result.format               # OutputFormat

artifact.format             # OutputFormat
artifact.bytes              # bytes
artifact.mime_type          # 'application/pdf', 'image/svg+xml', ...
artifact.save("out.pdf")
```

### `Document`

```python
doc = Document("my_quill")                       # blank canvas: $quill only, no fields, no cards
doc = Document.parse(markdown)
emitted = doc.to_markdown()

stored   = doc.to_stored()
restored = Document.from_stored(stored)

Document.storage_version_of(blob)                # raw tag, even one this build does not read; None when not a DTO
Document.current_storage_version()               # newest tag this build writes; a row holding no vocabulary the previous tag lacks keeps the previous tag

Document.markdown_rules()                        # Quillmark Markdown rules (static text)
Document.quill_ref_hint()                        # $quill reference grammar (static text)

doc.clone()
doc.equals(other)
doc.card_count
doc.main; doc.cards; doc.warnings                # total-read snapshots (dicts); a card's body is a content dict
doc.card(0)                                      # one card, same dict shape as main (out of range raises)
doc.seed_overlay("note")                         # one $seed[kind] overlay, or None
doc.set_quill_ref("other@1.0")

# Structure (quill-free, a card kind is a name, not a schema fact):
doc.unchecked.insert_card({"kind": "note", "body": "..."}, at=None)   # at appends/inserts; returns the $id
doc.unchecked.insert_card({"kind": "note",                            # fields → payload items
                           "payload_items": [{"type": "field", "key": "x", "value": 1}]})
doc.unchecked.store_field("title", "x", card=None)                    # no schema coercion; content stored canonical
doc.remove_card(0)                               # returns the Card dict, or None
doc.move_card(2, 0)
doc.remove_field("title")                        # remove serves every write path; card=i targets a composable card

# Out-of-band consumer state (never rendered):
doc.store_ext({"agent": {"pinned": True}})       # whole $ext map; card=i for a composable card
doc.store_ext({**doc.main["ext"], "agent": {"n": 1}})   # one namespace: merge, then store
doc.remove_ext()                                 # every namespace at once
doc.store_seed_overlay("note", {"tag": "T"})     # per-kind $seed overlay; new cards spawn with it
doc.remove_seed_overlay("note")

# Comment anchors (the thread lives in the host's store, keyed by the anchor id):
doc.anchor_contexts()                            # [{"id", "path", "quote", "prefix", "suffix"}, ...]
doc.anchor_context("c1")                         # one selector, or None
doc.reattach(selectors, deltas=None)             # re-add dropped anchors where the quote is found once:
                                                 # {"reattached": [...], "orphaned": [...]}
```

Setting a field's value is the writer's job (`quill.writer(doc).set(...)`): a
field write needs the schema, and `Document` is quill-free. Reading a field's
interpreted value is the reader's (`quill.reader(doc).get(...)`).

### Schema model

A field declares no `required:` key and an unanswered field draws no diagnostic; [`default:`](https://quillmark.dev/quills/quill-yaml-reference/#default) is what an unanswered field renders.

### Error contract

A Quillmark refusal raises `QuillmarkError`, carrying a non-empty `.diagnostics`
list of `Diagnostic` objects, the first an error; [Diagnostic Codes](https://quillmark.dev/reference/diagnostic-codes/) has the shape, the code namespaces and the warnings that follow. An argument the binding cannot read at all — a
non-finite float, a value with no JSON form, a malformed `path` sequence —
raises `ValueError` before core is called, described by no diagnostic.

```python
try:
    Document.parse(bad_md)
except QuillmarkError as exc:
    for d in exc.diagnostics:
        print(d.severity, d.code, d.message, d.path)
        print(str(d))   # canonical pretty-printed text (matches CLI / WASM)
```

Card and page indices count from the front, so a negative one addresses nothing
rather than the last card or page: it takes the same answer as an index past the
end — `edit::index_out_of_range` where the verb raises, `None` where
`remove_card` answers absence.

Each refusal anchors at a rooted document path: `main.<field>` for a main field,
`cards.<kind>[<i>].<field>` for a card field, `cards[<i>]` for a structural
out-of-range op.
