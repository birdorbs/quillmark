# quillmark-docx

Typst to Word. A compiled Typst document goes in, and a `.docx` that Word edits as its own comes out: headings in heading styles, lists Word counts, tables, footnotes, links, headers and footers, page numbers as fields, and equations in Word's equation editor.

The crate is the Word export of [Quillmark](https://github.com/birdorbs/quillmark) and depends on no Quillmark crate, so a Rust project that compiles Typst itself can use it alone.

```toml
[dependencies]
quillmark-docx = { version = "0.150", features = ["typst"] }
```

```rust
use quillmark_docx::from_typst::{Options, export};

fn word(world: &dyn typst::World) -> Option<Vec<u8>> {
    let live = typst::compile::<typst_layout::PagedDocument>(world).output.ok()?;
    let (docx, notices) = export(&live, world, &Options::default());
    for notice in &notices {
        eprintln!("{} ({})", notice.message, notice.code);
    }
    Some(docx)
}
```

`world` is the `World` the document was compiled from. The export compiles its sources a second time with probes that record what Typst lays out without tagging it.

## Notices

What Word can hold only as a picture or as frozen text, or not at all, comes back as a notice with a `docx::` code, a count and the pages it touches. The [`docx::` codes](https://quillmark.dev/reference/diagnostic-codes/#docx) say what each one leaves out and what to change.

## Hints

Word structure comes from the tags Typst leaves in its frames. Where Typst tags nothing, as for a list a template draws itself, the document says so with a hint. `quillmark_docx::from_typst::HINTS_TYP` is a Typst module of hint functions; serve it from your `World` and import it:

```typst
#import "hints.typ"

#hints.list(((format: "decimal", suffix: ". "),))[
  #hints.label(1)[1.#h(4pt)]Approved the budget.
]
```

A hint emits only labelled metadata, so the PDF does not change. [Word](https://quillmark.dev/quills/typst-backend/#word) on Quillmark's Typst backend page lists each hint, everything that carries over and what is known to differ.

## Typst version

The `typst` feature builds against one Typst minor, and your project compiles with the same one. A release that moves to the next Typst minor is a breaking release.

## Without Typst

Without the `typst` feature the crate depends on no Typst. It is then the writer alone: a laid-out document (`layout::LayoutDoc`) lowered to a typed Word document and written as `.docx`. Those types are the interface between a reader and the writer and change in any release.

## Stability

`from_typst::export`, `from_typst::Options`, `from_typst::HINTS_TYP` and the `docx::` codes are the contract. Before 1.0 a minor release may break them, and Quillmark's [migration guides](https://github.com/birdorbs/quillmark/tree/main/docs/migrations) record each break.

## License

Apache-2.0.
