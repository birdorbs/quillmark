# The parity corpus

[`parity.json`](parity.json) holds one entry per construct the content model stores and per markdown spelling the import meets. `crates/quillmark/tests/parity.rs` holds every entry on every surface, which pins the rule "No silent drop" of [`prose/INVARIANTS.md`](../../../../prose/INVARIANTS.md) § "The content model". A construct enters Quillmark with its entry, and a change to what a surface does with one edits it.

| Key | Holds |
|---|---|
| `name` | the construct's name |
| `markdown` | its spelling, or `null` where markdown spells none (`mark.anchor`, the unnamed keys) |
| `content` | the canonical stored content, as `Content::to_value` writes it |
| `reimports` | what `to_markdown(content)` imports as, where that is not `content` |
| `typst` | substrings the body's lowering contains, never a whole emission |
| `signals.import` | `{construct, count}` per `parse::dropped_construct` the import raises, in order |
| `signals.render` | the codes a render's warnings carry, in order |
| `signals.validate` | the codes `Quill::validate` reports, in order; absent is none |

Whatever markdown spells, the annotated read of a document holding `content` revises it back to `content`.

`parity.test.js` in the WASM binding and `tests/test_parity.py` in the Python one hold what only a binding can break: `content` and the import warnings cross out, and `content` crosses back in.

## Where the code falls short

These drop with no signal, which the rule rules out:

- `container.list_item.instance.bullet`: two adjacent bullet lists lower as one wide list.
- `island.table.props.unnamed`, `island.table.cell.unnamed`, `island.table.props.value`, `island.table.cell.value`: a table key Quillmark does not name, or a value outside its set, is stored and neither spelled in markdown nor drawn.
- `html.table.overlap`: a `colspan` reaching a cell a `rowspan` covers stops short of it.
- `markdown.link_title`: a link's title.
- `markdown.description_list`: a definition list reads as a paragraph.

`mark.font_family.unknown`, `island.math.unsupported` and `island.ref.unresolved` warn at the render, and `validate` says nothing of them.
