---
title: "Fill documents from an LLM"
description: "Have a language model fill a Quillmark document: hand it the quill's JSON Schema, import its JSON reply, validate it, send the diagnostics back, and render."
---

A model fills a document by writing JSON: `{title, fields, body, bibliography, cards}`, each card `{kind, title, label, fields, body}`, its `label` what `[@label]` in any text refers to it by. Titles, rich text and bodies are Markdown strings, the bibliography is BibTeX, and `null` means absent. The quill publishes the schema of that JSON, so the loop is:

1. Give the model `quill.authoring_schema`, as a tool's input schema or in the prompt.
2. Import its reply with `quill.from_authoring`.
3. Check the document with `quill.validate`. Send any diagnostics back and ask again.
4. Render it, or hand it to a person to finish.

The schema is JSON Schema, draft 2020-12. It carries each field's `description:` from `Quill.yaml`, so write that as the model's instruction for the field.

## The loop in Python

```python
import json
from quillmark import Engine, OutputFormat, Quill, QuillmarkError

quill = Quill.from_path("memo")
schema = quill.authoring_schema        # the tool's input schema

def review(reply: dict):
    """The document, or the diagnostics to send back to the model."""
    try:
        doc = quill.from_authoring(reply)
    except QuillmarkError as e:        # not the document's shape
        return None, [str(d) for d in e.diagnostics]
    diagnostics = quill.validate(doc)
    return (None, diagnostics) if diagnostics else (doc, [])

doc, diagnostics = review(reply)       # reply: the model's tool input, parsed
if diagnostics:
    tool_result = json.dumps(diagnostics)
else:
    Engine().render(quill, doc, OutputFormat.PDF).artifacts[0].save("memo.pdf")
```

JavaScript has the same calls as `quill.authoringSchema`, `quill.fromAuthoring(reply)` and `quill.validate(doc)`. `to_authoring(doc)` (`toAuthoring`) turns a document back into this JSON, to show the model the document as it stands.

In any other language, the [HTTP API](../app/api.md) answers the same loop, and with `api.mcp` on its validate also answers [a link](../app/api.md#hand-a-document-to-a-person) that opens the document for a person to finish.

## What the model gets back

A diagnostic names the field and says what to change:

```json
{"severity": "error", "code": "validation::format_violation", "path": "document.due",
 "message": "`document.due` is not a date.",
 "hint": "A date is `YYYY-MM-DD` or `today`.", "args": {"format": "date"}}
```

A field or card kind the quill does not declare is a warning, and it does not render. The loop above sends warnings back too.

## Limits

- **No field is required.** The schema's `required` lists no field, and one the model leaves out renders as its `default:`, or blank, without a diagnostic. Check that the fields you need are present before you render.
- **Strict structured-output modes** reject the schema as published, because they want every property in `required`. In a copy, list every property there: each one accepts `null`. Drop any keyword the mode does not support, and `validate` still checks the value.
