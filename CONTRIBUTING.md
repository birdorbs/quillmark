# Contributing

Everyone taking part in Quillmark's issues, discussions and pull requests follows the [code of conduct](CODE_OF_CONDUCT.md).

## Questions, bugs, and ideas

- A question, or an idea not yet a proposal: a blank issue.
- A bug: an issue from the bug form, with the smallest document that reproduces it.
- Something your quill needed that `Quill.yaml` cannot declare: an issue from the Quill.yaml form, with what you tried and your workaround.
- A change larger than a fix: open an issue before the pull request. Before 1.0 most releases change the API, so agree on the shape before building it.
- A Typst file that comes out wrong in Word: comment in [the Word export discussion](https://github.com/birdorbs/quillmark/discussions/2651), or use the [Word export form](https://github.com/birdorbs/quillmark/issues/new?template=word-export.yml) with the `.typ` files and what `render` printed.

## Word export

The known gaps are issues labelled [`docx`](https://github.com/birdorbs/quillmark/labels/docx); [`good first issue`](https://github.com/birdorbs/quillmark/labels/good%20first%20issue) and [`help wanted`](https://github.com/birdorbs/quillmark/labels/help%20wanted) mark the ones open to a contributor. A fix keeps one rule: Word structure comes only from tags. A paragraph, heading, list, table or link target in the Word file is what an element tag Typst leaves in the frames, a probe the backend adds, or a hint the quill emits says it is; positions only fill in numbers. A fix that guesses structure from where ink sits or how a package spells it is declined. The rule and the designs it rejected are in [`prose/INVARIANTS.md` § Word export](prose/INVARIANTS.md#word-export).

The export is the [`quillmark-docx`](crates/quillmark-docx) crate, which reads a compiled Typst document and knows no Quillmark. A test of the writer, from layout values built in Rust, goes in its `tests/`. A test of the reader goes in `crates/backends/typst/tests/docx_*.rs`, which render the fixture quills, since that is where a document is compiled with its packages and fonts. To see one file through the export, `cargo run -p quillmark-docx-cli -- paper.typ`. CI also opens each fixture's Word file in LibreOffice: `scripts/check-docx.sh`.

## Setup

```bash
git clone https://github.com/birdorbs/quillmark
cd quillmark
cargo test --workspace
```

`cargo test --workspace` is the working loop. The Python and WASM bindings take minutes to build and PR CI builds both; their local loops are in [`CLAUDE.md` § Tests](CLAUDE.md#tests). CI also gates on `RUSTDOCFLAGS=-Dwarnings cargo doc --no-deps --workspace` and `node scripts/check-prose.mjs`.

### The Python binding

`maturin develop` builds the extension in the debug profile. Stay in the activated venv: `uv sync`, `uv run`, and `pip install -e` each sync the project through maturin's PEP 517 backend, a release build that replaces the debug `.so`.

`python/quillmark/_quillmark.pyi` is hand-written and must track `src/`, and [`docs/integration/python.md`](docs/integration/python.md), the API reference, must track it. No CI job gates it, so after changing the surface run the stub against the built module yourself, from `crates/bindings/python`:

```bash
uv pip install mypy
python -m mypy.stubtest --ignore-disjoint-bases quillmark
```

### The WASM binding

`scripts/build-wasm.sh` builds two variants into `pkg/`, the core with no backend and the render build with both, each with `--target web` and `--weak-refs`. It fails when either carries a `.wasm` ESM import or a top-level await, which would break a consumer's static `import`.

[`docs/integration/javascript.md`](docs/integration/javascript.md), the API reference, must track `runtime/runtime.d.ts` and the generated `core/wasm.d.ts`. No CI job gates it.

## Pull requests

- Every commit lands on `main` and seeds the changelog, so each subject reads `type(scope): summary`, or `type(scope)!: summary` for a break. `type` is one of `feat`, `fix`, `refactor`, `perf`, `docs`, `test`, `ci`, `chore`; the scope is optional.
- Comments and docs follow the rules in [`CLAUDE.md`](CLAUDE.md). The rules a change must keep, and why, are [`prose/INVARIANTS.md`](prose/INVARIANTS.md).

## AI-assisted work

Most of Quillmark's code is written by AI coding agents working for the maintainer. Each change lands through a pull request, CI, and the maintainer's review. [`CLAUDE.md`](CLAUDE.md) is the instructions those agents follow, and it binds human contributors the same way.

AI-assisted pull requests are welcome on the same terms as any other: you ran the tests, you can explain each change, and you answer review yourself.

## What earns a test a place

Exercising logic that can break: parsing, assembly, emission, diffing, resolution, validation, error classification, round-trips, rendering. Restating a rule the implementation already carries earns nothing, and deleting a stale test is maintenance.

- Diagnostic codes, wire-format keys, and public API names are contract; human-readable error prose, derive output, and constant literals are not.
- One strong test beats three angles on the same behavior.
- A boundary that takes bytes or JSON it did not write — a parser, a decoder, an escaper — carries a `properties` module beside the unit tests of the seam it states: refusal rather than a panic over generated input, and the round-trip or fixed point its codec claims. A generator that cannot reach the code it names states nothing, so shape the envelope and generate what sits inside it.
- Assert the property, not the artifact: byte counts, hashes, and full-string snapshots of rendered output rot.

## What the `!` marker obliges

The changelog is seeded from commit subjects, so `!` is where a break is first recorded and the last place to catch a missing one.

- `!` marks an observable-contract shift, not only a type change. A region address, a wire token, a diagnostic code, a rendered value — anything a working consumer reads that stops meaning what it meant. A break a type checker cannot report is the one that most needs the marker.
- A release carrying a `!` ships `docs/migrations/<prev>-to-<next>.md` and a row in `docs/migrations/index.md`. The guides are read on GitHub and the site carries none of them. Lead the guide with the breaks no type checker reports; the changelog is organized by feature, which is the wrong index for an upgrade.
- `quillmark-docx`'s contract is `from_typst::export`, `Options`, `Export`, `notice::Notice`, its diagnostic codes and the hints of `from_typst::HINTS_TYP`, so a break to one is a `!`, as is rendered output it changes. The rest of its Rust API is hidden from its documentation and is the interface between the reader and the writer, so a change to those types is no `!` by itself. The crate is released on its own version and follows semver: a `!` to its Rust contract or its hints asks for a major release, cut with Prepare Release's `version_override`, and a note under "Moving from" in [its changelog](crates/quillmark-docx/CHANGELOG.md); a change to hidden items asks for a minor, never a patch, since the workspace takes the patches of one docx minor. A Quillmark release waits until the docx at `main` is released: Prepare Release, crate `quillmark-docx`.
- A Typst minor bump is a `!`, since a plate is Typst source and a Typst minor release can change what a plate compiles to. For `quillmark-docx` it is a major release, since `export` takes Typst's types, and a row in its README's version table. The release's guide names the new Typst version, and so does `docs/quills/typst-backend.md` § "Typst Version". A Typst patch bump is not a `!`.

## License

A contribution is licensed under the Apache License 2.0 in [`LICENSE`](LICENSE), as its section 5 provides, with no further terms and no separate agreement to sign.
