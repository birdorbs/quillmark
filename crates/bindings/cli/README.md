# qmcli

`qmcli` renders and checks [Quillmark](https://quillmark.dev/) documents from one native binary, with no Node. It takes a quill, a document template, and a Markdown document that fills in its fields, and writes a PDF, Word, PNG or SVG file.

Most people want [`npx quillmark`](https://www.npmjs.com/package/quillmark) instead. It takes the same `render` and `check` commands with the same report, and also makes quills and runs their form as a web app.

## Install

Each [release](https://github.com/birdorbs/quillmark/releases) carries binaries for Linux (x86_64, aarch64), macOS (Apple silicon) and Windows (x86_64). Cargo installs it too:

```bash
cargo binstall quillmark-cli          # the prebuilt binary
cargo install quillmark-cli --locked  # from source
```

## Use

```bash
qmcli render my_quill document.md                # writes document.pdf
qmcli render my_quill document.md -o letter.docx # .svg and .png work too
qmcli render my_quill document.md -o - | lpr     # to stdout
qmcli render my_quill                            # the quill's example
qmcli render my_quill --blank                    # its blank form
qmcli check my_quill                             # does the quill render?
qmcli check --strict my_quill documents/*.md     # do these documents fit it?
```

`my_quill` is a quill's directory, the one holding `Quill.yaml`, or a `.quill` file. The first `~~~` block of a document names its quill ([Writing a Document](https://quillmark.dev/authoring/markdown-syntax/)). `qmcli render --help` and `qmcli check --help` list every option.

- Each file written prints as its path on stdout. Warnings and errors go to stderr.
- `svg` and `png` write one file per page, as `out-1.svg`, `out-2.svg`. A render deletes nothing, so pages from an earlier, longer one stay.
- An image in a document is read from the document's directory, or from `--attachments`.
- `check` on a document reads its fields and does not lay out its page, so render it to see a layout failure.
- `check` on a quill fails on any error, and on any warning its example draws. `--strict` fails on every warning, such as a field the quill does not declare.
- `render` downloads nothing. `npx quillmark adopt` copies the Typst packages a quill imports into it.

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
- `args`: the values the message quotes, by name. [Diagnostic codes](https://github.com/birdorbs/quillmark/blob/main/prose/references/diagnostic-codes.md) lists each code's.

`check` adds `checked`, with one entry per document, or one for the quill alone. Each entry has its own `ok` and `diagnostics`.

A release may add a key, so ignore one you do not know.

## Exit codes

- `0`: done.
- `1`: the quill or the document is wrong, a quill or font path does not exist, or a render or check failed.
- `2`: the command is wrong: an unknown flag, a missing argument, a value it refuses, or a document given to `render` that does not exist.

---

Pre-1.0: any release can change the API. [What that means](https://quillmark.dev/getting-started/why/#stability). Apache-2.0. Source, changelog and issues: [birdorbs/quillmark](https://github.com/birdorbs/quillmark).
