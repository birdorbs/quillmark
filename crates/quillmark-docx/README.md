# quillmark-docx

Typst to Word. A compiled Typst document goes in, and a `.docx` that Word edits as its own comes out: headings in heading styles, lists Word counts, tables, footnotes, links, headers and footers, page numbers as fields, and equations in Word's equation editor.

The crate is the Word export of [Quillmark](https://github.com/birdorbs/quillmark) and depends on no Quillmark crate, so a Rust project that compiles Typst itself can use it alone.

| quillmark-docx | Typst |
|---|---|
| 1 | 0.15 |

```toml
[dependencies]
quillmark-docx = "0"
typst = "0.15"
typst-layout = "0.15"
```

```rust
use quillmark_docx::{Options, from_typst::export};

fn word(world: &dyn typst::World) -> Option<Vec<u8>> {
    let live = typst::compile::<typst_layout::PagedDocument>(world).output.ok()?;
    let exported = export(&live, world, &Options::default());
    for notice in &exported.notices {
        eprintln!("{} ({})", notice.message, notice.code);
    }
    Some(exported.docx)
}
```

`world` is the `World` the document was compiled from. The export compiles its sources a second time with probes that record what Typst lays out without tagging it.

## Try it

`qmdocx` is the command around that call, released with each version of this crate from [`quillmark-docx-cli`](https://github.com/birdorbs/quillmark/tree/main/crates/quillmark-docx-cli):

```sh
cargo binstall quillmark-docx-cli   # or: cargo install quillmark-docx-cli --locked
qmdocx paper.typ
```

It writes `paper.docx` beside the source and prints each notice. Its flags follow `typst compile`'s, and a `@preview` package is downloaded as `typst compile` does.

Without Rust, [Convert Typst to Word](https://quillmark.dev/getting-started/typst-to-word/) runs the same export through Quillmark's CLI in two `npx` commands.

## Notices

What Word can hold only as a picture or as frozen text, or not at all, comes back as a notice with a `docx::` code, a count and the pages it touches. [`notice::Code`](https://docs.rs/quillmark-docx/latest/quillmark_docx/notice/enum.Code.html) says what each one leaves out.

## Hints

Word structure comes from the tags Typst leaves in its frames. Where Typst tags nothing, as for a list a template draws itself, the document says so with a hint. `quillmark_docx::from_typst::HINTS_TYP` is a Typst module of hint functions; serve it from your `World` and import it:

```typst
#import "hints.typ"

#hints.list(((format: "decimal", suffix: ". "),))[
  #hints.label(1)[1.#h(4pt)]Approved the budget.
]
```

A hint emits only labelled metadata, so the PDF does not change. The [crate documentation](https://docs.rs/quillmark-docx) lists each hint, what carries over to Word and what is known to differ.

## Versions

The contract is `from_typst::export`, `Options`, `Export`, `notice::Notice`, the `docx::` codes, and the hints of `HINTS_TYP`. A break to one is a major release, and the [changelog](CHANGELOG.md) says how to move across it.

The crate builds against one Typst minor, and your project compiles with the same one, as the table above pairs them. A release that moves to the next Typst minor is a major release, and a major whose Typst has been passed gets no further releases.

Every other public item is hidden from the documentation. It is the interface between the Typst reader and the Word writer, serves Quillmark's Typst backend, and changes in a minor release.

## Without Typst

With `default-features = false` the crate depends on no Typst and holds no reader: the Word writer, outside the contract, and the `Options`, `Export` and `notice` types every reader shares.

## Contributing

A Typst file that comes out wrong in Word is worth an issue from the [Word export form](https://github.com/birdorbs/quillmark/issues/new?template=word-export.yml). [CONTRIBUTING.md](https://github.com/birdorbs/quillmark/blob/main/CONTRIBUTING.md#word-export) has the one rule a fix keeps and where its test goes.

## License

Apache-2.0.
