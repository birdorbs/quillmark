# Quillmark invariants

The rules a change to Quillmark must keep, the reason behind each, and the designs already weighed and rejected. Each rule here is one the code cannot carry where it is broken: its reason sits in another crate, in a storage promise, or in a design that looks attractive until its cost shows up a release later.

This page does not describe the system. The code, rustdoc, [`docs/`](../docs/) and [`references/`](references/) do that. A rule belongs here only if a capable reader of the code would plausibly break it. A change that breaks one either updates this page in the same commit, with the new reason, or is wrong.

## The architecture

**One markdown parser, run once, at ingest.** `pulldown-cmark` appears once in the workspace, in `quillmark-content`'s import. Every render path walks the content model; no backend parses markdown. The export is the one other caller: it re-imports a line to check itself, because CommonMark emphasis has corners no local rule captures, so export correctness is defined by import and the two codecs cannot change independently.

**Core is single-writer.** A write that names a base, the hash its writer read, lands only while the value still hashes to it; otherwise it is refused with `edit::stale_base`, carrying the current hash, and writes nothing. Core never merges. Concurrent editing, writers that answer late, sessions and history are `@quillmark/collab`'s, over Yjs. Rejected: a merge in core, which would need a history core does not keep and would fork the model collab already owns.

**Writer-supplied bytes pass a header check and a decoded-size budget before any compile reads them.** An attachment is the one input a writer supplies as bytes, so its PNG or JPEG header is read and the bytes its decode allocates, from its pixels, its bits per channel and a PNG's compressed colour profile, are spent against a per-image and a per-session limit before a backend sees it. The limits are the engine's own, the same on every host. Rejected: SVG, which runs a parser and font lookup over writer markup; leaning on a decoder's own limits, which a decompression bomb meets only after allocating; and a budget in pixels, which a 16-bit image overspends twofold.

**Core reads no clock and no filesystem.** The render date is a required input every host supplies, and a session keeps the date it opened with. Disk walking lives in `quillmark`; core builds a quill from an in-memory tree or a `.quill` bundle. Both keep core deterministic and portable to WASM.

**No public signature names a dependency's type.** A third-party type in a published signature chains this crate's major version to that crate's, and to the choice of the dependency at all. YAML errors pass through one adapter for this reason, which also strips the parser's own API names from the message.

## Diagnostics

**Route on `code`, never on message text or type.** Every failure is a `Diagnostic`, and `RenderError` is a non-empty list of them with no taxonomy beyond their codes. Rejected: a failure type taxonomy, which would fork routing between types and codes and which a binding cannot carry anyway.

**A code classifies; it never quotes.** Where a code is minted from a foreign message, as the Typst backend does, it comes from a closed set keyed on the message's shape, with one residual code for the rest. A code spelled from the message would put author text, a searched path or a symbol name, into a routing key and give the key one value per input.

**One address crosses.** Every address that reaches a consumer, on a diagnostic, a mutator error or a region, is a `DocPath`, minted by one serializer, so a click and the diagnostic on the same place compare equal. The plate grammar (`$cards.<kind>.<ordinal>`) is published in every quill and keeps its spelling; it translates to a `DocPath` at the boundary and never crosses itself.

## The schema and the render

**The commitment ladder: authored › `default:` › blank.** The render fills every absent value from the first source that has one. Quillmark never writes a `default` or a blank into a document. A persisted blank is indistinguishable from an authored empty, so it erases the absence signal and blinds a later schema migration to author intent, and a persisted default freezes it against a quill change.

**Null ≡ absent, finally.** A present-null value and an omitted one are one state, on every surface. `removeField` is the one unset verb. Rejected: a tri-state absent/null/value, which doubles every field's state space for one rarely authored distinction and makes a loaded-then-saved document sprout `field: null` lines. A `Quill.yaml` declares rather than answers, so a key left blank there is an unfinished line: the loader refuses it wherever `quill.schema.json` does, since a quill once read with it could never be refused later. A card's bare `body:` is a declaration, and loads.

