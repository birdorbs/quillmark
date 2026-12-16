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

Quillmark is a document framework that maps content to layout. A quill defines a document's fields and how they flow into Typst. Your users fill them in with Markdown, JSON, or the [Svelte editor](https://play.quillmark.dev), and get back a PDF, SVG, PNG, or Word file.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-dark.png">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png" alt="Left: the invoice quill's Quill.yaml declaring typed line items and a status enum whose paid variant carries a paid_on date, then the Markdown a writer submits, then the validation error a quantity of 'six' raises. Right: the rendered invoice, its line amounts, total, due date and PAID stamp computed by the plate.">
</picture>

The [`invoice`](https://github.com/birdorbs/quillmark/tree/main/crates/fixtures/resources/quills/invoice/0.1.0) quill renders [this Markdown file](https://github.com/birdorbs/quillmark/blob/main/docs/assets/gallery/invoice.md). Its Typst plate computes the line amounts, tax, total, due date and stamp. A value of the wrong type fails validation with an error that names the field.

- **One implementation** for Rust, Python, JavaScript (WebAssembly), and a CLI.
- **Two backends**: Typst typesets new pages; `acroform` fills an existing PDF form.
- **Typst to Word**: [`qmdocx`](https://quillmark.dev/typst-to-word/) converts any Typst document; try it in the browser on the same page.
- **Offline Rendering**: Backends run locally in the browser via WASM. More privacy and less server costs.

[Try it in the browser](https://play.quillmark.dev/) or read [why Quillmark](https://quillmark.dev/getting-started/why/). To [write your own quill](https://quillmark.dev/quills/creating-quills/), run:

```bash
npx quillmark@latest init letter
cd letter && npx quillmark serve --watch --open
```

`npx quillmark adopt main.typ` [makes a quill from an existing Typst project](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#adopting-a-typst-project).

## Install

```bash
cargo add quillmark          # Rust
pip install quillmark        # Python
npm install @quillmark/wasm  # JavaScript
```

The `quillmark` CLI, the Svelte editor and the other JavaScript packages live in [birdorbs/quillmark-js](https://github.com/birdorbs/quillmark-js).

Docs: [user guide](https://quillmark.dev/), [Rust API](https://docs.rs/quillmark), [changelog](CHANGELOG.md).

Give us a star if it's useful: https://github.com/birdorbs/quillmark

## Used by

[TongueToQuill](https://tonguetoquill.com) produces Air and Space Force correspondence with Quillmark: 150K real-world documents exported for over 65K government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Status

Quillmark is pre-1.0: `Quill.yaml`, the document Markdown and every API can change in any release.

- A breaking release ships a [migration guide](https://github.com/birdorbs/quillmark/blob/main/docs/migrations/index.md).
- A document stored as [versioned JSON](https://quillmark.dev/integration/persistence/) migrates forward on read, but the stored format is guaranteed only from 1.0. Until then a release that changes it or drops an old version says so in its guide and explains how to rewrite stored documents before upgrading.
- A released quill version never changes, and a document pinned to `1.2` keeps rendering on every `1.2.x` patch ([Quill Versioning](https://quillmark.dev/quills/versioning/)).

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md). Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).
