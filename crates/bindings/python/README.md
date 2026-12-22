# Quillmark

Quillmark makes PDF and Word documents from your Python data. A **quill** is a document template: the fields a document fills in, and how they flow into a layout in [Typst](https://typst.app). Your code fills in the fields, Quillmark checks them, and you get back a PDF, SVG, PNG, or Word file.

![An invoice template's typed fields, the values filled in, the error raised when a quantity is the word "six", and the finished invoice with its totals calculated.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png)

[Try it in the browser](https://play.quillmark.dev/), look through the [gallery](https://quillmark.dev/gallery/), or read [why Quillmark](https://quillmark.dev/getting-started/why/).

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

Save this next to the folder as `make_certificates.py` and run it:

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

It writes `Ada Lovelace.pdf` and `Alan Turing.pdf`:

![The certificate made for Ada Lovelace: 12 hours of Analytical Engines, dated 2026-03-14, on cream paper inside a green border.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/certificate.png)

For Word files, use `OutputFormat.DOCX` and a `.docx` name. An `hours` of `"twelve"` stops the script before that certificate renders:

```text
QuillmarkError: field 'hours' could not be coerced to its schema type: string is not a valid integer
```

## Next

| To | Read |
|---|---|
| Render from a CSV, add images, or write the body in Markdown | [Render from Code](https://quillmark.dev/integration/) |
| Design a quill of your own beside a live preview | [Creating Quills](https://quillmark.dev/quills/creating-quills/) |
| Look up a class, method or error | [Python API](https://quillmark.dev/integration/python/) |
| Have a language model fill documents | [Fill Documents from an LLM](https://quillmark.dev/integration/llm/) |

## Used by

[TongueToQuill](https://tonguetoquill.com): 150K+ real-world documents exported for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Status

Quillmark is pre-1.0, and any release can change the API. Its [stability statement](https://github.com/birdorbs/quillmark#status) says what any release can change and what every release keeps, and the [changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md) records each one. Report bugs in [GitHub issues](https://github.com/birdorbs/quillmark/issues).

Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0.