**A blank is a property of the field, not a member of its domain.** An enum's blank is `""` and is never in `values:` (a load error), because a blank inside the domain is a real choice nobody made, and a cosmetic reorder of `values:` would change what an unanswered document renders. At `integer`, `number` and `boolean` the blank reads as an answer, so a field whose plate must see "unanswered" declares itself optional, `t?`, which renders `none`. Rejected: a uniform `none` blank, which Typst arithmetic and comparison reject, costing every plate the totality the blank exists to buy.

**A render fails only where Quillmark would have to invent what the author wrote.** Malformed input, a value that will not read as its type, one outside the domain its field declares, or markup the grammar cannot read, is fatal. Unanswered input blank-fills. Unclaimed input, an undeclared key or a card of an unknown kind, warns and lets the document render: it never reaches the plate, and stays in the document for a later schema to read. A line break in a one-line `text` folds to a space and warns. Malformed is fatal because the plate is total: every substitute (the blank, the default, a guessed coercion) asserts something the author did not write.

**A number's bounds are its domain; a cap on a count is not.** A plate is written for the domain its field declares: it branches on an enum's `values:` and computes with a number inside its `min:` and `max:`, so a value outside either is refused, on `validate` and the render alike.

- Bounds that leave out `0`, a number's blank, need a `default:` or `t?`, or the quill fails to load: no plate reads a number its field refuses.
- A `max:` that counts elements or characters is what the page holds, so passing it warns and the plate decides what happens to the surplus.

**A reference or a bibliography entry that cannot be read warns, and never fails a render.** A paper is rendered while it is being written, so a reference to a figure not yet added is a normal state. The reference draws as it was typed, which invents nothing. A bibliography is read entry by entry for the same reason: one bad entry in a library exported from a reference manager drops with a warning, and the rest are cited. Where one field is at fault, only the field drops, and nothing Typst would read is dropped. Rejected: handing the field to Typst whole, where one bad entry fails the document.

**A backend id is one `snake_case` word, and every other spelling is reserved.** Each quill writes its id down and names a section after it, so the grammar may loosen and never tighten: a vendor-qualified id can arrive later without meeting one already in use. An id no built-in backend has still loads, unwarned, since the engine a host renders with is what knows its backends; a render refuses it as `engine::backend_not_found`.

**A backend answers with values; the session owns the state.** `Compiler::compile` turns a plate into an immutable `Compiled`, and `LiveSession` types the document into that plate, decides which compile is served, holds the document and the attachments, and diffs page digests into what an edit changed. So keeping the last good compile through a failed edit is written once, and each backend gets it. Pages are optional on a `Compiled`, since a backend may emit a format with none. Rejected: a session trait each backend implements, under which every backend rewrites the swap, the attachments and the dirty pages, and a format without pages has to invent them.

**A backend reads the plate, never plate JSON.** The plate is the document typed by its quill, built once in core: each value carries its declared type, its schema and both its addresses. So no backend infers a type from a value's shape, where a date and a word are both a string and a matrix member and an object both a mapping, and none reads the schema a second way to find out.

- A backend matches the values with no wildcard, so a new type stops its build until it answers for it, as its refusals do.
- What the quill does not declare has no type, so the plate leaves it out, and a template cannot come to depend on a key no schema promises it.
- `compileData` is the plate printed as JSON, so a host sees what a backend reads and nothing it does not.
- Rejected: the JSON beside the typed values as an escape hatch. A backend reaches for the untyped form wherever it is shorter, and an undeclared key is back on the page.

**A compile reads its input alone, and a backend loaded on its own brings its own core.** `Backend` is a Rust trait over the whole `Quill`, and a compile is synchronous: it fetches nothing and calls back to no host. A module loaded apart from the page, as the npm package's render build is, holds its own copy of core, so what crosses into it is a quill's files and a stored document, never the trait. Rejected: a trait narrowed to plain data so that a plug-in can cross at it, which each backend would pay for by reading the quill's schema a second way; and a host callback during a compile, which makes every session asynchronous.

