---
title: "Call the HTTP API"
description: "Validate and render Quillmark documents over HTTP from any language: Quillmark App's HTTP API lists quills, returns each one's JSON Schema, and renders PDF, Word, PNG or SVG."
sidebar:
  label: "Call the HTTP API"
---

Quillmark App answers an HTTP API under `/api`, so code in any language fills in a quill and gets a PDF back. `npx quillmark serve` starts it beside the web page ([Run the app](index.md)).

```sh
curl -X POST localhost:4175/api/render -H 'content-type: application/json' \
  -d '{"quill": "letter", "document": {"fields": {"sender": "Mark Downscott"}}}' -o letter.pdf
```

`GET /api/openapi.json` describes every route and each quill's document, so a generated client has a type per quill.

| Route | Does |
|---|---|
| `GET /api/quills` | Lists every quill served, with its versions, title, description and formats |
| `GET /api/quills/{ref}` | One quill: the JSON Schema of its document, its blank form and its example |
| `POST /api/validate` | Checks a document against its quill and returns the diagnostics |
| `POST /api/render` | Renders a document to PDF, Word, PNG or SVG |
| `POST /api/link` | Makes a link that opens a document in the app |
| `GET /healthz` | Whether the render workers are ready |

## A document

A request carries its document in one of two forms:

- **JSON**, with `quill` beside it: `{"quill": "letter", "document": {"fields": {…}, "body": "…"}}`. `fields` holds each field's value, `body` is Markdown, and `cards` lists any cards in order, each `{kind, fields, body}`. `GET /api/quills/{ref}` returns its JSON Schema.
- **Markdown**, which names its own quill in `$quill`. It goes in `document` as a string, or as the whole body under `content-type: text/markdown` with the rest of the request in the query, where `pages` is comma-separated. The query is read only beside a Markdown body: a request key there beside JSON is a `400`.

```sh
curl -X POST 'localhost:4175/api/render?format=png&pages=0' -H 'content-type: text/markdown' \
  --data-binary @letter.md -o letter.png
```

A quill reference is a name, or a name and a version: `letter`, `letter@1.0`, `letter@1.0.0`.

## Validate

`POST /api/validate` takes `{ document, quill?, strict? }` and answers `ok`, the diagnostics and the document back in canonical form. A document that fails is still a `200`: the answer is the verdict, and under `strict: true` any warning makes `ok` false. Each diagnostic carries a stable [code](https://github.com/birdorbs/quillmark/blob/main/prose/references/diagnostic-codes.md), its `path` in the document and a hint.

**A document that passes validate is not checked in full.** Validate does not render, so what only typesetting finds comes from `/api/render` alone: a missing image (`image::missing`), a letter the fonts lack (`typst::missing_glyph`), and the template's own checks, such as milestones that do not add up to the fee. To check a document before you send it, render it with `strict: true`.

No field is required, so neither route reports one left blank. Check that the fields you need are filled before you render.

## Render

`POST /api/render` answers the file's bytes. `format` is `pdf`, `docx`, `png` or `svg`, and `pdf` by default. Under `Accept: application/json` it answers every page as base64 beside the diagnostics. A request renders one of `document`, `example: true` and `blank: true`.

| Key | Sets |
|---|---|
| `format` | The output format |
| `pages` | Which PNG or SVG pages, counted from 0, each once |
| `ppi` | Pixels per inch for PNG |
| `today` | The `YYYY-MM-DD` a `today` date renders as |
| `title` | The PDF or Word document title |
| `example` | Render the quill's example, in place of a document |
| `blank` | Render the quill's blank form, in place of a document |
| `attachments` | The images a document names, as base64 under their keys |

Attachments can also ride as multipart, with the JSON in a `request` part and one file part per key.

**Send `strict: true` from a service that builds documents from its own data.** Without it, a misspelled field is a warning: the render succeeds with the field left out, and only the `X-Quillmark-Warnings` header counts it. Under `strict`, any warning is a `422`. Many quills draw a warning about their own layout as `docx`, so a strict Word render of one is refused whatever the document holds.

## Hand a document to a person

`POST /api/link` takes a document and answers a `url` that opens it in the app, for a person to review, finish and download:

```sh
curl -X POST localhost:4175/api/link -H 'content-type: application/json' \
  -d '{"quill": "letter", "name": "Offer for J. Doe", "document": {"fields": {"recipient": "J. Doe"}}}'
```

The link carries the whole document in its `#doc=` fragment, so the server stores nothing, and anyone holding the link can read the document. A link carries no images, and what the person changes stays in their browser. Once the document's quill version is no longer served, the link opens it in the newest one, with a note. A document with errors still makes a link. `url` is built from the address the request reached, or from `X-Forwarded-Host` and `X-Forwarded-Proto` behind a proxy. With [`web.enabled: false`](config.md#the-web-page), or under `serve --watch`, the route answers `404`.

## Errors

A failure is `{ ok: false, error: { code, message, hint }, diagnostics }`, and its code opens with `serve::`.

| Status | Means |
|---|---|
| `400` | The request does not fit: no `document`, or `pages` with PDF or Word, or past the last page |
| `403` | A browser page at an origin `api.cors_origins` does not list |
| `404` | No such quill is served |
| `405` | A method the route does not take |
| `413` | Past a size limit |
| `415` | The body is neither JSON, Markdown nor multipart |
| `422` | The document does not parse or render, or drew a warning under `strict` |
| `500` | The engine failed on this document |
| `503` | The queue is full, or the server is stopping; `Retry-After` says when to ask again |
| `504` | Past the render timeout |

## From a browser

A page at another origin calls the API only when `api.cors_origins` in `app.yaml` lists that origin. The API has no authentication and no rate limit of its own: [Deploy](deploy.mdx#who-can-reach-it) covers what goes in front of it.
