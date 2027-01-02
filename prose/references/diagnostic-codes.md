# Quillmark Diagnostic Codes

Every error and warning is a `Diagnostic` with a stable `code`. Branch on the code, never on the message. This page lists every code by namespace, and what each one carries for a consumer that writes its own sentences ([Args](#args)). A code leaves the list only in a release whose migration guide names it.

## The diagnostic shape

| Field | Meaning |
|---|---|
| `severity` | Error or warning: `Severity.ERROR` / `Severity.WARNING` on a Python `Diagnostic`, `"error"` / `"warning"` in JavaScript and in the dicts Python's `quill.validate` returns |
| `code` | The stable identity to branch on, listed below. A few binding failures carry none |
| `message` | Human-readable English |
| `location` | Optional place in the source text: `file`, `line` (1-based), `column` |
| `path` | Optional field in the document: `document.recipient`, `cards.indorsement[0].author`. The index is the card's position among all the cards, from 0, not among its kind |
| `hint` | Optional suggestion |
| `args` | What the message interpolates, by name |

A diagnostic may carry both `location` and `path`.

## Warnings and errors

An error stops the stage that raises it; a warning never does, and none can be promoted to an error. A successful render can carry warnings, so read them on success too. They arrive in three places:

- **On the parsed document**, `doc.warnings`: Markdown a field cannot hold, a card fence missing its blank line. A typed write or a revise returns its own.
- **From `quill.validate(doc)`**: input no declaration claims, such as an undeclared key, which renders without it, and constructs the backend draws nothing for. An unanswered field draws no diagnostic; it renders its `default:`.
- **On `result.warnings`**: what the backend skipped while loading the quill, font fallback, overfull pages. A one-shot render adds the validation warnings; a live session does not, so an editor calls `quill.validate(doc)` beside it. A failed compile puts its load warnings in the error's `diagnostics`, after its errors.

## `parse::`

Reading a document: the `#` lines, the fields blocks, limits, body import.

- `parse::body_import`
- `parse::card_in_html`
- `parse::card_line_label`
- `parse::card_line_too_deep`
- `parse::card_id_reminted`
- `parse::dropped_construct`
- `parse::empty_input`
- `parse::input_too_large`
- `parse::invalid_quill_reference`
- `parse::invalid_structure`
- `parse::kind_in_block`
- `parse::missing_quill`
- `parse::payload_not_mapping`
- `parse::too_many_cards`
- `parse::too_many_fields`
- `parse::stray_heading`
- `parse::title_in_block`
- `parse::unattached_block`
- `parse::unclosed_code_block`
- `parse::unsupported_yaml_tag`
- `parse::yaml_error_with_location`

## `content::`

Reading a stored content value.

- `content::noncanonical_read`

## `validation::`

A document checked against its quill's schema.

- `validation::bibliography_disabled`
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
- `quill::bibliography_unsupported`
- `quill::blank_key`: a `Quill.yaml` key written with no value.
- `quill::blank_out_of_range`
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
- `quill::field_unsupported`
- `quill::image_literal`
- `quill::implicit_group`
- `quill::invalid_author`
- `quill::invalid_backend`
- `quill::invalid_backend_section`
- `quill::invalid_bibliography`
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
- `quill::invalid_title`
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
- `quill::text_cut_by_comment`: a ` #` ends an unquoted `title`, `description` or `example`.
- `quill::title_on_items`
- `quill::title_template`
- `quill::title_unsupported`
- `quill::too_many_fields`
- `quill::unknown_backend_key`
- `quill::unknown_group`
- `quill::unknown_key`
- `quill::unknown_section`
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
- `edit::invalid_label`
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

Warnings of a Typst render about labels, references, captions and the bibliography. `Quill::validate` does not report them. A reference that names nothing, or something the plate does not print, draws as it was typed.

- `bibliography::duplicate_key`
- `bibliography::invalid_entry`
- `bibliography::invalid_field`
- `caption::missing`
- `caption::unread`
- `label::duplicate`
- `label::unread`
- `ref::ambiguous`
- `ref::unprinted`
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
- `typst::plate_warning`
- `typst::pdf_generation`
- `typst::pdf_ua`
- `typst::plate_missing`
- `typst::plate_path_invalid`
- `typst::png_encoding`
- `typst::text_overflow`: a `form-field` value its box cuts off, or shrinks too small to read.
- `typst::type_error`
- `typst::unclosed_region`
- `typst::unencodable_text`: characters of a `form-field` value outside the form's fonts, printed as `?`.
- `typst::unknown_font_family`
- `typst::unknown_variable`
- `typst::unsupported_tex`
- `typst::world_creation`
- `typst::wrong_backend`

## `image::`

An image reference the render draws nothing for, or draws without what it owes a reader. Each warns on the referring field's path, and the render succeeds. `image::invalid_key` is also the error a host verb returns when handed bytes under a string that is no attachment key.

- `image::damaged`: the file is cut short or broken, or in a variant of its format no render reads.
- `image::invalid_key`
- `image::missing`
- `image::no_alt`
- `image::over_budget`
- `image::too_large`
- `image::unsupported`

## `docx::`

A Word export. Each warns that the Word file carries less than the PDF shows. None reports that Word lays the document out differently, which is expected. A consumer routes on the group a code is listed under.

**Left out.** What the PDF shows is missing from the Word file, or drawn otherwise. These are the codes a reader of the Word file needs to hear about.

- `docx::form_field_declined`: a form or signature field, which the PDF carries as a widget.
- `docx::ink_dropped`: text or an image that no paragraph, table, text box or picture holds.
- `docx::picture_failed`: a group that needs to be a picture could not be drawn as one, so its content is read unrotated and unclipped.
- `docx::shape_dropped`: a drawn line or box that no table border, text decoration or footnote rule explains.
- `docx::spacing_dropped`: a fractional `v` spacing, such as `v(1fr)`.

**Kept, not live.** The content is in the Word file, but frozen as printed, flattened or carried as a picture.

- `docx::columns_flattened`: a `columns` block inside another structure is written as one column.
- `docx::direction_dropped`: a right-to-left paragraph in a list or a table is measured from the left.
- `docx::equation_text`: an equation that wraps across lines is text rather than one picture.
- `docx::font_weight_flattened`: Word holds a regular and a bold of each font, so text in another weight, such as light, is shown as one of them.
- `docx::footnote_frozen`: a footnote marked where Word holds no footnote reference, or with a mark Word would not count for it, prints its mark as text.
- `docx::label_mismatch`: a paragraph number a `label` hint marks is not the number Word would count.
- `docx::link_internal`: a link to a place Word has no bookmark for keeps its text alone.
- `docx::link_script`: a link whose scheme is not `http`, `https`, `mailto` or `tel` keeps its text alone.
- `docx::list_marker_replaced`: a list marker that is not text becomes a bullet, or a numbering Word cannot count stays as printed.
- `docx::page_number_frozen`: a header or footer's page number that Word cannot count stays as printed text.
- `docx::rasterized`: content Word cannot hold live, such as a rotated group or a gradient, is carried as a picture.
- `docx::toc_frozen`: a table of contents whose page numbers Word's field cannot print is locked against an update.
- `docx::unstructured_text`: text that no element tags is one paragraph per printed line.

**The quill's to fix.** The quill's author can change what the export could not read or apply.

- `docx::font_not_embedded`: a font is named without being embedded, so Word substitutes another where it is not installed.
- `docx::hint_unchecked`: a hint claims what the page contradicts, or marks what it cannot apply to.
- `docx::hint_unclosed`: a hint bracket is still open where its element ends, so it closes there.
- `docx::hint_unknown`: a hint names a kind the Word export does not know.
- `docx::margins_assumed`: a page carries no page probe, so its margins are taken as 1 in.
- `docx::probes_disabled`: the export's layout probes moved the document's ink, so the Word file is read without them and carries less structure.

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
- `acroform::png_encoding`
- `acroform::stamped_parse_failed`
- `acroform::text_overflow`: a value its box on the form cuts off, or shrinks too small to read.
- `acroform::unbindable_field`
- `acroform::unencodable_text`: characters outside the form's fonts, printed as `?`.
- `acroform::unknown_key`: a `Form.yaml` key Quillmark does not know, a warning `Engine::check` draws.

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

The command line's own failures, as its `--json` report names them.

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
- `runtime::not_finite`: a value holds `NaN` or an infinity, which JSON cannot. Python raises `ValueError`.
- `runtime::session_freed`
- `runtime::worker_failed`
- `runtime::worker_terminated`

## Args

A diagnostic's `args` are what its `message` interpolates, keyed by name, so a consumer with its own string table selects a sentence by `code` and fills it. Values keep their JSON shape: `allowed` is a list and `len` a number, so joining and pluralizing stay the consumer's.

- **Fall back wholesale.** A template that needs a key the diagnostic lacks renders `message` instead, and drops `hint`, which repeats the message's tail.
- **Keys only grow.** Per code, keys are append-only and never retyped, and the spelling of a value is as stable as its key.
- **`path` is never an arg.**

Each code has one of three outcomes. The wire shows no difference between the last two, since neither carries args:

- **structured**: the keys carry the sentence. **coarser** marks a code whose message says more than its keys do.
- **code-determined**: the sentence follows from `code` and the diagnostic's `path` or `location` alone.
- **fallback**: render `message`.

A code missing from the table carries no args, and a consumer falls back on its `message`. `sourceToken` is the verbatim YAML token (`42`, `null`, `""`).

| Code | Args | Outcome |
|---|---|---|
| `validation::type_mismatch` | `expected`, `actual`, `sourceToken`, `default`? | structured |
| `validation::enum_violation` | `value`, `allowed`, `open`? | structured |
| `validation::out_of_range` | `value`, `min`?, `max`? | structured |
| `validation::held_stored` | — | code-determined |
| `validation::format_violation` | `format` | structured |
| `validation::unknown_card` | `allowed`, `card` | structured |
| `validation::bibliography_disabled` | — | code-determined |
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
| `edit::invalid_label` | `label` | structured |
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
| `parse::payload_not_mapping` | `actual` | structured |
| `parse::kind_in_block` | `kind`? | structured |
| `parse::empty_input` | — | code-determined |
| `parse::unsupported_yaml_tag` | — | code-determined |
| `parse::dropped_construct` | `construct`, `count` | structured |
| `parse::card_id_reminted` | `id` | structured |
| `parse::card_in_html` | `line` | structured |
| `parse::card_line_label` | — | code-determined |
| `parse::card_line_too_deep` | `line` | structured |
| `parse::stray_heading` | `line` | structured |
| `parse::title_in_block` | — | code-determined |
| `parse::unattached_block` | `line` | structured |
| `content::noncanonical_read` | — | code-determined |
| `parse::invalid_structure` | — | fallback |
| `parse::missing_quill` | — | fallback |
| `parse::body_import` | — | fallback |
| `quill::field_unsupported` | `backend`, `field`, `type` | structured, coarser |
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

A `docx::` code's `pages` lists the pages, counted from 1 and ascending, that hold what it reports, and `count` is how many it reports. `kinds` lists the kinds of the fields left out, each one of `checkbox`, `choice`, `radio`, `signature` and `text`.

A `conform::*` code fires only for a value inside a content-bearing field, such as a scalar in an `array` of `richtext`. A top-level scalar the render refuses surfaces as `validation::format_violation` or `validation::type_mismatch` instead.