**Coercion is the type predicate; validation reads its result.** Validation judges each value in the form the render floor builds, so a type has one predicate. Document payloads are lenient (a bare scalar where text is expected, a one-element list), while schema literals are strict, so a schema never teaches authors a spelling it would refuse.

**Blank-fill is total at every depth.** A declared address is present on the plate however much of its container the document left out, so a plate reads it directly, never through a guarded accessor. This holds because a literal is declared where its value position is (a `default:` on a typed dictionary is a load error) and absence is inherited: each value position below an absent container cuts its own ladder.

**Variants open at most one level of conditionality.** An enum's `variants:` may sit on a card field or a typed dictionary's property, and is refused in an array element, a matrix column or another variant's field, a ban inherited by any object inside them. One level is what lets a form bind once at open, a plate branch once with no guard inside the branch, and one name be one field across worlds. A value stranded in a world the discriminant left is kept and warns, rather than being dropped at coercion, so flipping the discriminant and back loses no answers.

**The plate contract.** A quill's plate must render the empty document, its `$quill` and nothing else. A plate branching on an enum covers `values ∪ blank` exhaustively, since an `else` renders a member nobody chose. It reads a variant's fields only inside the branch that selects them. `quillmark check <quill>` holds a quill outside the fixtures to this.

**A backend answers for each declaration it does not render, and a refusal fails the quill.** `Backend::refuses` is asked about every field at every depth and about each slot, so what a quill declares reaches the page or stops the load, and never renders as nothing. A backend matches the declarations and the field types with no wildcard, so a new type stops its build until it answers.

- The built-in backends' answers are one table in core, because a quill loads with no backend at hand. A refusal only a backend held would leave an author a quill that loads and cannot render.
- A backend core does not name is asked when a session opens, under the same codes. Its quill loads unwarned until then.

**An acroform quill declares only what its boxes answer as typed text.** No card kind, no `title:`, `body:` or `bibliography:`, no open matrix, and no `richtext`, `datetime`, `image` or array of anything but one-line `text` or records, refused at load. A form is a fixed set of boxes, each printing one run of typed text, so any other value is one a reader could enter in an editor and never see on the page, or in the PDF's own box and not type at all. Rejected: binding card slots by `$cards.<kind>.<n>`, since a card added past the last slot prints nowhere; and richtext lowered to plain text, whose markup the page never draws and a box cannot type.

**A stamped form opens as Quillmark drew it.** Every filled widget carries a complete appearance, and `/NeedAppearances` is written only where a value holds a character no form font draws. The flag has a viewer redraw every box on opening, in a size and font of its own: poppler's text ran into the rule below, and Chrome dropped the "ễ" of a name. A value that nearly fills its box also names a size in `/DA`, a whole number that leaves 4 pt clear: Preview on a Mac redraws every box whatever its appearance, rounds the size it is given, and at an auto-size drops the words past the edge. Rejected: a size in every `/DA`, which stops a value typed longer from shrinking to its box.

**A declared type change is a new quill version.** The next bound load rewrites every stored value in a retyped field, and scalar to content is lossy: markup in the string is consumed as structure. Nothing enforces the version bump, because an in-place schema edit at the same version matches every check.

## The content model

**One spelling per value.** A write decodes only a value in canonical form and refuses any other; `normalize` is the producer's verb. A key the value has nothing for may be absent, `null` or empty, which a hand-built value spells freely. Decoding then encoding is the identity but for those, and equal values serialize to equal bytes. A stored value is read leniently: one not in canonical form is rewritten to it with a `content::noncanonical_read` warning, so the host stores the row again.

**Every id Quillmark mints is a function of the values in play.** None comes from an RNG, clock or process state, so the same markdown imports to the same bytes and hashes hold.

