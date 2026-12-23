# Quillmark CLI

`qmcli`, the command-line interface to [Quillmark](https://github.com/birdorbs/quillmark): renders Markdown with card-yaml blocks through a quill into PDF, SVG, PNG, or Word.

Maintained by [birdorbs](https://github.com/birdorbs).

Quillmark's [stability statement](https://github.com/birdorbs/quillmark#status) says what any release can change and what every release keeps.

## Installation

Each [GitHub Release](https://github.com/birdorbs/quillmark/releases) carries prebuilt binaries for Linux (x86_64, aarch64), macOS (Apple silicon) and Windows (x86_64). With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall), the same binaries install by crate name:

```bash
cargo binstall quillmark-cli
```

From source, which needs a Rust toolchain:

```bash
cargo install quillmark-cli --locked
```

Either route installs the `qmcli` command. `qmcli --version` prints the CLI's version and, in parentheses, the Typst release plates compile against.

## Quick start

```bash
# The quill itself: it loads, and its empty, blank and example documents render
qmcli check my_quill

# Render a document; output defaults to document.pdf
qmcli render my_quill document.md

# Omit the document to render the quill's example; --blank for its blank form
qmcli render my_quill -o preview.docx

# Every diagnostic a document draws; --strict fails on warnings too
qmcli check --strict my_quill document.md

# Pipe the artifact instead of writing a file
qmcli render my_quill document.md -o - | lpr
```

`my_quill` is a quill directory, the one holding `Quill.yaml`. The [Quickstart](https://quillmark.dev/getting-started/quickstart/) builds one.

[quillmark](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli) (`npx quillmark`) is the full CLI: it accepts every `qmcli` invocation with the same exit code, report and files, and adds the verbs that make a quill and run Quillmark App over it: `init`, `adopt`, `pack`, `docs`, `serve` and `build`.

## Commands

`qmcli` has two commands, `render` and `check`. Each takes a quill as its directory, the one holding `Quill.yaml`, or as a `.quill` file. Any other file in its place, a `.typ` file included, is refused with exit `2`.

### render

Render a quill's example, its blank form, or a Markdown document.

```bash
qmcli render [OPTIONS] <QUILL_PATH> [MARKDOWN_FILE]
```

- `<QUILL_PATH>`: the quill's directory, or a `.quill` file.
- `[MARKDOWN_FILE]`: a document whose first `~~~` block names the quill in `$quill:`. Without one, `render` renders the quill's example, or the blank form where the quill declares no example.

Options:

- `-o`, `--output <FILE>`: the file to write; `-` writes to stdout. By default the file lands beside the document with the format's extension (`input.md` → `input.pdf`), else as `<quill name>.<format>` in the working directory. A default inside the quill's directory lands in the quill's `out/`, which is never part of the quill. `-o` names a file, not a directory. An output that is a file the render reads (the document, one of its images, a `--font`, the `.quill`) is refused.
- `-f`, `--format <FORMAT>`: `pdf`, `svg`, `png` or `docx`. The default is the `-o` extension when it names one of these, else `pdf`. A `-f` that disagrees with that extension is refused; an `-o` naming no format (`-o out`) needs `-f`.
- `--blank`: render the blank form, one card per kind with every field at its `default:` or blank. Refused beside a document.
- `--font <FONT_FILE>`: a `.ttf`, `.otf`, `.ttc` or `.otc` font to add, repeatable. The quill's own fonts come first.
- `--today <YYYY-MM-DD>`: the date a `today` field and the plate's `datetime.today()` render as. Default: the local date.
- `--attachments <DIR>`: the directory an image's `src` is read from, a link out of it not followed. Default: the document's directory; the example and the blank form read none.
- `--ppi <PPI>`: pixels per inch for `png`. Default: `144`.
- `--title <TITLE>`: the `pdf` or `docx` document title. Default: the plate's own, else the quill's `description`.
- `--json`: print one [report](#the-json-report) on stdout and nothing else. Refused beside `-o -`.

Each file written prints as its path on stdout, one per line. Warnings and errors go to stderr, so `qmcli render ./my-quill input.md -o - > out.pdf` writes a valid PDF. A warning marks input the page leaves out, such as an undeclared key or text past a field's `max:`.

`render` fetches no package. An import of a `@preview` package the quill does not carry fails, and its hint names `npx quillmark adopt`, which fetches it into the quill's `packages/`.

`svg` and `png` write one file per page: `out.svg` becomes `out-1.svg`, `out-2.svg`, and so on. A render deletes nothing: pages an earlier, longer one left beside its own stay, and stderr names them. `-o -` refuses a multi-page render.

A `png` page is at most 16384 px a side. A page past that at the asked `--ppi` is refused, and the hint names a ppi that fits.

```bash
# The quill's example, to my-quill.pdf
qmcli render ./my-quill

# A document to Word
qmcli render ./my-quill input.md -o input.docx

# The blank form as PNG at 300 ppi
qmcli render ./my-quill --blank -f png --ppi 300

# A document to stdout
qmcli render ./my-quill input.md -o - > output.pdf
```

### check

Check a quill, or documents against a quill's schema. It gives the same verdict as `quillmark check`.

```bash
qmcli check [OPTIONS] <QUILL_PATH> [MARKDOWN_FILE]...
```

- `<QUILL_PATH>`: the quill's directory, or a `.quill` file.
- `[MARKDOWN_FILE]...`: documents to check. Without one, the quill itself is checked.

A quill alone passes when:

- It loads, and its backend's files read: a Typst quill's plate, an acroform quill's `Form.yaml`.
- Its empty document, its blank form and its example each render.
- Its example draws no diagnostic at all, a warning included, since the author wrote its values.

The pass line names the documents covered: `pass  my-quill (empty, blank, example)`. A root `example.md` draws a warning: the quill reads its example from `Quill.yaml`.

A document prints every diagnostic it draws under its path. Without `--regions` its plate does not compile, so `render` reports a plate failure. A document that is missing or fails to parse does not stop the rest.

Options:

- `--strict`: exit `1` on any warning, not only on an error. An undeclared key and a card no kind claims both fail a strict check.
- `--regions`: render each document that drew no error, and list the filled fields no click on the page reaches (`unreachable`) and those only an enclosing field reaches (`coarse`, as `field ← enclosing`). The list never changes the exit code.
- `--json`: print one [report](#the-json-report) on stdout and nothing else.

```bash
# The quill itself
qmcli check ./my-quill

# CI gate: also fail on an undeclared key or a card no kind claims
qmcli check --strict ./my-quill documents/*.md

# Which filled fields a click on the preview cannot reach
qmcli check --regions ./my-quill input.md
```

## The JSON report

Under `--json` either command prints one object on stdout and nothing else, a refused invocation included:

```json
{
  "ok": true,
  "files": ["input.pdf"],
  "diagnostics": [
    { "severity": "warning", "code": "validation::unknown_field", "message": "…", "path": "main.titel", "hint": "…", "args": { "field": "titel" } }
  ]
}
```

`ok` is whether the command succeeded. `files` lists each file written, relative to the working directory. A diagnostic leaves out each member it does not carry:

- `path`: the field, card or body at fault, as `main.date` or `cards.note[0].to`.
- `file`, `line`, `column`: where in a source file. A schema error names a `path` and no line.
- `args`: the values the message quotes, by name. [Diagnostic codes](https://quillmark.dev/reference/diagnostic-codes/#args) lists each code's.

`check` adds `checked`, one entry per document, or one for the quill alone: `what` it is, `ok`, the documents a quill `covered`, its own `diagnostics`, and under `--regions` the `regions` found, `{unreachable: [field], coarse: [{field, coveredBy}]}`. The top-level `diagnostics` holds every entry's.

A release may add a key, so ignore one you do not know. Removing or renaming a key is a breaking change with a migration guide.

`quillmark` prints the same object, and adds `next`, the command to run next, where it has one.

## Exit codes

- `0`: done, and on `--help` and `--version`.
- `1`: the input is wrong: an invalid quill, a parse error, a failed render, a failed `check` (any warning under `--strict`), a file that cannot be read or written.
- `2`: the invocation is wrong: an unknown flag or command, a missing argument, or a value the command refuses, such as `-f odt` or `--blank` beside a document. A removed command or flag exits `2` and names its replacement.

`quillmark` exits with the same code for the same invocation.

## Links


- [Changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md) and [releases](https://github.com/birdorbs/quillmark/releases)

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/birdorbs/quillmark/blob/main/LICENSE).
