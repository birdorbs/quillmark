<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/logo-on-dark.svg">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/logo-on-light.svg" width="88" alt="The Quillmark mark: a Q of three field segments with a pen nib">
</picture>

# Quillmark

[![Crates.io](https://img.shields.io/crates/v/quillmark.svg)](https://crates.io/crates/quillmark)
[![PyPI](https://img.shields.io/pypi/v/quillmark.svg?color=3776AB)](https://pypi.org/project/quillmark/)
[![npm](https://img.shields.io/npm/v/@quillmark/wasm.svg?color=CB3837)](https://www.npmjs.com/package/@quillmark/wasm)
[![CI](https://github.com/birdorbs/quillmark/workflows/CI/badge.svg)](https://github.com/birdorbs/quillmark/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-lightgray.svg)](LICENSE)

Quillmark is a document framework that maps content to layout through a **quill**. Define a document's fields and how they flow into Typst. Your users fill in the document with Markdown, JSON, or the [Svelte editor](https://play.quillmark.dev) and get back validated PDF, SVG, PNG, or Word files.

Have a Typst project? Make it a quill and render it to Word ([more on `adopt`](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#adopting-a-typst-project)):

```bash
npx quillmark adopt main.typ
npx quillmark render -o paper.docx
```

<p>
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/memo-1.png" width="49%" alt="Page 1 of a rendered memorandum: letterhead, addressees, subject, references, numbered paragraphs, and a signature block">
  <img src="https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/memo-2.png" width="49%" alt="Page 2 of the memorandum: an indorsement with an approve or disapprove line and its own signature block">
</p>

Both pages come from [one Markdown file](https://github.com/birdorbs/quillmark/blob/main/docs/assets/gallery/memo.md) and the [`sample_memo`](https://github.com/birdorbs/quillmark/tree/main/crates/fixtures/resources/quills/sample_memo/0.2.0) quill. Its main card, abridged:

```markdown
~~~
$quill: sample_memo
letterhead_title: NORTHWIND REGIONAL AUTHORITY
letterhead_seal: ""
memo_for:
  - ALL DIVISION CHIEFS
subject: Transition to the Records Portal (Suspense 15 Mar 26)
signature_block:
  - JANE Q. DOE
  - Chief, Records Management
date: 2026-02-02
~~~

The Records Portal replaces the shared drive for official records on 1 April 2026.
```

- **Four surfaces, one implementation**: Rust, Python, npm (WebAssembly, with a live preview), and a CLI.
- **Two backends**: Typst typesets new pages; `acroform` fills an existing PDF form.
- **Built for LLMs too**: each quill emits a JSON Schema, and diagnostics carry machine-readable codes and document paths.

[Try it in the browser](https://play.quillmark.dev/), or read [why Quillmark](https://quillmark.dev/getting-started/why/) and when it is the wrong tool. To write your own quill, scaffold one and open it in studio, a form beside the live page ([Creating Quills](https://quillmark.dev/quills/creating-quills/)):

```bash
npx quillmark@latest init letter
cd letter && npx quillmark studio --open
```

[TongueToQuill](https://tonguetoquill.com) produces Air and Space Force correspondence with Quillmark. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Status

Quillmark is pre-1.0. It promises process, not formats:

- **Anything can change.** `Quill.yaml`, the document Markdown and every API can change in any release.
- **Every breaking release ships a migration guide.** Each [guide](https://github.com/birdorbs/quillmark/blob/main/docs/migrations/index.md) covers one version step, and a crossing of several works through them in order.
- **A stored document migrates forward on read.** A document saved as [versioned JSON](https://quillmark.dev/integration/persistence/) carries a version tag, and later releases migrate every supported past tag forward on read. A release that stops reading a tag says so in its guide, with how to rewrite the row before upgrading.
- **A released quill version keeps meaning what it meant.** A change to a quill ships as a new version, bumped by what it costs a document already stored against it ([Quill Versioning](https://quillmark.dev/quills/versioning/)), so every patch in a `MAJOR.MINOR` series reads the documents an earlier patch stored, unchanged.

## Install

```bash
cargo add quillmark          # Rust
pip install quillmark        # Python
npm install @quillmark/wasm  # JavaScript
```

The [user guide](https://quillmark.dev/) covers each binding; the Rust API is on [docs.rs](https://docs.rs/quillmark). Release notes are in the [changelog](CHANGELOG.md).

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md). Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).