- An import mints structural ids positionally, past the highest number the value holds.
- A write mints a new block's id from a digest of the value it lands on, so a retired block id returns only on a write against that same value, and a writer naming one is refused rather than landing on a stranger. Rejected: a stored high-water mark, state the value would carry for no reader but the minter.
- A card of a document read whole that spells no valid `$id` mints one from a hash of the first index no card holds, so equal markdown parses to equal ids and a row stored without them loads the same each time. That sequence does not change.
- A card a write adds mints from a digest of its content and the ids beside it, never by position: a host keeps comments under a removed card's id, and the first free position is that card's. The id returns only to an equal card placed where the removed one was, among the same cards. Rejected: remembering removed ids, stored or in memory, by which equal documents would answer one write with different ids.
- Anchor ids are the host's: no content determines what a comment refers to, so Quillmark mints none.

**The change laws hold for every change.** Applying a change and then the inverse its apply answers is the identity; compose agrees with applying in sequence; position mapping agrees with apply; parse and serialize round trip; every change yields a valid value or fails and changes nothing; repair is total and deterministic. They are property tests, and a change that breaks one is wrong.

**A figure is one image, table or code block and at most one caption, and any other shape is stored and reads as its blocks.** A change can delete the image or split the caption, so a figure container around anything else is admitted, and so is a caption outside a figure, which reads as a paragraph. Repair rewrites neither. Rejected: refusing them, which loses the edit, and unwrapping them in `normalize`, which made the result of two changes depend on the shape between them, and broke the compose law.

**Markdown is a projection, not storage.** A round trip loses anchors, ids, constructs markdown cannot spell and the author's exact spelling. A write that must keep them goes through `apply`, or through the annotated read, whose tags a revise reads back. A revise, a replace or a writer's `set` over the value that would remove an `x-` island refuses, since markdown cannot spell one and its writer may never have seen it.

**No silent drop.** For every construct, quill and backend, the outcome is honored, declined with a signal, or refused at the write. A surface that cannot spell a construct carries it opaquely or refuses; it never re-encodes without it. The parity corpus (`crates/fixtures/resources/parity/`) pins every construct on every surface.

## The Markdown file

**`# kind ::` opens a card, and any other `#` below the title is a heading of the text it stands in.** A heading's level is its number of `#`, as CommonMark counts, so a body may open at level one, as most do. The `::` alone marks a part: a `#` heading in a card's text ends no card and draws no warning, though it looks like the next part. Rejected: keeping level one for the title and cards, which warns on files a save writes and prints a body's sections as subsections where a quill styles level one; and warning in a card's text alone, a second rule for a line the `::` already tells apart.

**The document card's line is a card's line, `# document :: Title`, and is left out where there is no title.** One form is written for every card. A bare `# Title` that opens the file reads as that line, so a file kept for GitHub shows an ordinary title: only the title may stand above the block that names the quill, so it could mean nothing else. Rejected: writing the bare form, a second spelling for one card's line.

**One form is read, and the block that declares `$kind` is refused.** A file in that older form reads as text with its cards lost where nothing refuses it, so the error names the `#` line to write, for a fields block and for any `~~~` block at column zero. Rejected: reading both forms, under which whether a `~~~` block is a card turns on its text, a sample of one form cannot be shown in the other, and a writer that has learned the older form never leaves it.

**A heading that is nearly a card line warns and stays text.** `## finding :: X`, an indented card line, `# two words :: X` and a fields block under no `#` line each have a likely meaning and a literal one. On the file's first line a bare level-one heading is the document's title, however near a card line, and draws no warning. The literal one is kept, since a guess would move text into another card; the warning shows the line that opens one. A line that is a card line in all but its kind's spelling is an error, because its fields would print as code.

## Storage

**A stored row is a versioned envelope, frozen per tag.** Every blob carries a `schema` tag, and each tag has its own DTO tree, never changed once shipped. Readers dispatch on the tag and refuse an unknown one rather than guess. The tag is a hand-set constant tied to the last wire change, not the crate version.

**A row names the document card `main`.** Everything else says `document`, and the storage boundary translates. Renaming the key would mint a tag, move every hash and refuse new rows to older readers, for a word no reader of a document sees.

