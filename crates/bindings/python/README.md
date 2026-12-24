# Quillmark

**Turn data into documents.** Quillmark makes PDF and Word documents from your Python data. A **quill** is a document template: the fields a document fills in, and how they flow into a layout in [Typst](https://typst.app). Your code fills in the fields, Quillmark checks them, and you get back a PDF, SVG, PNG, or Word file.

![An invoice template's typed fields, the values filled in, the error raised when a quantity is the word "six", and the finished invoice with its totals calculated.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png)

[Try it in the browser](https://play.quillmark.dev/) or read [why Quillmark](https://quillmark.dev/getting-started/why/).

- **Typed fields**: a misspelled field or a value of the wrong type raises an error that names the field.
- **Layout outside your code**: fonts, margins and page breaks live in the quill, and Python passes values.
- **Existing PDF forms**: a quill can also [fill a form you already have](https://quillmark.dev/quills/acroform-backend/).
- **Self-contained**: rendering needs no browser, LaTeX or Word.

## Install

```bash
pip install quillmark
```

Python 3.10 or later. Wheels cover Linux, Windows (x64) and macOS (Apple silicon); anywhere else, pip builds from source, which needs a Rust toolchain.

## Quick start

This makes one certificate per person. A quill is two files in a folder, here `certificate`.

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

`certificate/plate.typ` lays them out:

```typst
#import "@local/quillmark-helper:0.2.0" as qm
#let field(..args) = qm.ink(qm.data, ..args)

#set page(width: 8in, height: 4.5in, margin: 0.4in, fill: rgb("#f3efe6"))
#set text(fill: rgb("#1c2522"))

#rect(width: 100%, height: 100%, stroke: 1.5pt + rgb("#2c5845"))[
  #set align(center + horizon)
  #text(13pt, fill: rgb("#2c5845"), smallcaps[Certificate of Completion])

  #text(36pt, field("name"))

  completed #field("hours") hours of *#field("course")*

  #field("awarded", "[month repr:long] [day padding:none], [year]")

  #text(9pt, fill: rgb("#2c5845"))[Birdorbs Paper Company]
]
```

Save this next to the folder as `make_certificates.py` and run it:

```python
from quillmark import Document, Engine, OutputFormat, Quill

people = [
    {"name": "Dwight Space", "course": "Forklift Safety", "hours": 12, "awarded": "2026-03-14"},
    {"name": "Jim Helvetica", "course": "Paper Cut Prevention", "hours": 8, "awarded": "2026-03-15"},
]

engine = Engine()
quill = Quill.from_path("certificate")

for person in people:
    doc = Document("certificate")
    quill.writer(doc).set_all(person)
    result = engine.render(quill, doc, OutputFormat.PDF)
    result.artifacts[0].save(f"{person['name']}.pdf")
```

It writes `Dwight Space.pdf` and `Jim Helvetica.pdf`:

![The certificate made for Dwight Space: 12 hours of Forklift Safety, dated March 14, 2026, from Birdorbs Paper Company, on cream paper inside a green border.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/certificate.png)

For Word files, use `OutputFormat.DOCX` and a `.docx` name. An `hours` of `"twelve"` stops the script before that certificate renders:

```text
QuillmarkError: `hours` is not an integer
```

## Next

| To | Read |
|---|---|
| Render from a CSV, add images, store documents, or handle errors | [Render from code](https://quillmark.dev/integration/) |
| Look up a class or method | `python -m pydoc quillmark`, or the [type stubs](https://github.com/birdorbs/quillmark/blob/main/crates/bindings/python/python/quillmark/_quillmark.pyi) |
| Design a quill of your own beside a live preview | [Create a quill](https://quillmark.dev/quills/creating-quills/) |
| Have a language model fill documents | [Fill documents from an LLM](https://quillmark.dev/integration/llm/) |
| Run renders in a service | [Run in production](https://quillmark.dev/integration/operations/) |

## Status

Pre-1.0: any release can change the API. [What that means](https://quillmark.dev/getting-started/why/#stability). [Changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md), [issues](https://github.com/birdorbs/quillmark/issues).

Maintained by [birdorbs](https://birdorbs.com/) under Apache 2.0.
