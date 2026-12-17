---
title: "The HTTP API"
description: "Validate and render Quillmark documents over HTTP from any language: Quillmark App's REST API lists quills, returns each one's JSON Schema, and renders PDF, Word, PNG or SVG."
sidebar:
  label: "The HTTP API"
---

Quillmark App answers a REST API under `/api`, so code in any language validates and renders documents with an HTTP call. `npx quillmark serve` starts it beside the web page ([Run the app](index.md)).

```sh
curl -X POST localhost:4175/api/render -H 'content-type: application/json' \
  -d '{"quill": "letter", "document": {"fields": {"subject": "Hello"}}}' -o letter.pdf
```

`GET /api/openapi.json` describes every route, with each quill's document schema as a component named after the quill, so a generated client has a type per quill.

| Route | Does |
|---|---|
| `GET /api/quills` | Lists every quill served, with its versions, title, description and formats |
| `GET /api/quills/{ref}` | One quill: the JSON Schema of its document, its blank form and its example |
| `POST /api/validate` | Holds a document to its quill and returns the diagnostics |
| `POST /api/render` | Renders a document to PDF, Word, PNG or SVG |
| `POST /api/link` | Makes a link that opens a document in the web page |
| `GET /healthz` | Whether the render workers are ready |

## A document

A request carries its document in one of two forms:

- **JSON**, with `quill` beside it: `{"quill": "letter", "document": {"fields": {…}, "body": "…"}}`. `fields` holds each field's value, `body` is Markdown, and `cards` lists any cards in order, each `{kind, fields, body}`. `GET /api/quills/{ref}` returns its JSON Schema.
- **Markdown**, which names its own quill in `$quill`. It goes in `document` as a string, or as the whole body under `content-type: text/markdown` with the rest of the request in the query, where `pages` is comma-separated.

```sh
curl -X POST 'localhost:4175/api/render?format=png&pages=0' -H 'content-type: text/markdown' \
  --data-binary @letter.md -o letter.png
```

A quill reference is a name, or a name and a version: `letter`, `letter@1.0`, `letter@1.0.0`.

## Validate

`POST /api/validate` takes `{ document, quill?, strict? }` and answers `ok`, the diagnostics and the document back in canonical form. A document that fails is still a `200`: the answer is the verdict, and under `strict: true` any warning makes `ok` false. Each diagnostic carries its code, its `path` in the document and a hint, as [Diagnostic codes](../reference/diagnostic-codes.md) lists. The quill's own diagnostics, which only its author can fix, are `quillmark check`'s to print.

Validate holds the document to its schema and does not render it. A warning only typesetting finds, such as a missing image (`image::missing`) or a page that falls short of PDF/UA (`typst::pdf_ua`), comes from `/api/render` alone, so a document can pass a strict validate and still draw a `422` from a strict render.

## Render

`POST /api/render` answers the file's bytes. `format` is `pdf`, `docx`, `png` or `svg`, and `pdf` by default. Under `Accept: application/json` it answers every page as base64 beside the diagnostics.

| Key | Sets |
|---|---|
| `format` | The output format |
| `pages` | Which PNG or SVG pages, counted from 0, each once |
| `ppi` | Pixels per inch for PNG |
| `today` | The `YYYY-MM-DD` a `today` date renders as |
| `title` | The PDF or Word document title |
| `blank` | Render the quill's blank form, with no document |
| `attachments` | The images a document names, as base64 under their keys |

Attachments can also ride as multipart, with the JSON in a `request` part and one file part per key. Those the document does not name are dropped before the render.

A misspelled field is a warning, so the render succeeds with the field left out, and `X-Quillmark-Warnings` counts the warnings; a page at a listed origin can read it and `Content-Disposition`. A service that builds documents from its own data should send `strict: true`, which refuses any warning with a `422`, so a renamed field fails loudly.

## Hand a document to a person

`POST /api/link` takes a document and answers a `url` that opens it in the web page, for a person to review, finish and download:

```sh
curl -X POST localhost:4175/api/link -H 'content-type: application/json' \
  -d '{"quill": "letter", "name": "Offer for J. Doe", "document": {"fields": {"subject": "Offer"}}}'
```

The link carries the whole document in its `#doc=` fragment, which a browser never sends, so the server stores nothing, and the link works as long as the document's quill version is served. `url` is built from the address the request reached, or from `X-Forwarded-Host` and `X-Forwarded-Proto`, and `fragment` alone goes after the app's root where callers reach it elsewhere. A document with errors still makes a link, since the person opening it is the one who finishes it. With `web.enabled: false` there is no page to open, and the route answers `404`. This is the hand-off between a service that drafts and a person who signs off.

## Errors

A failure is `{ ok: false, error: { code, message, hint }, diagnostics }`, and its code opens with `serve::`.

| Status | Means |
|---|---|
| `400` | The request does not fit; `pages` with PDF or Word, empty, repeated or past the last page is `serve::pages_invalid` |
| `403` | A browser page at an origin `api.cors_origins` does not list |
| `404` | No such quill is served |
| `405` | A method the route does not take, with `Allow`; every `GET` also answers `HEAD` |
| `413` | Past a size limit |
| `415` | The body is neither JSON, Markdown nor multipart |
| `422` | The document does not parse or render, or drew a warning under `strict` |
| `500` | The engine failed on this document (`serve::engine_trapped`); the app replaces the worker that ran it |
| `503` | The queue is full; `Retry-After` says when to ask again |
| `504` | Past the render timeout |

## From a browser

A page at another origin calls the API only when `api.cors_origins` in `app.yaml` lists that origin. The API has no authentication and no rate limit of its own: [Deploy](deploy.mdx#who-can-reach-it) covers what goes in front of it.