- `document` and `main` are both reserved as card kinds, so neither word names two things on either side of that boundary.
- A row may hold a card of kind `document`, stored where that was a kind like any other. It loads as `document_` with a warning, since refusing the row would lose it.

**Serialization is byte-deterministic within a tag**, which content hashing depends on. Outside content, order is insertion order, because payload item order is source order and matters. Inside content, every object's keys are sorted, because order there carries no meaning.

**A stored row stays readable within a major release, from 1.0.** Before 1.0 the format is still being shaped: a breaking release may change it or retire a tag, and its migration guide says how to rewrite stored rows. From 1.0, within a major:

- the lenient read of a non-canonical value stays, however long ago it was stored;
- a bound a stored value is read at only loosens, since a lowered bound makes a stored row unreadable;
- a legacy tag's reader stays; a tag retires only in a major release, because Quillmark cannot count its hosts' rows;
- a change to the content encoding stays readable permanently, because content inside an untagged payload value is reachable by no migration hop.

**Adding a built-in vocabulary member, or letting one sit where it could not, is a storage-version event.** Block kinds, container kinds, mark types and island types are closed sets, and a name outside them refuses the row, as an island in a slot does in a build whose slots take none. Projecting an unknown kind as a paragraph would move canonical bytes on a read with no edit. A name under the reserved `x-` prefix is not a member: it rides as written, so a construct that must open in an older build ships under an `x-` name first.

**A card's title answers to the field name `title`.** The title is a slot of its own beside the kind, the fields and the body, one line of formatted content. A read or write of the field `title` reaches it, a row and a source that spell it as a field load it there, and a kind that declares a `title` field reads it as that field's type, so a quill written before titles prints what it printed. A value no title can hold stays a field, for validation to report where a silent drop would lose it. A kind that neither describes a title nor declares the field prints none, and says so nowhere: a title organizes a document for its writers too.

**What a title holds is what prints, and a blank one prints nothing.** A writer sees in the document every title the page has, and clearing one hides it. So a seeded card is given a real title, its seed's or its kind's label, rather than a name that stands in while it is blank. Rejected: a `default:` printed over a blank title, under which no writer can hide a heading; and telling a blank title from one never set, which a file without a title line cannot spell.

**A `default:` on a field named `title` is for rows stored before titles, and nothing else reads it.** Those rows tell a title never set from a blank one, and printed the default for the first, so they keep that heading. It is taken off the field at load, so no page and no schema shows it. The document remembers which titles it is owed only until it is stored, so a host conforms such a row as soon as it loads it. A refusal of the key waits until no such row is left.

**A title rests as one line of rich content, never as a string or under a codec.** A string given as one is Markdown at every door but two. An older row's string is its literal words, since the rows that hold one print it so on a `text` field, and a quill's write to a `text` field named `title` is literal by the field's type. Such a field prints the title's plain words, and one that is no line of text is refused at load. A string holding a line break is no title at any door. A write with no quill at hand is silent about what Markdown drops. Rejected: keeping the string until a quill reads it, which gives one title two stored forms, two hashes and two places in a file.

**A card's label is a slot of its own, written on its line.** It names the card for a reader's reference, as a heading's names the heading, so it is spelled as one and moves, copies and is deleted with the card. It is no part of the title, so a rename keeps it. Rejected: the card's `$id` as the name, a token minted for tools that no writer can spell from memory and that a copied card must not keep; a label minted from the title, which a rename breaks; and a key in the fields block, a second spelling for what the line of every other heading says.

**Closed envelopes, opaque carriers.** An unknown key on a content object refuses at a write's decode, so a newer build's key fails loudly in an older reader. Island props and `x-` attrs are opaque and round-trip untouched, except the key an image names its attachment by: `src`, which the lenient read takes from a `url` stored before 0.153, since that content can sit in an untagged payload value.

**A hash holds within one storage tag.** `Document::hash` digests the tag, so a storage bump moves it for an equal document.

