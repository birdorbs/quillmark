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
| `GET /healthz` | Whether the render workers are ready |

## A document

A request carries its document in one of three forms:

- **JSON**, with `quill` beside it: `{"quill": "letter", "document": {"fields": {…}, "body": "…"}}`. `fields` holds each field's value, `title` and `body` are Markdown, and `cards` lists any cards in order, each `{kind, title, fields, body}`. `GET /api/quills/{ref}` returns its JSON Schema.
- **Markdown**, which names its own quill in `$quill`. It goes in `document` as a string, or as the whole body under `content-type: text/markdown` with the rest of the request in the query, where `pages` is comma-separated. The query is read only beside a Markdown body: a request key there beside JSON is a `400`.
- **A link** that [validate](#hand-a-document-to-a-person) answered, as a string in `document`, with its images. It stands for the document as it was validated, not for what a person changed since.

```sh
curl -X POST 'localhost:4175/api/render?format=png&pages=0' -H 'content-type: text/markdown' \
  --data-binary @letter.md -o letter.png
```

A quill reference is a name, or a name and a version: `letter`, `letter@1.0`, `letter@1.0.0`.

## Validate

`POST /api/validate` takes `{ document, quill?, attachments? }` and answers `ok`, `pages`, the diagnostics and the document back in both forms, to edit and send again. It runs every check a PDF render does, and takes as long as one. It lists a misspelled field, a missing image, a letter the fonts lack, and the template's own checks, such as milestones that do not add up to the fee.

A document that fails is still a `200`: the answer is the verdict. `ok` is false for an error alone, so read the warnings too; `strict` is for render alone. Each diagnostic carries a stable [code](https://github.com/birdorbs/quillmark/blob/main/prose/references/diagnostic-codes.md), its `path` in the document and a hint.

No field is required, so nothing reports one left blank. Check that the fields you need are filled before you render.

## Render

`POST /api/render` answers the file's bytes. `format` is `pdf`, `docx`, `png` or `svg`, and `pdf` by default. Every key below goes in the JSON request. Under `Accept: application/json` it answers every page as base64 beside the diagnostics. For the blank form, send `{"fields": {}}`; `GET /api/quills/{ref}` returns the example.

| Key | Sets |
|---|---|
| `format` | The output format |
| `pages` | Which PNG or SVG pages, counted from 0, each once |
| `ppi` | Pixels per inch for PNG |
| `strict` | Refuse a document validate warns about |
| `today` | The `YYYY-MM-DD` a `today` date renders as |
| `title` | The PDF or Word document title |
| `attachments` | The images a document names, as base64 under their keys |

Attachments can also ride as multipart, with the JSON in a `request` part and one file part per key.

**Send `strict: true` from a service that builds documents from its own data.** Without it, a misspelled field is a warning: the render succeeds with the field left out, and only the `X-Quillmark-Warnings` header counts it. Under `strict`, any warning validate lists is a `422`. A `docx::` warning, about what Word cannot hold, is listed and refuses nothing.

## Hand a document to a person

With [`api.mcp`](#from-an-assistant) on, `POST /api/validate` also answers a `url` that opens the document in the app, with the images sent beside it, for a person to review, finish and download:

```json
{ "ok": true, "url": "https://forms.example.org/#d=FMTuE9e-WSBXSmQ5dV5AOw", … }
```

The server holds the document in its memory for 24 hours and writes nothing to disk. A restart ends every link, and so does running out of room: links hold 256 MB in all, and the oldest goes first. Behind a load balancer, a link opens only on the server that answered it. Opening a link saves the document in that person's browser, where it stays after the link expires. What they change stays there too.

Anyone who has the link can open the document. A document with errors still gets a `url`; one that does not parse gets none. `url` is built from the address the request reached, or from `X-Forwarded-Host` and `X-Forwarded-Proto` behind a proxy. There is no `url` with [`web.enabled: false`](config.md#the-web-page) or under `serve --watch`.

## From an assistant

Turn on `api.mcp` in `app.yaml`, and `/api/mcp` answers the Model Context Protocol, so an assistant such as Claude fills in a quill for a person:

```yaml
api:
  mcp: true
```

Connect the assistant to `http://localhost:4175/api/mcp`, over Streamable HTTP. It gets three tools, `list_quills`, `get_quill` and `validate_document`, which take and answer what the routes above do. It writes the document, checks it and hands over the link the check answers; the person reads it in the app, changes what they like and downloads the file. Given the link back, the assistant reads and edits the document it sent. There is no tool that renders.

The MCP server has no authentication either, so [Deploy](deploy.mdx#who-can-reach-it) applies to it. An assistant that runs in the cloud reaches only a public address.

## Errors

A failure is `{ ok: false, error: { code, message, hint }, diagnostics }`, and its code opens with `serve::`.

| Status | Means |
|---|---|
| `400` | The request does not fit: no `document`, or `pages` with PDF or Word, or past the last page |
| `403` | A browser page at an origin `api.cors_origins` does not list |
| `404` | No such quill is served, or the link in `document` has expired |
| `405` | A method the route does not take |
| `413` | Past a size limit |
| `415` | The body is neither JSON, Markdown nor multipart |
| `422` | The document does not parse or render, or `strict` refuses its warnings |
| `500` | The engine failed on this document |
| `503` | The queue is full, or the server is stopping; `Retry-After` says when to ask again |
| `504` | Past the render timeout |

## From a browser

A page at another origin calls the API only when `api.cors_origins` in `app.yaml` lists that origin. The API has no authentication and no rate limit of its own: [Deploy](deploy.mdx#who-can-reach-it) covers what goes in front of it.
