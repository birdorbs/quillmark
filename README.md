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

Quillmark is a document framework that maps content to layout. Define a document's fields once, in a quill, and how they flow into Typst. Your users fill it in with Markdown, JSON, or the [Svelte editor](https://play.quillmark.dev). They get back a PDF, SVG, PNG, or Word file.

Only need Word from Typst? [`qmdocx paper.typ`](#typst-to-word) converts any Typst project, with no quill.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-dark.png">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png" alt="Left: the invoice quill's Quill.yaml declaring typed line items and a status enum whose paid variant carries a paid_on date, then the Markdown a writer submits, then the validation error a quantity of 'six' raises. Right: the rendered invoice, its line amounts, total, due date and PAID stamp computed by the plate.">
</picture>

The [`invoice`](https://github.com/birdorbs/quillmark/tree/main/crates/fixtures/resources/quills/invoice/0.1.0) quill renders [this Markdown file](https://github.com/birdorbs/quillmark/blob/main/docs/assets/gallery/invoice.md). Its plate computes every line amount, the tax, the total, the due date from the payment terms, and the stamp from the status. A value of the wrong type stops at validation, naming the field it was written in.

- **One implementation** for Rust, Python, JavaScript (WebAssembly), and a CLI.
- **Two backends**: Typst typesets new pages; `acroform` fills an existing PDF form.

[Try it in the browser](https://play.quillmark.dev/) or read [why Quillmark](https://quillmark.dev/getting-started/why/). To write your own quill ([Creating Quills](https://quillmark.dev/quills/creating-quills/)):

```bash
npx quillmark@latest init letter
cd letter && npx quillmark studio --open
```

Already have a Typst project? `npx quillmark adopt main.typ` makes it a quill ([Adopting a Typst project](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#adopting-a-typst-project)).

## Typst to Word

<img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/typst-to-word.png" alt="Left: page 1 of Typst's charged-ieee paper template as the PDF Typst compiles. Right: the same page open in Microsoft Word as the .docx qmdocx writes, in the same two columns with its headings, equation and figure.">

`qmdocx` converts any Typst project to a `.docx` that Word edits as its own: heading styles, numbered lists, tables, footnotes, editable equations, and page numbers as fields.

```sh
brew install birdorbs/tap/qmdocx
qmdocx paper.typ
```

[Convert Typst to Word](https://quillmark.dev/getting-started/typst-to-word/) has the install scripts for macOS, Linux and Windows. The export is the [`quillmark-docx`](https://crates.io/crates/quillmark-docx) crate, which a Rust program calls on a document it compiled itself, and [typst-to-word-bench](https://github.com/birdorbs/typst-to-word-bench) compares it with other converters on the same projects.

## Status

Quillmark is pre-1.0:

- **Anything can change.** `Quill.yaml`, the document Markdown and every API can change in any release.
- **Breaking releases ship a [migration guide](https://github.com/birdorbs/quillmark/blob/main/docs/migrations/index.md)**, one per version step.
- **Stored documents migrate forward.** A document saved as [versioned JSON](https://quillmark.dev/integration/persistence/) carries a version tag that later releases read and migrate. A release that drops a tag says so in its guide, with how to rewrite stored documents first.
- **Released quill versions don't change.** A change to a quill ships as a new version, and a document pinned to `1.2` keeps rendering on every `1.2.x` patch ([Quill Versioning](https://quillmark.dev/quills/versioning/)).

## Install

```bash
cargo add quillmark          # Rust
pip install quillmark        # Python
npm install @quillmark/wasm  # JavaScript
```

Docs: [user guide](https://quillmark.dev/), [Rust API](https://docs.rs/quillmark), [changelog](CHANGELOG.md).

Give us a star if this was useful: https://github.com/birdorbs/quillmark

## Used by

[TongueToQuill](https://tonguetoquill.com) produces Air and Space Force correspondence with Quillmark. The memorandum below is the [`sample_memo`](https://github.com/birdorbs/quillmark/tree/main/crates/fixtures/resources/quills/sample_memo/0.2.0) quill rendering [one Markdown file](https://github.com/birdorbs/quillmark/blob/main/docs/assets/gallery/memo.md). Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

<p>
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/memo-1.png" width="49%" alt="Page 1 of a rendered memorandum: letterhead, addressees, subject, references, numbered paragraphs, and a signature block">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/memo-2.png" width="49%" alt="Page 2 of the memorandum: an indorsement with an approve or disapprove line and its own signature block">
</p>

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md). Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).