## Comments

**The thread lives outside the document.** A comment is a thread the host stores, joined to the document by one anchor whose id is the thread's id. No body, author or status enters content, so a reply never moves the document's bytes.

**A write never deletes a thread.** Every write's receipt names each anchor it dropped. A value written whole keeps an anchor it does not name where the text survives, since a form or an editor writes back what it read without the comments it cannot show. A dropped anchor is placed again by `reattach` or reported orphaned, and the thread stays in the host's store either way.

**Re-attachment is exact or nothing.** `reattach` places an anchor only where its quote and context are found exactly once, and is at least as strict as revise's own floor for moving one, or it would undo that refusal. Rejected: nearest match, partial quote and edit distance, each of which attaches a comment to text it never discussed.

## The bindings

**Every binding verb is identical to core, or names its one forced difference**: an FFI constraint, a language idiom, or a surface the binding omits on purpose. WASM is the reference surface and new contract work lands there first; Python mirrors it within storage, render and the writer.

**A binding speaks its host's units.** Storage and core count Unicode scalar values. WASM converts to UTF-16 code units and Python speaks code points, at every surface that takes or answers an offset.

**The `init` gate is the only way into WASM.** The core surface is reachable only from what `init` resolves to, so a call before instantiation is unwritable rather than a convention. The package builds with `--target web`. Rejected: `--target bundler`, whose fix rewrites the wasm import to a top-level await that lands on every consumer's static module graph.

**The render build's allocator is its memory bound.** It counts live bytes and refuses an allocation past 2 GiB, which traps the module as running out of linear memory does. Typst cannot fail a render cleanly on memory, so the bound is a trap, not a diagnostic. Another allocator in that build must keep the count, or the bound is gone.

**A worker session is the live session, awaited.** `WorkerEngine` runs the same render build in a Web Worker, for a page that must not wait on a compile. Its session has the live session's members and answers. What a page lays itself out by comes back with each compile and reads at once; the rest is a promise. No backend and no core type knows a Worker exists: a session stays synchronous in Rust, and the binding puts the thread between them.

Rejected:

- an asynchronous session in core, which every backend would implement for one host's event loop;
- making the one WASM session asynchronous, which breaks every host for the few that need it, and Node, where a session has no thread to spare a keystroke from;
- WASM threads, whose shared memory asks the page for cross-origin isolation.

**What a `WorkerEngine` carries crosses as data.** A handle, a function or a canvas stays on the page. So a paint answers pixels, which the page draws, and a backend that is to run in a Worker is one a Worker can load by address.

**`Engine` takes no backend and no address for its render build.** A backend added on npm is to name its own files and formats as data, the built-in build among them, so an option for the built-in file alone would be a second way to say it. Rejected: `backends: { id: { load, formats } }`, whose loader is a function no Worker takes, whose formats a host retypes and can get wrong, and whose key is a backend where the unit loaded is a build holding two.

**Exactly one copy of the WASM package per process.** Two copies are two linear memories and two `Document` classes, and every seam taking a handle refuses one from the other copy.

## Preview

**A paint is a complete raster, and the painter owns the canvas.** The consumer never composites; regions are an overlay sidecar, never a compositing input. Rejected: a per-session raster cache, whose per-page buffers bring back the unbounded memory the viewport-bounded design exists to avoid; canvas as an `OutputFormat`, which would leak `wasm_bindgen` into core.

**A region comes only from what the plate declares**: ink generated through the helper, a `qm.region` claim, or a form widget. Rejected: inferring a region from plate syntax, whose lexical extent is not provenance and moves when a plate is rewritten into an equivalent form.

## The Typst backend

**A declared type means the same thing at every depth.** Every type lowers to its native Typst value unless it has a canonical rendering, and only content does; a date lowers to a native `datetime`, because every rendering of a date is the plate's typographic decision. The lowering matches the typed value the plate holds, never a table of field names, which is what makes it depth-invariant.

