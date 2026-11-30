---
description: "quillmark reports every parse, validation, quill and render failure as a Diagnostic with a namespaced code, severity and document path. Route on the code."
---

# Errors and Warnings

Every failure (parse, validation, quill config, backend compile) travels as a **`Diagnostic`**, and each binding raises a single error type that always carries a non-empty `diagnostics` list. Consumers route on a diagnostic's namespaced `code`, never on an exception subclass.

One thing never reaches a diagnostic: an argument the binding cannot convert at all. Python raises `ValueError` for a non-finite float, an int past 64 bits, a value whose type has no JSON form, or a malformed `path` sequence — core never sees the call.

## The Diagnostic shape

| Field | Meaning |
|---|---|
| `severity` | `Error` (blocks its stage) or `Warning` (never blocks): `Severity.ERROR` / `Severity.WARNING` in Python, `"error"` / `"warning"` in JavaScript |
| `code` | Namespaced id; e.g. `parse::missing_quill`, `validation::type_mismatch`, `quill::version_mismatch`: the machine-routable identity |
| `message` | Human-readable text |
| `location` | Optional text anchor: `file`, `line` (1-based), `column` |
| `path` | Optional document-model anchor: `main.recipient`, `cards.indorsement[0].author` (the document's first card, an `indorsement`; [card numbering](../quills/editor-regions.md#the-address-an-app-reads)) |
| `hint` | Optional actionable suggestion |

`location` (where in the source text) and `path` (which field in the model) are independent and may co-exist.

## Catching errors

=== "Python"

    ```python
    from quillmark import Engine, OutputFormat, QuillmarkError

    engine = Engine()
    try:
        result = engine.render(quill, doc, OutputFormat.PDF)
    except QuillmarkError as exc:
        for d in exc.diagnostics:            # always non-empty
            print(d.severity, d.code, d.message)
            if d.path:
                print("  at", d.path)
    ```

=== "JavaScript"

    ```javascript
    import { isQuillmarkError } from "@quillmark/wasm";

    try {
      const result = await engine.render(quill, doc, { format: "pdf" });
    } catch (err) {
      if (!isQuillmarkError(err)) throw err;
      for (const d of err.diagnostics) {     // always non-empty
        console.error(d.severity, d.code, d.message);
      }
    }
    ```

A multi-problem stage (validation, quill config, backend compile) reports **every** problem in one pass, so `diagnostics` may carry several entries; `diagnostics[0]` is the primary, and an error. A `Warning` after the errors is one raised before the failure that can explain it ([below](#warnings-vs-errors)). The error's `message` follows a count-based rule: the primary message for one error, `"<N> error(s): <first message>"` for more, warnings not counted.

## Codes, not types

The `code` namespaces are the routing surface:

`parse::*` · `validation::*` · `quill::*` · `edit::*` (mutators) · `conform::*` (`Quill::conform` warnings) · `typst::*` · `acroform::*` · `pdf::*` (the AcroForm stamping spine both PDF-producing backends share) · `backend::*` · `engine::*` · `cli::*` · `runtime::*` (the JavaScript runtime).

[Diagnostic Codes](../reference/diagnostic-codes.md) lists every code.

A well-formed document paired with the wrong quill fails as `quill::name_mismatch` or `quill::version_mismatch` ([Versioning](../quills/versioning.md)). The codes carry no detail of their own: which file was missing or which value was wrong is in `message`, `path` and `args`.

## Warnings vs errors

An `Error` blocks the stage that emits it and a `Warning` never does. There is no lint level and no promotion of warnings to errors. Warnings arrive on four channels:

- **Parse warnings** sit on the parsed document, `doc.warnings`: a `~~~` opener missing its blank line, or Markdown the content cannot carry (`parse::dropped_construct`). A typed write or a revise returns its own in its receipt.
- **Validation warnings** come from `quill.validate(doc)`. An `Error` there is input quillmark cannot read as written, such as a value that is not its field's type, and the render fails. A `Warning` is input no declaration claims, such as an undeclared key or card kind, and the document renders without it. A field the document leaves unanswered draws no diagnostic: it renders its `default:`, else its blank.
- **Load and compile warnings** sit on `result.warnings`: what the backend skipped loading the quill, then font fallback, overfull pages and the like. A failed compile carries the load warnings in the error's `diagnostics`, after its errors.
- **`backend::declined_construct`** is a construct the backend typesets nothing for, such as a Markdown image in a `richtext` field. `quill.validate(doc)` returns it before any render.

A one-shot render carries the validation warnings on `result.warnings` too. A live session's warnings do not, so an editor reads `quill.validate(doc)` beside them.

A successful render returns artifacts **and** a `warnings` list, so inspect it even on success.

Every code, and the args each carries: [Diagnostic codes](../reference/diagnostic-codes.md). The rules behind them: [quillmark invariants § Diagnostics](https://github.com/birdorbs/quillmark/blob/main/prose/INVARIANTS.md#diagnostics).
