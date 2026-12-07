---
title: "CLI Reference"
description: "Install the Quillmark CLI and render and check quills and documents from the command line or CI: both commands, every flag, the JSON report and the exit codes."
---

Command-line interface for Quillmark rendering.

## Installation

Each [GitHub Release](https://github.com/birdorbs/quillmark/releases) carries
prebuilt binaries for Linux (x86_64, aarch64), macOS (Apple silicon) and
Windows (x86_64). With
[cargo-binstall](https://github.com/cargo-bins/cargo-binstall), the same
binaries install by crate name:

```bash
cargo binstall quillmark-cli
```

From source, which needs a Rust toolchain:

```bash
cargo install quillmark-cli --locked
```

`quillmark-cli --version` prints the CLI's version and, in parentheses, the Typst release plates compile against.

## Commands

The native CLI has two commands, `render` and `check`. [quillmark](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli) (`npx quillmark`) is the full CLI: it accepts every `quillmark-cli` invocation with the same exit code, report and files, and adds the authoring tools (`init`, `adopt`, `studio`, `pack`, `build`, `preview`, `docs`). `quillmark-cli --help` says so.

Each command takes a quill as its directory, the one holding `Quill.yaml`, or as a `.quill` bundle. Any other file in its place, a `.typ` file included, is refused with exit `2`.

### render

Render a quill's example, its blank form, or a Markdown document.

```bash
quillmark-cli render [OPTIONS] <QUILL_PATH> [MARKDOWN_FILE]
```

**Arguments:**

- `<QUILL_PATH>`: Path to quill directory, or to a `.quill` bundle
- `[MARKDOWN_FILE]`: A Markdown document opening with a `~~~` block whose `$quill:` key names the quill. Without one, `render` renders the quill's example, the document its fields' `example:` values and its kinds' `body.example` make, and the blank form where the quill declares no example.

**Options:**

- `-o <FILE>` / `--output <FILE>`: The file to write; `-` writes to stdout. Default: beside the document with the format's extension (`input.md` → `input.pdf`), else `<quill name>.<format>` in the working directory; a default that falls inside the quill directory lands in the quill's `out/` instead, which is never part of the quill. `-o` names a file: a directory is refused.
- `-f <FORMAT>` / `--format <FORMAT>`: `pdf`, `svg`, `png` or `docx` (default: the `-o` extension when it names one of these, else `pdf`). A `-f` that disagrees with such an extension is refused (`-f png -o out.pdf`); an `-o` naming no format (`-o out.odt`, `-o out`) needs `-f`, and is then written as given.
- `--blank`: Render the blank form, one card per kind with every field at its `default:` or blank, rather than the example. Refused beside a document.
- `--font <FONT_FILE>`: A font file for the engine's font library, repeatable: what an app supplies as its own fonts. Each is a `.ttf`, `.otf`, `.ttc` or `.otc`; any other fails with `engine::font_unsupported`. A render reads the quill's own fonts before these.
- `--today <YYYY-MM-DD>`: The render date: what a `today` date field and a plate's `datetime.today()` render as (default: the local date)
- `--attachments <DIR>`: The directory an image's `src` names a file in (default: the named document's directory; the example and the blank form read none). A `src` is an attachment key, a relative path, and is read as the file at that path inside it, a link out of it not followed. A `src` that is no key warns `image::invalid_key`, and one read from no file draws nothing and warns `image::missing`, its hint naming the directory.
- `--ppi <PPI>`: Pixels per inch for `png` output (default: `144`); `pdf`, `svg` and `docx` ignore it
- `--title <TITLE>`: The `pdf` and `docx` document title (default: the plate's own, else the quill's `description`); `png` and `svg` ignore it
- `--json`: Print one [report](#the-json-report) on stdout and nothing else. Refused beside `-o -`, which owns stdout.

**Output:** each file written prints as its path, one per line, on stdout. Warnings and errors go to stderr, so `quillmark-cli render ./my-quill input.md -o - > out.pdf` writes a valid PDF.

**Warnings:** `render` prints the parse warnings, then each warning for input the page leaves out — an undeclared key (`validation::unknown_field`), a card no kind claims, a body on a card whose kind declares no `body:`, a stranded variant cell, elements or characters past `max:` — then the backend's. A render that fails prints its warnings ahead of its errors, among them the backend's from loading the quill, which a failed compile still carries. Those explain an error naming only a missing package: a package skipped for its manifest warns `typst::package_manifest`, and an import of it fails as `typst::package_not_found`.

An import of a `@preview` package the quill does not vendor fails as `typst::package_not_found`, and its hint names `npx quillmark adopt`, which fetches it into the quill's `packages/`. `render` fetches nothing itself.

**Pages:** `svg` and `png` render one artifact per page. A multi-page document writes one numbered file per page — `out.svg` becomes `out-1.svg`, `out-2.svg`, … — so no unnumbered file claims to be the whole document. A render to the same `-o` removes the files an earlier one wrote that it did not: the unnumbered `out.svg` when it writes pages, and the numbered pages above its own count, up to the first number that is not a file. `-o -` carries one artifact and refuses a multi-page render.

**Long pages:** a `png` page is at most 16384 px a side, so a page whose long side passes it at the asked `--ppi` is refused (`backend::invalid_raster_scale`), and the hint names a ppi that fits: a page 9000 pt long fits at `--ppi 131`. `pdf` and `svg` have no pixel ceiling.

**Examples:**

```bash
# The quill's example, to my-quill.pdf
quillmark-cli render ./my-quill

# A document to Word
quillmark-cli render ./my-quill input.md -o input.docx

# The blank form as PNG at 300 ppi
quillmark-cli render ./my-quill --blank -f png --ppi 300

# A document to stdout
quillmark-cli render ./my-quill input.md -o - > output.pdf
```

### check

Check a quill, or documents against a quill's schema. `check` and npm `quillmark`'s `check` report one verdict, `Engine::check` in Rust.

```bash
quillmark-cli check [OPTIONS] <QUILL_PATH> [MARKDOWN_FILE]...
```

**Arguments:**

- `<QUILL_PATH>`: Path to quill directory, or to a `.quill` bundle
- `[MARKDOWN_FILE]...`: Documents to check. Without one, the quill itself is checked.

**A quill alone** is checked in four steps:

- It loads, with its load warnings, and its backend's own files are read: a Typst quill's plate, an acroform quill's `Form.yaml`.
- The empty document, the blank form and the example, where the quill declares one, each render in the backend's first format. One that does not render, or renders nothing, fails as `check::document_failed`, beside its own diagnostics.
- Every diagnostic on the example is an error, a warning included, since its values are the author's own. They follow a `check::example_not_clean` that counts them.
- A root `example.md` warns `check::example_file_ignored`, since a quill reads its example from `Quill.yaml`.

The pass line names the documents covered: `pass  my-quill (empty, blank, example)`.

**Documents** each print every diagnostic they draw under their path: parse warnings, then every `validation::*` diagnostic. Without `--regions` the plate does not compile, so a plate failure is `render`'s to report. A document that is missing or unreadable draws `check::unreadable_document`, one that fails to parse draws its parse error, and neither stops the rest.

**Options:**

- `--strict`: Exit `1` on any warning, not only on an error. An undeclared key and a card no kind claims both fail a strict check.
- `--regions`: Render each document that drew no error and print, under its path, the filled fields no click on the page reaches (`unreachable`) and those only an enclosing field's region reaches (`coarse`, as `field ← enclosing`). The report never changes the exit code: a quill may leave a field such as a font size unprinted on purpose.
- `--json`: Print one [report](#the-json-report) on stdout and nothing else

**Examples:**

```bash
# The quill itself: loads, and its empty, blank and example documents render
quillmark-cli check ./my-quill

# CI gate: fail on anything unread (an undeclared key, a card no kind claims)
quillmark-cli check --strict ./my-quill documents/*.md

# Which filled fields a click on the preview cannot reach
quillmark-cli check --regions ./my-quill input.md
```

## The JSON report

Under `--json` either command prints one object on stdout and nothing else, a refused invocation included:

```json
{
  "ok": true,
  "files": ["input.pdf"],
  "diagnostics": [
    { "severity": "warning", "code": "validation::unknown_field", "message": "…", "file": "input.md", "line": 3, "col": 1, "hint": "…" }
  ]
}
```

`ok` is whether the command succeeded, the exit code's `0`. `files` lists each file written, relative to the working directory. A diagnostic leaves out each of `code`, `file`, `line`, `col` and `hint` it does not carry. npm `quillmark` prints the same object, and adds `next`, the command to run next, where it has one.

## Removed commands

A removed command exits `2` and names its replacement:

| Command | Instead |
| --- | --- |
| `quillmark-cli validate <quill>` | `quillmark-cli check <quill>` |
| `quillmark-cli schema <quill>`, `quillmark-cli info <quill>` | `quill.schema` in `@quillmark/wasm` on npm or `quillmark` on PyPI |
| `quillmark-cli pack <quill>` | `quill.toBundle()` in `@quillmark/wasm` on npm |
| `quillmark-cli workspace <quill>` | `typstWorkspace(engine, quill, doc)` in `@quillmark/wasm` on npm |

`render` refuses `--stdout` (give `-o -`), `--quiet` (`--json` prints the report alone) and `--output-data` (`Quill::compile_data` in Rust, `quill.compileData` in `@quillmark/wasm`), each naming its replacement.

## Exit Codes

- `0`: done, and on `--help` and `--version`
- `1`: the thing is wrong — an invalid quill, a parse error, a failed render, a failed `check` (any warning under `--strict`), a file that cannot be read or written
- `2`: the invocation is wrong — an unknown flag or command, a missing argument, a value the command refuses (`-f odt`, a `-f` that disagrees with `-o`, `-o` naming a directory, `--blank` beside a document), or a removed command or flag

The same invocation exits with the same code under npm `quillmark`.