**Every Typst figure a content figure lowers to has a number.** Journal templates write one `show figure` rule and call `numbering` in it, so a figure with `numbering: none` fails their render. A figure with neither caption nor label lowers to a plain block. Rejected: an unnumbered figure with a caption, which no spelling gives.

**A document has one bibliography, a slot of the document beside its cards.** A key then names one work wherever it is cited, and an author adds a source in one place. The quill declares the slot, and a document's text stays in it under a quill that does not. It is a peer of the document's title and body, not of its fields, which every card kind has. Rejected: a field type, under which a quill declares two and a key can name a work in each; a bibliography per card, which makes a citation's meaning turn on where it stands; and an opaque string in a field, which no editor or citation picker can find.

**A citation is never printed as its year alone.** Typst's `year` form drops the page a writer gives with it, and in a numbered style it prints a year that matches nothing in the bibliography. Rejected: `[-@key]` as the year in parentheses, as Pandoc prints it, since the engine cannot tell an author and year style from a numbered one.

**A body holds only paper constructs whose design is settled.** Every later version has to read what a document stores, so adding one later is cheap and removing one is not. Left out for now: figures side by side with lettered parts, figures of several blocks, a figure kind the writer names, a reference by its number alone, and words before a citation inside its brackets, which Typst has no option for.

**Paper constructs lower to Typst's own `figure`, `ref` and `cite`, and a plate changes their look with Typst's rules.** A published template then works unmodified. Rejected: helper settings for a figure's name or a reference's look, a second way to say what `set` and `show` rules say.

**A card's label rides on its title's ink, and what the plate prints that in is what a reference names.** Only the plate knows whether a title becomes a heading, a caption or a line of text, so a reference looks for the heading or figure around the title and reads its number. So a published template works unmodified. The labelled title stays equal to the same words without the label, because a template may match on them, as IEEE's does to leave the number off "Acknowledgment". Rejected: a key by which a quill opts a kind in, which leaves references broken in every quill whose author did not think of them; and a helper call around the heading, which a plate can forget.

**A label is looked up in the reference's own card, then in the document's order.** Two cards written apart, or one copied, repeat a label without meaning to, and each one's text means its own. A reference from a third card still finds one, and every repeat warns. Rejected: the first in the document alone, which prints a wrong number in the copy; and a label seen only in its own card, which leaves no way to refer across cards.

**BibTeX and labels are read in the Typst backend, not the core.** The parser would add about a tenth to the core WASM module every editor downloads, to answer what only a render asks. So `Quill::validate` does not report an unresolved reference; a session's warnings do.

**Ink is addressed, not carried on the value.** A plate computes with `qm.data.x` and prints with `qm.ink(..)`. Ink born at its generated entry survives being passed through a binding, a parameter or a vendored package, and gives each card's field its own identity, which is what makes regions work.

**An image reference names an attachment the host supplies, never a quill path or a network address.** A document is quill-free but for `$quill`, which is a selector, so a path into one quill's file tree would bind documents to something nothing versions, and a fetch would make a render read the network. The host supplies each key's bytes with the session and adds or removes one later, and a key with no drawable bytes draws nothing and warns on the field naming it. Rejected: resolving a reference against the quill's assets or a document's directory inside the engine; a CLI reads files beside the document and supplies them as attachments, confined to that directory.

**A key is a relative path in one grammar, checked once in core.** Segments of ASCII letters, digits, `.`, `-` and `_`, joined by `/`, none empty, `.` or `..`, at most 255 bytes, so a host can store a key as a file path. Any other string draws nothing and warns `image::invalid_key` where it is named; `references` omits it, and the typed write and every verb handed bytes under it refuse it. The rest is reserved, so the grammar may loosen and never tighten. Rejected: opaque keys, which left each host to guard `..` and absolute paths itself; and normalizing a string into a key, which lets two spellings name one image.

**Escaping is total and one character to its bytes.** Document text can inject no markup, and the per-segment source map that click-to-caret reads stays exact. Smart quotes pass through, so the quill decides them with a set rule.

