# qmcli

`qmcli` is the native `render` and `check` that this repository's CI and conformance suite run. It is not published: [`npx quillmark`](https://www.npmjs.com/package/quillmark) is Quillmark's command line, and takes the same `render` and `check` with the same report and exit codes. `tests/conformance.json` holds both to one grammar. Where Node is not available, render from [Python, Rust or over HTTP](https://quillmark.dev/integration/).

`cargo build -p quillmark-cli` writes `target/debug/qmcli`.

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

`my_quill` is a quill's directory, the one holding `Quill.yaml`, or a `.quill` file. A document's first `~~~yaml` block names its quill ([Write a document](https://quillmark.dev/authoring/markdown-syntax/)). `qmcli render --help` and `qmcli check --help` list every option.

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
    { "severity": "warning", "code": "validation::unknown_field", "message": "…", "path": "document.titel", "hint": "…", "args": { "field": "titel" } }
  ]
}
```

`ok` is whether the command succeeded. `files` lists each file written, relative to the working directory. A diagnostic leaves out each member it does not carry:

- `path`: the field, card or body at fault, as `document.date` or `cards.note[0].to`.
- `file`, `line`, `column`: where in a source file. A schema error names a `path` and no line.
- `args`: the values the message quotes, by name. [Diagnostic codes](https://github.com/birdorbs/quillmark/blob/main/prose/references/diagnostic-codes.md) lists each code's.

`check` adds `checked`, with one entry per document, or one for the quill alone. Each entry has its own `ok` and `diagnostics`.

## Exit codes

- `0`: done.
- `1`: the quill or the document is wrong, a quill or font path does not exist, or a render or check failed.
- `2`: the command is wrong: an unknown flag, a missing argument, a value it refuses, or a document given to `render` that does not exist.
