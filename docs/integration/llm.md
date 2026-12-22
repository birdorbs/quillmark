---
title: "Fill Documents from an LLM"
description: "Have a language model fill a Quillmark document: hand it the quill's JSON Schema, import its JSON reply, validate it, send the diagnostics back, and render."
---

A model fills a document by writing JSON: `{fields, body, cards}`, each card `{kind, fields, body}`, rich text and the body as Markdown strings, `null` meaning absent. The quill publishes the JSON Schema of that document, so the loop is:

1. Give the model the quill's **authoring schema**, as a tool's input schema or in the prompt.
2. Import its reply with **`from_authoring`**, the JSON twin of `parse`.
3. **`validate`** the document. Send any diagnostics back to the model and ask again.
4. Render, or hand the document to a person to finish.

## The schema

`quill.authoring_schema` (`quill.authoringSchema` in JavaScript) is a JSON Schema, draft 2020-12, of the fields and card kinds `Quill.yaml` declares. It carries each field's `title`, `description`, `default` and `example` (as `examples`), and an `enum`'s choices, so a field's `description:` is the model's instruction for it. It never carries the editor's `ui:` hints ([Quill.yaml Reference](../quills/quill-yaml-reference.md#ui-hints)).

## Python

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
    ...                                # send json.dumps(diagnostics) back as the tool result
else:
    Engine().render(quill, doc, OutputFormat.PDF).artifacts[0].save("memo.pdf")
```

## JavaScript

```javascript
import { init, Engine, isQuillmarkError } from "@quillmark/wasm";

const { Quill } = await init();
const quill = Quill.fromTree(files);   // Map<string, Uint8Array> of the quill directory
const schema = quill.authoringSchema;

function review(reply) {
  let doc;
  try {
    doc = quill.fromAuthoring(reply);
  } catch (e) {
    if (!isQuillmarkError(e)) throw e;
    return { diagnostics: e.diagnostics };
  }
  const diagnostics = quill.validate(doc);
  return diagnostics.length ? { diagnostics } : { doc };
}

const { doc, diagnostics } = review(reply);
if (doc) {
  const result = await new Engine().render(quill, doc, { format: "pdf" });
}
```

`quill.to_authoring(doc)` (`toAuthoring`) turns any document back into this JSON, to show a model the current draft when it revises one.

## What the model gets back

A reply that is not the document's shape, such as `fields` that is not an object, throws `authoring::invalid_shape`, naming the JSON path. A shape that fits imports, and `validate` reports each value that does not:

```json
{"severity": "error", "code": "validation::format_violation", "path": "main.due",
 "message": "field `main.due` does not match expected format `date`. A date is `YYYY-MM-DD` or `today`.",
 "hint": "A date is `YYYY-MM-DD` or `today`.", "args": {"format": "date"}}
```

Each diagnostic has a stable `code` to branch on, a `path` in the document (`main.due`, `cards.action[0].owner`) and, where it has one, a `hint` that says what to change. A field or card kind the quill does not declare is a warning (`validation::unknown_field`, `validation::unknown_card`), so the loop above, which sends back every diagnostic, refuses it too. [Diagnostic Codes](../reference/diagnostic-codes.md) lists every code.

## Over HTTP

[Quillmark App](../app/api.md) answers the same loop for any language:

- `GET /api/quills/{ref}` carries the authoring schema as `schema`.
- `POST /api/validate` with `{"quill": "memo", "document": reply}` answers `ok` and the diagnostics.
- `POST /api/render` renders it. `strict: true` refuses a document that draws any warning.
- `POST /api/link` answers a `url` that opens the document in the web page, for a person to review and finish.

## Limits

- **No field is required.** A quill declares no `required:`, the schema's `required` lists no field, and a field the model leaves out renders blank, or as its `default:`, without a diagnostic. Check the fields your document needs are present before you render.
- **Strict structured-output modes.** A mode that requires every property to appear in `required` rejects the schema as published. Adapt a copy for it: every field, and `fields`, `body` and `cards` themselves, already accepts `null`, so listing each property in `required` accepts the same documents. Rewrite or drop any keyword the mode does not support, such as `format`, `oneOf`, or the `minimum` and `maximum` of a bounded number; `validate` still checks the bounds.
