# qmdocx

Typst to Word. A Typst file goes in, and a `.docx` that Word edits as its own comes out: headings in heading styles, lists Word counts, tables, footnotes, links, headers and footers, page numbers as fields, and equations in Word's equation editor.

```sh
qmdocx paper.typ
```

It compiles the file with Typst, writes `paper.docx` beside it, and prints a notice for each thing the Word file carries less of than the PDF. The export is the [`quillmark-docx`](https://docs.rs/quillmark-docx) crate, and this crate is released with it, at the same version.

## Installation

On macOS or Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.sh | sh
```

On Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.ps1 | iex"
```

Each script downloads the newest release's binary for the machine, checks it against its checksum, and puts it in `~/.local/bin`, or `%LOCALAPPDATA%\Programs\qmdocx`, which the Windows script adds to your PATH. `QMDOCX_VERSION` picks a release and `QMDOCX_INSTALL_DIR` the directory.

With Homebrew or Scoop:

```sh
brew install birdorbs/tap/qmdocx
```

```powershell
scoop bucket add birdorbs https://github.com/birdorbs/homebrew-tap
scoop install birdorbs/qmdocx
```

With Rust, `cargo binstall quillmark-docx-cli` fetches the same binary, and `cargo install quillmark-docx-cli --locked` builds it and Typst from source, which takes a few minutes. Every archive is also on its [`quillmark-docx` GitHub Release](https://github.com/birdorbs/quillmark/releases), for Linux (x86-64 and ARM), macOS (Apple silicon) and Windows (x86-64).

## Usage

```text
qmdocx [OPTIONS] <INPUT> [OUTPUT]
```

`INPUT` is a `.typ` file, or `-` to read the Typst source from stdin. `OUTPUT` defaults to `INPUT` with a `.docx` extension, and `-` writes to stdout. Reading from stdin, `OUTPUT` is required, and the main file sits at the top of the project root, so `#import "hints.typ"` and relative paths resolve from the current directory or `--root`. The flags follow `typst compile`'s, with the same environment variables:

| Flag | Environment | |
|---|---|---|
| `--root DIR` | `TYPST_ROOT` | The project root, above which no file is read; the input's directory by default, or the current directory for stdin |
| `--input KEY=VALUE` | | A `sys.inputs` entry; repeat for more |
| `--font-path DIR` | `TYPST_FONT_PATHS` | A directory searched for fonts, whose faces come before the system's; repeat for more |
| `--ignore-system-fonts` | `TYPST_IGNORE_SYSTEM_FONTS` | Use no installed font |
| `--ignore-embedded-fonts` | `TYPST_IGNORE_EMBEDDED_FONTS` | Use none of the fonts Typst embeds |
| `--package-path DIR` | `TYPST_PACKAGE_PATH` | Where local packages are read from |
| `--package-cache-path DIR` | `TYPST_PACKAGE_CACHE_PATH` | Where downloaded packages are kept |
| `--creation-timestamp SECONDS` | `SOURCE_DATE_EPOCH` | The time `datetime.today()` reads |
| `--title TITLE` | | The Word file's title, in place of the document's |

A `@preview` package is read from the same directories `typst compile` uses, and downloaded from Typst Universe into the cache when it is missing. A proxy is taken from `HTTPS_PROXY`, and certificates from the system's store.

## Hints

Where Typst tags nothing, as for a list a template draws itself, the document marks the structure with a hint, and `#import "hints.typ"` beside the main file finds the hints module unless the project holds a file of that name there. The [`quillmark-docx` README](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx#hints) has an example, and its [documentation](https://docs.rs/quillmark-docx) lists each hint.

## Exit codes

`0` when the Word file is written, notices or not. `1` when the document does not compile or the file cannot be written. `2` when the invocation is wrong, an input that is not `.typ` included.

## Versions

This crate's version is the `quillmark-docx` version it runs, and the [changelog](https://github.com/birdorbs/quillmark/blob/main/crates/quillmark-docx/CHANGELOG.md) is that crate's. The Typst version is the one the `quillmark-docx` README's table pairs with it.

The command's contract is its flags, their environment variables, what `OUTPUT` defaults to, and the exit codes. A break to one waits for a major release of `quillmark-docx`, since the two share a version. The wording of what it prints on stderr is not part of it.

## Contributing

If a Typst file comes out wrong in Word, open an issue with the [Word export form](https://github.com/birdorbs/quillmark/issues/new?template=word-export.yml).

Give us a star if it's useful: [birdorbs/quillmark](https://github.com/birdorbs/quillmark)

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/birdorbs/quillmark/blob/main/LICENSE).
