<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/logo-on-dark.svg">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/logo-on-light.svg" width="88" alt="The Quillmark mark: a Q of three field segments with a pen nib">
</picture>

# Quillmark

[![Crates.io](https://img.shields.io/crates/v/quillmark.svg)](https://crates.io/crates/quillmark)
[![PyPI](https://img.shields.io/pypi/v/quillmark.svg?color=3776AB)](https://pypi.org/project/quillmark/)
[![npm](https://img.shields.io/npm/v/@quillmark/wasm.svg?color=CB3837)](https://www.npmjs.com/package/@quillmark/wasm)
[![CI](https://github.com/birdorbs/quillmark/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/birdorbs/quillmark/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-lightgray.svg)](LICENSE)

Quillmark turns a document template into a form people fill in, and renders what they enter as a PDF or Word file. The template is a **quill**: the fields a document has, and a layout that prints them, written in [Typst](https://typst.app) or laid over an existing PDF form. A document fills in the fields, from the form, from Markdown or from your code.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-dark.png">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png" alt="Left: the invoice quill's Quill.yaml declaring typed line items and a status enum whose paid variant carries a paid_on date, then the Markdown a writer submits, then the validation error a quantity of 'six' raises. Right: the rendered invoice, its line amounts, total, due date and PAID stamp computed by the plate.">
</picture>

This is the [`invoice`](https://github.com/birdorbs/quillmark/tree/main/crates/fixtures/resources/quills/invoice/0.1.0) quill rendering [a Markdown file](https://github.com/birdorbs/quillmark/blob/main/docs/assets/gallery/invoice.md). The layout computes the amounts, tax, total and due date. A value of the wrong type fails with an error that names the field.

## Try it

Open the [playground](https://play.quillmark.dev/), or start a template of your own with Node 22 or later:

```bash
npx quillmark@latest init letter
cd letter && npx quillmark serve --watch --open
```

That opens a letter's form beside its page. The [Quickstart](https://quillmark.dev/getting-started/quickstart/) goes on from there, and [Why Quillmark](https://quillmark.dev/getting-started/why/) says when to use it and when not to.

## Packages

| To | Use |
|---|---|
| Write a quill, run its form as a web app, or render over HTTP | [`npx quillmark`](https://www.npmjs.com/package/quillmark) |
| Render from Python | [`pip install quillmark`](https://pypi.org/project/quillmark/) |
| Render from JavaScript, in Node or the browser | [`npm install @quillmark/wasm`](https://www.npmjs.com/package/@quillmark/wasm) |
| Render from Rust | [`cargo add quillmark`](https://docs.rs/quillmark) |
| Put the form and live page in a Svelte app | [`@quillmark/svelte`](https://quillmark.dev/embed/editor/) |
| Convert a Typst document to Word | [`qmdocx`](https://quillmark.dev/typst-to-word/) |

Rendering runs where you call it, the browser included: there is no hosted service. The `quillmark` tool and the Svelte packages are developed in [birdorbs/quillmark-js](https://github.com/birdorbs/quillmark-js). To render from a terminal without Node, use [`qmcli`](crates/bindings/cli). To export Word from your own Typst program, use [`quillmark-docx`](https://docs.rs/quillmark-docx). The other crates here are internal.

The guides are at [quillmark.dev](https://quillmark.dev/), and [llms.txt](https://quillmark.dev/llms.txt) indexes them for agents. [Render from Code](https://quillmark.dev/integration/) has a first render in each language.

## Used by

[TongueToQuill](https://tonguetoquill.com): 150K+ real-world documents exported for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Status

Quillmark is pre-1.0: `Quill.yaml`, the document Markdown and every API can change in any release. `quillmark-docx` is versioned on its own and is past 1.0.

- A breaking release ships a [migration guide](https://github.com/birdorbs/quillmark/blob/main/docs/migrations/index.md), and the [changelog](CHANGELOG.md) lists every change.
- A document stored as [versioned JSON](https://quillmark.dev/integration/#store-documents) migrates forward on read. The format is guaranteed only from 1.0.
- A released quill version never changes, and a document pinned to `1.2` keeps rendering on every `1.2.x` patch ([Quill Versioning](https://quillmark.dev/quills/versioning/)).

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md). Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Give us a star if it's useful.