**One address grammar, two implementations.** The plate helper and core's `QuillConfig::field_at` each implement the schema address grammar, and a test holds both to one table, so one address binds on either backend. Rust code that resolves an address calls `field_at`: acroform binds by it, and a Typst widget's inherited tooltip reads its description through it, so a third walk would be a third implementation the table does not hold.

## Word export

**Word structure comes only from tags.** A paragraph, heading, list number, table or piece of page furniture in a Word file is what an element tag Typst leaves in the frames, a probe the backend adds, or a hint the quill emits says it is. Positions fill in numbers only: indents, spacing, tab stops, widths. A tolerance may decide a number, never a kind. Rejected: structure inferred from where ink sits or how a package spells it, which failed on each quill a rule had not been fitted to.

**A page number is found where the source reads the page counter.** A glyph's span is Typst's own record of the expression that made it, so a number from `counter(page)` or `here().page()` is a page number as surely as a tag says so. A name is followed only to the one `let` in its own file that binds it. Rejected: following names into other files, as into a package's helper, where what a name binds is the evaluator's to say.

**The Word writer knows no Typst and no quill.** `quillmark-docx` depends on no Quillmark crate, and on Typst only through its `typst` feature. The reader behind that feature alone names a Typst type, element or field; the layout tree, lowering and writer never do. Lowering never branches on a quill and holds no quill's constants. A Typst upgrade then touches only the reader, and lowering is tested from layout values built in Rust. The feature is on by default, since the Typst export is what the crate is published for; the workspace requires the crate without its defaults and the backend turns the feature on, so CI builds the crate alone with it off.

**The Word writer has its own version.** `quillmark-docx` is released on its own line, with its own changelog and tag. Its users judge it by its semver, and a Quillmark break elsewhere would otherwise force a major bump on a crate it never touched. A Quillmark release publishes no docx, and refuses to tag while the docx it builds is unreleased or changed since its release: its crates publish against the docx crates.io holds, so an unreleased fix would reach none of its users. Rejected: the workspace version, which bumps the crate with every release; and a Quillmark release that publishes the docx too, which couples the two lines again.

**`qmdocx` is released with the writer, at its version.** `quillmark-docx-cli` is on the docx line, bumped and published with `quillmark-docx`, and requires it with `=`. So a command's version names the export it runs, and a fix to the export reaches its users in the next docx release, not the next Quillmark one. Rejected: a `[[bin]]` in `quillmark-docx`, whose command-line dependencies a library user would build too, since cargo has none for a binary alone; and a `qmcli` verb, which ships the export at Quillmark's cadence and under its name.

**The docx semver covers the Typst export, and the writer changes in a minor.** The contract is what the crate's README names. The layout tree, the model, lowering and the writer are public for the backend and its tests, hidden from the crate's documentation, and change in a minor release, never a patch. So the workspace requires the crate by a tilde range. Rejected: a caret range, under which a docx minor that reshapes a hidden type stops a published backend from compiling; and a semver promise for the writer's types, which each reader fix reshapes.

**A Typst minor is a docx major.** `export` takes Typst's types, and a caller compiles with the same Typst. Rejected: a feature per Typst minor, which asks for a reader per Typst kept compiling side by side.

**Word export is a best effort, never a perfect copy of the page.** Word lays text out by its own rules, so no export can match Typst everywhere, least of all in how text flows. A difference in flow is expected and is no defect by itself. A fix earns its place by what a person who edits or reads the file gains, weighed against what it adds to the export. What the file loses still falls under "No silent drop". Rejected: chasing the PDF case by case, which adds a probe or a special case for each layout and makes every other document pay for it.

**A Word file carries what a paragraph property can hold, and leaves line and page breaks to Word.** Positions, the space between elements, indents, alignment, number formats, keeps and forced breaks are carried as measured, which is what a document standard is made of. Which word ends a line and which line ends a page are Word's. Rejected: Typst's own line and page breaks, which hold only if the quill adopts Word's line model and moves its PDF ink to do it.
