---
title: "Diagnostic Codes"
description: "Every Quillmark error and warning is a Diagnostic with a stable code. Its shape, how to catch one, and every code by namespace."
---

Every error and warning is a `Diagnostic` with a stable `code`. Branch on the code, never on the message. Every code is listed below by namespace, and a code leaves the list only in a release whose migration guide names it.

## The diagnostic shape

| Field | Meaning |
|---|---|
| `severity` | Error or warning: `Severity.ERROR` / `Severity.WARNING` on a Python `Diagnostic`, `"error"` / `"warning"` in JavaScript and in the dicts Python's `quill.validate` returns |
| `code` | The stable identity to branch on, listed below |
| `message` | Human-readable English |
| `location` | Optional place in the source text: `file`, `line` (1-based), `column` |
| `path` | Optional field in the document: `main.recipient`, `cards.indorsement[0].author` ([card numbering](../quills/editor-regions.md#the-address-an-app-reads)) |
| `hint` | Optional suggestion |

A diagnostic may carry both `location` and `path`. A stored row `fromStored` cannot read and a JavaScript argument of the wrong shape raise a diagnostic with only a `message`: treat a missing code as one you cannot branch on. What a message interpolates travels in `args` ([below](#args)).

## Catching errors

Each binding raises one error type whose `diagnostics` list is never empty. A stage that checks many things (validation, quill loading, compiling) reports every problem in one pass; `diagnostics[0]` is an error, and the error's own `message` is that first message, or `"<N> error(s): <first message>"` when there are several.

**Python**

```python
from quillmark import Engine, OutputFormat, QuillmarkError

engine = Engine()
try:
    result = engine.render(quill, doc, OutputFormat.PDF)
except QuillmarkError as exc:
    for d in exc.diagnostics:
        print(d.severity, d.code, d.message, d.path)
```

**JavaScript**

```javascript
import { isQuillmarkError } from "@quillmark/wasm";

try {
  const result = await engine.render(quill, doc, { format: "pdf" });
} catch (err) {
  if (!isQuillmarkError(err)) throw err;
  for (const d of err.diagnostics) console.error(d.severity, d.code, d.message);
}
```

## Warnings and errors

An error stops the stage that raises it; a warning never does, and none can be promoted to an error. Warnings arrive in three places:

- **On the parsed document**, `doc.warnings`: Markdown a field cannot hold, a card fence missing its blank line. A typed write or a revise returns its own.
- **From `quill.validate(doc)`**: input no declaration claims, such as an undeclared key, which renders without it, and constructs the backend draws nothing for. An unanswered field draws no diagnostic; it renders its `default:`.
- **On `result.warnings`**: what the backend skipped while loading the quill, font fallback, overfull pages. A one-shot render adds the validation warnings; a live session does not, so an editor calls `quill.validate(doc)` beside it. A failed compile puts its load warnings in the error's `diagnostics`, after its errors.

A successful render can carry warnings, so read them on success too. The rules behind diagnostics: [Quillmark invariants § Diagnostics](https://github.com/birdorbs/quillmark/blob/main/prose/INVARIANTS.md#diagnostics).

## `parse::`

Reading a document: card-yaml, limits, body import.

- `parse::body_import`
- `parse::card_fence_missing_blank`
- `parse::card_id_reminted`
- `parse::dropped_construct`
- `parse::empty_input`
- `parse::input_too_large`
- `parse::invalid_quill_reference`
- `parse::invalid_structure`
- `parse::missing_kind`
- `parse::missing_quill`
- `parse::payload_not_mapping`
- `parse::too_many_cards`
- `parse::too_many_fields`
- `parse::unclosed_code_block`
- `parse::unsupported_yaml_tag`
- `parse::yaml_error_with_location`

## `content::`

Reading a stored content value.

- `content::noncanonical_read`

## `validation::`

A document checked against its quill's schema.

- `validation::body_disabled`
- `validation::cardinality`
- `validation::coercion_failed`
- `validation::enum_violation`
- `validation::format_violation`
- `validation::held_stored`
- `validation::line_break_folded`
- `validation::not_single_line`
- `validation::not_lines`
- `validation::not_plain`
- `validation::out_of_range`
- `validation::out_of_variant`
- `validation::over_length`
- `validation::seed_overlay_shape`
- `validation::seed_unknown_field`
- `validation::seed_unknown_kind`
- `validation::type_mismatch`
- `validation::unknown_card`
- `validation::unknown_field`

## `quill::`

Loading a quill: `Quill.yaml`, its files, its seeds, the `.quill` bundle that carries them.

- `quill::array_missing_items`
- `quill::array_properties_not_supported`
- `quill::blank_out_of_range`
- `quill::bodiless_card_kind`
- `quill::body_unsupported`
- `quill::bundle_invalid`
- `quill::bundle_path`
- `quill::bundle_too_large`
- `quill::bundle_unsupported`
- `quill::card_kinds_unsupported`
- `quill::default_format_violation`
- `quill::default_held_stored`
- `quill::default_not_in_enum`
- `quill::default_on_namespace`
- `quill::default_out_of_range`
- `quill::default_over_length`
- `quill::default_over_max`
- `quill::default_type_mismatch`
- `quill::deprecated_groups`
- `quill::deprecated_license`
- `quill::duplicate_group`
- `quill::empty_description`
- `quill::enum_blank_member`
- `quill::example_format_violation`
- `quill::example_held_stored`
- `quill::example_not_in_enum`
- `quill::example_on_namespace`
- `quill::example_out_of_range`
- `quill::example_over_length`
- `quill::example_over_max`
- `quill::example_type_mismatch`
- `quill::field_after_object`
- `quill::field_parse_error`
- `quill::image_literal`
- `quill::image_unsupported`
- `quill::implicit_group`
- `quill::invalid_backend`
- `quill::invalid_backend_section`
- `quill::invalid_body`
- `quill::invalid_card_kinds`
- `quill::invalid_card_name`
- `quill::invalid_card_schema`
- `quill::invalid_field_name`
- `quill::invalid_group_id`
- `quill::invalid_exclude`
- `quill::invalid_homepage`
- `quill::invalid_license`
- `quill::invalid_matrix_member`
- `quill::invalid_name`
- `quill::invalid_requires`
- `quill::invalid_schema`
- `quill::invalid_ui`
- `quill::invalid_utf8`
- `quill::invalid_version`
- `quill::items_not_supported`
- `quill::load_failed`
- `quill::matrix_reserved_column`
- `quill::missing_backend`
- `quill::missing_description`
- `quill::missing_file`
- `quill::missing_name`
- `quill::missing_section`
- `quill::missing_version`
- `quill::name_mismatch`
- `quill::nested_group_not_supported`
- `quill::object_empty_properties`
- `quill::object_missing_properties`
- `quill::open_matrix_unsupported`
- `quill::optional_default`
- `quill::optional_namespace`
- `quill::requires_unmet`
- `quill::reserved_field_name`
- `quill::richtext_default_import`
- `quill::richtext_example_import`
- `quill::seed_cardinality`
- `quill::seed_enum_violation`
- `quill::seed_format_violation`
- `quill::seed_held_stored`
- `quill::seed_not_lines`
- `quill::seed_not_plain`
- `quill::seed_not_single_line`
- `quill::seed_out_of_range`
- `quill::seed_out_of_variant`
- `quill::seed_over_length`
- `quill::seed_overlay_shape`
- `quill::seed_redundant`
- `quill::seed_type_mismatch`
- `quill::seed_unknown_field`
- `quill::table_column_not_leaf`
- `quill::title_on_items`
- `quill::title_template`
- `quill::too_many_fields`
- `quill::unknown_backend_key`
- `quill::unknown_group`
- `quill::unknown_key`
- `quill::unknown_section`
- `quill::untypable_field`
- `quill::variant_empty`
- `quill::variant_field_collision`
- `quill::variant_placement`
- `quill::variant_reserved_field_name`
- `quill::variant_unknown_value`
- `quill::variants_on_non_enum`
- `quill::version_mismatch`
- `quill::yaml_parse_error`

## `edit::`

A mutator or typed write the document refuses.

- `edit::content_apply`
- `edit::drops_ext_island`
- `edit::duplicate_card_id`
- `edit::field_coercion_failed`
- `edit::field_decode`
- `edit::field_not_content`
- `edit::field_not_single_line`
- `edit::import`
- `edit::input_too_large`
- `edit::index_out_of_range`
- `edit::invalid_card_id`
- `edit::invalid_field_name`
- `edit::invalid_kind_name`
- `edit::invalid_payload`
- `edit::reserved_kind`
- `edit::root_only_entry`
- `edit::stale_base`
- `edit::too_many_anchors`
- `edit::too_many_cards`
- `edit::too_many_marks`
- `edit::too_many_steps`
- `edit::unknown_card_id`
- `edit::unknown_field`
- `edit::value_too_deep`

## `conform::`

A `Quill::conform` warning: a value the typed write refuses, left as authored.

- `conform::field_coercion_failed`
- `conform::field_decode`
- `conform::field_not_single_line`
- `conform::invalid_field_name`
- `conform::value_too_deep`

## `authoring::`

Importing a document as JSON: a value that is not its shape. It carries no `path`; `args.pointer` is the JSON Pointer to the offending value (`/cards/1/kind`).

- `authoring::invalid_shape`

## `label::`, `ref::`, `caption::` and `bibliography::`

Warnings of a Typst render about labels, references, captions and bibliography fields. `Quill::validate` does not report them. An unresolved reference draws as it was typed.

- `bibliography::duplicate_key`
- `bibliography::invalid_entry`
- `bibliography::invalid_field`
- `caption::unread`
- `label::duplicate`
- `label::unread`
- `ref::ambiguous`
- `ref::bare_citation`
- `ref::unread`
- `ref::unresolved`

## `typst::`

Opening a Typst quill and compiling its plate.

- `typst::compile`
- `typst::duplicate_form_field`
- `typst::emit`
- `typst::file_not_found`
- `typst::font_collection_skipped`
- `typst::form_field_page_out_of_range`
- `typst::helper_import`
- `typst::helper_source`
- `typst::invalid_utf8`
- `typst::missing_glyph`
- `typst::overlay_internal`
- `typst::package_entrypoint_missing`
- `typst::package_manifest`
- `typst::package_not_found`
- `typst::path_skipped`
- `typst::pdf_generation`
- `typst::pdf_ua`
- `typst::plate_missing`
- `typst::plate_path_invalid`
- `typst::png_encoding`
- `typst::type_error`
- `typst::unclosed_region`
- `typst::unknown_font_family`
- `typst::unknown_variable`
- `typst::unsupported_tex`
- `typst::world_creation`
- `typst::wrong_backend`

## `image::`

An image reference the render draws nothing for, or draws without what it owes a reader. Each warns on the referring field's path, and the render succeeds. `image::invalid_key` is also the error a host verb returns when handed bytes under a string that is no attachment key.

- `image::damaged`: the file is cut short or broken, or in a variant of its format no render reads, such as a lossless or 12-bit JPEG.
- `image::invalid_key`
- `image::missing`
- `image::no_alt`
- `image::over_budget`
- `image::too_large`
- `image::unsupported`

## `docx::`

A Word export. Each warns that the Word file carries less than the PDF shows; none says that Word lays the document out differently, which is expected, so a text box or shape anchored to the page is not reported. A consumer routes on the group a code is listed under.

**Left out.** What the PDF shows is missing from the Word file, or drawn otherwise than the PDF draws it. These are the codes a reader of the Word file needs to hear about.

- `docx::form_field_declined`: a form or signature field, which the PDF carries as a widget, is left out of the Word file.
- `docx::ink_dropped`: text or an image that no paragraph, table, text box or picture holds is left out.
- `docx::picture_failed`: a group that needs to be carried as a picture could not be drawn as one, so its ink is read as it is laid out, unrotated and unclipped.
- `docx::shape_dropped`: a drawn line or box that no table border, text decoration or footnote rule explains is left out.
- `docx::spacing_dropped`: a fractional `v` spacing, such as `v(1fr)` pushing content to the bottom of a page or table cell, is left out, so in Word what follows it takes the space between its paragraphs below the text before it. Its height is the room Typst's page break left, and kept fixed it would push what follows onto a page of its own as soon as Word sets the text before it longer.

**Kept, not live.** The content is in the Word file, but frozen as printed, flattened or carried as a picture, so editing it in Word does not behave as it would in a document written there.

- `docx::columns_flattened`: a `columns` block in a table cell, placed content, a footnote or a list, or on a page already set in columns, is written as one column. Elsewhere in the flow it is a section set in its columns.
- `docx::direction_dropped`: a paragraph runs right to left in a list or a table, and the Word file measures the list's indents and the table's columns from the left.
- `docx::equation_text`: an equation that wraps across lines keeps its glyphs as text, set in their face and size, rather than being one picture.
- `docx::footnote_frozen`: a footnote is marked where Word holds no footnote reference, in a header, footer, placed object or another footnote, so its mark is its number as printed text. A note marked in another footnote follows that note; the text Typst sets for one marked elsewhere ends its section of the body.
- `docx::label_mismatch`: a paragraph number a `label` hint marks is not the number Word would count and print, so it stays as printed text.
- `docx::link_internal`: a link goes to a place in the document that the Word file has no bookmark for, such as a bare page position, so its text is kept without the link. A reference, citation or link to a heading, figure, equation or bibliography entry links to a bookmark on it.
- `docx::link_script`: a link's target names a scheme other than `http`, `https`, `mailto` and `tel`, so its text is kept without the link.
- `docx::list_marker_replaced`: a list's marker is not text, so its items carry a bullet, or its numbering is not a pattern Word can count, so its numbers are kept as printed.
- `docx::page_number_frozen`: a page's header or footer prints the page's own number where the export finds one, but Word cannot count that number in any of its formats, so no `PAGE` field is written and it stays as printed text. The export finds the number where the source prints the page counter, as `counter(page).display()` or `here().page()` does, in a run `pdf.artifact(kind: "page-number")` tags, in a run that is the number alone, and in text that other pages print around their own numbers. A number anywhere else, such as in a date, is text the export cannot tell from a page number, so it stays printed text and is not reported.
- `docx::rasterized`: an equation that holds content other than math, such as a box, a dashed or rotated curve, a curve in a box in running text, a gradient or pattern paint, an image that is neither PNG nor JPEG, or a rotated, skewed, mirrored, unevenly scaled or clipped group is carried as a picture of its ink where it shows on the page, at 300 dpi or at the density that keeps its longer side within a PNG render's limit.
- `docx::toc_frozen`: a table of contents prints page numbers with a prefix Word's `PAGE` field cannot print, so its field is locked against an update.
- `docx::unstructured_text`: text that no element tags, so nothing says where its paragraphs begin, is set as one paragraph per printed line.

**The quill's to fix.** The export could not read or apply what the quill wrote, and the quill's author can change it.

- `docx::font_not_embedded`: a font with no metric-compatible Word face and no `font` hint is named without being embedded, so Word substitutes another where it is not installed. The Word file embeds every other such face: one whose licence forbids embedding, a CFF-outline (`.otf`) face, or a face from a `.ttc` collection is the one left named only.
- `docx::hint_unchecked`: a hint claims what the frames contradict, such as a tabbed grid whose cell before the last wraps, or marks what it cannot apply to: a `label` outside any `list`, `tabbed` around no grid, or `chrome` around no place. The export does not take it.
- `docx::hint_unclosed`: a hint bracket is still open where its element ends, so it closes there.
- `docx::hint_unknown`: a hint names a kind the Word export does not know, so it is ignored.
- `docx::margins_assumed`: a page carries no page probe, so its margins are taken as 1 in.
- `docx::probes_disabled`: the layout probes the Word export adds moved the document's ink, so the Word file is read without the ones around blocks, without all but the page's, or without any, as the message says, and carries less structure. A `linebreak(justify: true)` does this, since the line break probe cannot keep its `justify`, as does a `pad` or `columns` alone in a box or cell taller than what it holds, since it takes that height only where no probe is beside it. Without the page's probe, a header or footer whose every number is its page's count keeps that number as a page number field.

## `acroform::`

Opening an `acroform` quill and binding `Form.yaml`.

- `acroform::dangling_binding`
- `acroform::field_without_box`: a schema field no `Form.yaml` widget binds, a warning `Engine::check` draws.
- `acroform::field_page_out_of_range`
- `acroform::invalid_field_rect`
- `acroform::invalid_form_spec`
- `acroform::invalid_option`
- `acroform::missing_form_pdf`
- `acroform::missing_form_spec`
- `acroform::stamped_parse_failed`
- `acroform::text_overflow`
- `acroform::unbindable_field`
- `acroform::unencodable_text`

## `pdf::`

The PDF reader and stamp spine both PDF-producing backends share.

- `pdf::bad_on_state`
- `pdf::bad_rect`
- `pdf::conflicting_field`
- `pdf::degenerate_page_box`
- `pdf::encrypted`
- `pdf::existing_acroform`
- `pdf::indirect_annots`
- `pdf::nonzero_generation`
- `pdf::parse`
- `pdf::rotated_page`
- `pdf::stamp_parse`
- `pdf::struct_tree`
- `pdf::update_parse`
- `pdf::widgets_untagged`
- `pdf::write`
- `pdf::xref_stream`

## `backend::`

The render contract every backend shares.

- `backend::declined_construct`
- `backend::format_not_supported`
- `backend::invalid_artifact_path`
- `backend::invalid_date`
- `backend::invalid_raster_scale`
- `backend::page_index_out_of_bounds`
- `backend::page_selection_not_supported`

## `engine::`

Backend dispatch and the host's font library.

- `engine::backend_not_found`
- `engine::font_unreadable`
- `engine::font_unsupported`

## `check::`

`Engine::check` and a document check, what `quillmark check` reports.

- `check::document_failed`
- `check::example_file_ignored`
- `check::example_not_clean`
- `check::unreadable_document`

## `cli::`

The native command line's own failures, as its `--json` report names them.

- `cli::io`
- `cli::usage`

## `runtime::`

The `@quillmark/wasm` JavaScript runtime.

- `runtime::backend_load_failed`
- `runtime::backend_trapped`
- `runtime::init_conflict`
- `runtime::init_failed`
- `runtime::not_a_document`
- `runtime::not_a_quill`
- `runtime::not_a_string`: an argument that takes a string was given something else, such as a `Date` for the render date.
- `runtime::not_an_index`: a card was named by neither its index nor its `$id`, or a position is not a whole number.
- `runtime::session_freed`
- `runtime::worker_failed`
- `runtime::worker_terminated`

## Args

A diagnostic's `message` is the canonical English, and its `args` are what that message interpolates, keyed by name. A consumer with its own string table selects a sentence by `code` and fills it from `args`. Values keep their JSON shape: `allowed` arrives as a list and `len` as a number, so joining and pluralizing stay the consumer's.

- **Fall back wholesale.** A template that needs a key the diagnostic lacks renders `message` instead, and takes `hint` with it, since the hint is the same English as the message's tail.
- **Quillmark's own prose never rides under a key.** Where a message ends in text minted per site, that text stays in `message`, so a consumer's sentence can be coarser than Quillmark's.
- **`path` is never an arg.** The anchor travels once.
- **Keys only grow.** Per code, keys are append-only and never retyped, and value spellings are as frozen as keys: `sourceToken` is the verbatim YAML token (`42`, `null`, `""`), and `actual` speaks `integer` or `number`.

Each code below falls in one of three outcomes. The wire tells the last two apart only with this table in hand, since "no keys" reads alike for both:

- **structured**: the keys carry the sentence; a consumer writes the whole of it. **coarser** marks a code whose message carries more than its keys do.
- **code-determined**: the sentence follows from `code` and the diagnostic's anchor alone.
- **fallback**: render `message`.

A code missing from the table carries no args, and a consumer falls back on it. `quill::*` reads to a quill author, for whom the English is the deliverable, and `typst::*` classifies a compiler message without taking it apart, so neither carries args, but for a `typst::` code the table lists.

| Code | Args | Outcome |
|---|---|---|
| `validation::type_mismatch` | `expected`, `actual`, `sourceToken`, `default`? | structured |
| `validation::enum_violation` | `value`, `allowed`, `open`? | structured |
| `validation::out_of_range` | `value`, `min`?, `max`? | structured |
| `validation::held_stored` | — | code-determined |
| `validation::format_violation` | `format` | structured |
| `validation::unknown_card` | `allowed`, `card` | structured |
| `validation::body_disabled` | `card` | structured |
| `validation::unknown_field` | `field`, `suggestion`?, `container`?, `variant`? | structured |
| `validation::coercion_failed` | `value`, `target` | structured, coarser |
| `validation::out_of_variant` | `variant`, `selected` | structured |
| `validation::cardinality` | `max`, `actual` | structured |
| `validation::over_length` | `max`, `actual` | structured |
| `validation::seed_unknown_kind` | — | code-determined |
| `validation::seed_overlay_shape` | — | code-determined |
| `validation::seed_unknown_field` | — | code-determined |
| `validation::not_single_line` | — | code-determined |
| `validation::not_lines` | — | code-determined |
| `validation::not_plain` | — | code-determined |
| `validation::line_break_folded` | — | code-determined |
| `edit::invalid_field_name` | `field` | structured |
| `edit::unknown_field` | `field` | structured |
| `edit::invalid_kind_name` | `kind` | structured |
| `edit::index_out_of_range` | `index`, `len` | structured |
| `edit::too_many_cards` | `max` | structured |
| `edit::value_too_deep` | `max` | structured |
| `edit::field_not_single_line` | `field`, `codec` | structured |
| `edit::field_not_content` | `field`, `declared` | structured |
| `edit::field_coercion_failed` | `field`, `target` | structured, coarser |
| `edit::field_decode` | `field`, `codec` | structured, coarser |
| `edit::reserved_kind` | — | code-determined |
| `edit::root_only_entry` | `key` | structured |
| `edit::invalid_card_id` | `id` | structured |
| `edit::duplicate_card_id` | `id` | structured |
| `edit::unknown_card_id` | `id` | structured |
| `edit::import` | — | fallback |
| `edit::content_apply` | `reason`, `step`? | structured, coarser |
| `edit::input_too_large` | `size`, `max` | structured |
| `edit::too_many_steps` | `count`, `max` | structured |
| `edit::too_many_marks` | `count`, `max` | structured |
| `edit::too_many_anchors` | `count`, `max` | structured |
| `edit::invalid_payload` | — | fallback |
| `edit::stale_base` | `current` | structured |
| `edit::drops_ext_island` | `island`, `type` | structured |
| `conform::invalid_field_name` | `field` | structured |
| `conform::value_too_deep` | `max` | structured |
| `conform::field_not_single_line` | `field`, `codec` | structured |
| `conform::field_coercion_failed` | `field`, `target` | structured, coarser |
| `conform::field_decode` | `field`, `codec` | structured, coarser |
| `typst::package_not_found` | `package` | structured |
| `parse::input_too_large` | `size`, `max` | structured |
| `parse::too_many_fields` | `count`, `max` | structured |
| `parse::too_many_cards` | `count`, `max` | structured |
| `parse::invalid_quill_reference` | `value` | structured, coarser |
| `parse::yaml_error_with_location` | `blockIndex` | structured, coarser |
| `parse::payload_not_mapping` | `actual`, `info`? | structured |
| `parse::missing_kind` | `info`? | structured |
| `parse::empty_input` | — | code-determined |
| `parse::unsupported_yaml_tag` | — | code-determined |
| `parse::dropped_construct` | `construct`, `count` | structured |
| `parse::card_id_reminted` | `id` | structured |
| `content::noncanonical_read` | — | code-determined |
| `parse::invalid_structure` | — | fallback |
| `parse::missing_quill` | — | fallback |
| `parse::body_import` | — | fallback |
| `backend::declined_construct` | `backend`, `construct`, `count` | structured |
| `image::damaged` | `key` | structured |
| `image::invalid_key` | `key`, `scheme`? | structured |
| `image::missing` | `key` | structured |
| `image::unsupported` | `key` | structured |
| `image::too_large` | `key`, `bytes`, `limit` | structured |
| `image::over_budget` | `key`, `bytes`, `limit` | structured |
| `docx::form_field_declined` | `count`, `pages`, `kinds` | structured |
| `docx::ink_dropped` | `count`, `pages` | structured |
| `docx::shape_dropped` | `count`, `pages` | structured |


A `docx::` code's `pages` lists the pages, counted from 1 and ascending, that hold what it reports, and `count` is how many it reports. `kinds` lists the kinds of the fields left out, sorted, each one of `checkbox`, `choice`, `radio`, `signature` and `text`.

`parse::missing_quill` looks code-determined and is not: it picks one of three sentences by re-reading the source, and no key records which.

A `conform::*` code fires only for a value inside a content-bearing field, such as a scalar in an `array` of `richtext`. A top-level scalar the render refuses surfaces as `validation::format_violation` or `validation::type_mismatch` instead.
