# quillmark-fixtures

Sample Quill templates and markdown files backing [Quillmark](https://github.com/birdorbs/quillmark)'s tests and examples, the helpers that resolve their paths, and the base PDFs (`pdf`) and AcroForm readers (`acroform`) the PDF form tests use.

## Usage

```rust
let sample_md = quillmark_fixtures::resource_path("sample.md");
let invoice = quillmark_fixtures::quills_path("invoice"); // the latest version's directory
```

## Resources

**Quills** are under `resources/quills/<name>/<version>/`. Each is the one to read for what it shows:

| Quill | Shows |
|---|---|
| `status_report` | Card kinds, an enum mapped to words and a color. Read this one first |
| `invoice` | Amounts computed from a table of rows, `variants:`, bundled fonts |
| `staff_profile` | Richtext shapes, an open matrix, capped arrays |
| `table_demo` | A Markdown table in the body |
| `numbered_letter` | Word export hints |
| `sample_memo` | A large vendored package, form widgets and a repeated indorsement card |
| `ieee_paper` | A wrapped Typst Universe template |
| `sample_form` | A PDF form, with no plate |

`quill_names` walks the directory for the sweeps in `quiver_test.rs`, so a quill added here is rendered without being named anywhere.

- **`resources/sample.md`** is one document with fields, a body and cards.

- **The v1 corpus**, `resources/v1/content.json`: content values in the line form, each as the last build that wrote that form stored it, beside the markdown it was imported from. No build writes the line form, so the file is fixed: `crates/content/tests/line_form.rs` holds the v1 decode to it.

- **The parity corpus**, `resources/parity/parity.json`: one entry per row of the matrix in [`resources/parity/README.md`](resources/parity/README.md), holding the row's markdown, its canonical stored content, substrings its Typst lowering contains and the signals it raises.
  `crates/quillmark/tests/parity.rs` asserts every entry and holds the matrix to the corpus, and each binding holds its crossing to it: the WASM binding's `parity.test.js` and the Python binding's `tests/test_parity.py`.

## The cast

<img src="resources/birdorbs/paper-company.svg" alt="Birdorbs Paper Company" width="240">

Example content is the paperwork of one invented family of companies. Take every company, person and logo from [`resources/birdorbs/`](resources/birdorbs/README.md). `ieee_paper` keeps the example of the template it wraps.

## License

Apache-2.0 ([LICENSE](../../LICENSE)), except the third-party files below, each under its own license:

| Path under `resources/quills/` | License |
|---|---|
| `sample_memo/0.2.0/packages/tonguetoquill-usaf-memo/` | MIT ([LICENSE](resources/quills/sample_memo/0.2.0/packages/tonguetoquill-usaf-memo/LICENSE)) |
| `…/tonguetoquill-usaf-memo/fonts/Cinzel/`, `CopperplateCC/`, `LiberationMono/` | SIL Open Font License 1.1, text beside each font |
| `…/tonguetoquill-usaf-memo/fonts/TeXGyreTermes/` | GUST Font License, text beside the fonts |
| `invoice/0.1.0/assets/fonts/` (Figtree, Instrument Serif) | SIL Open Font License 1.1 ([OFL-Figtree.txt](resources/quills/invoice/0.1.0/assets/fonts/OFL-Figtree.txt), [OFL-InstrumentSerif.txt](resources/quills/invoice/0.1.0/assets/fonts/OFL-InstrumentSerif.txt)) |
| `sample_memo/0.2.0/assets/dod_seal.png`, `dow_seal.png` | United States government insignia: not licensed, and their use is restricted by law |

The `sample_memo` quill reproduces the format of AFH 33-337 correspondence. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.
