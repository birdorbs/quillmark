# Quillmark invariants

The rules a change to Quillmark must keep, the reason behind each, and the designs already weighed and rejected. Each rule here is one the code cannot carry where it is broken: its reason sits in another crate, in a storage promise, or in a design that looks attractive until its cost shows up a release later.

This page does not describe the system. The code, rustdoc, [`docs/`](../docs/) and [`references/`](references/) do that. A rule belongs here only if a capable reader of the code would plausibly break it. A change that breaks one either updates this page in the same commit, with the new reason, or is wrong.

## The architecture

**One markdown parser, run once, at ingest.** `pulldown-cmark` appears once in the workspace, in `quillmark-content`'s import. Every render path walks the content model; no backend parses markdown. The export is the one other caller: it re-imports a line to check itself, because CommonMark emphasis has corners no local rule captures, so export correctness is defined by import and the two codecs cannot change independently.

**Core is single-writer.** A write that names a base, the hash its writer read, lands only while the value still hashes to it; otherwise it is refused with `edit::stale_base`, carrying the current hash, and writes nothing. Core never merges. Concurrent editing, writers that answer late, sessions and history are `@quillmark/collab`'s, over Yjs. Rejected: a merge in core, which would need a history core does not keep and would fork the model collab already owns.

**Writer-supplied bytes pass a header check and a pixel budget before any compile reads them.** An attachment is the one input a writer supplies as bytes, so its PNG or JPEG header is read and its decoded pixels are spent against a per-image and a per-session limit before a backend sees it. The limits are the engine's own, the same on every host. Rejected: SVG, which runs a parser and font lookup over writer markup, and leaning on a decoder's own limits, which a decompression bomb meets only after allocating.

**Core reads no clock and no filesystem.** The render date is a required input every host supplies, and a session keeps the date it opened with. Disk walking lives in `quillmark`; core builds a quill from an in-memory tree or a `.quill` bundle. Both keep core deterministic and portable to WASM.

**Every reader of a quill leaves out the same paths.** `Quill::from_tree` drops what `QuillExclude` leaves out, so a tree from the Rust walk, a JS walk, a bundle or memory loads as one quill. `out/` among the reserved paths is where a tool writes what it makes from a quill it runs inside. `exclude` is the `Quill.yaml` key whose witness is a quill packing its own render, and it is inert on the plate, the editor, the authoring schema and `validate`.

- A walk asks the same matcher before it reads a file, through `Quill.excludeOf` in JavaScript, so an excluded file is never read.
- A walk refuses a tree over the bundle budget, naming the file that crosses it, so a quill on disk is what a `.quill` can carry.
- Rejected: `.quillignore`, a second file with a hand-rolled parser and no user; leaving out render-named files such as `<name>.pdf` by default, which drops a file a plate may embed without a word; a filter in the walks alone, under which the tree a JS tool packed and the quill the engine loaded could differ.

**A `Quill` is data.** It holds its file tree and parsed config, tagged with a declared backend id, and needs no engine or backend to construct or read. The `Engine` resolves the backend at render time, so whether a quill can render is the engine's answer, never the quill's.

**Backends are an in-workspace seam, not an extension point.** Registration is private and a session is built only from a hidden handle. A quill declares exactly one backend, so rendering one schema two ways is two quills. Preview (`page_size_pt`, `render_rgba`) is required of every session rather than declared, so a `None` from either says only that the page is out of range.

**No API stability promise before 1.0.** The workspace bumps its minor on nearly every release, which Cargo reads as a major for a `0.x` crate. `#[non_exhaustive]`, a sealed `Backend` and a semver-checks gate each promise a compatible release that a `0.x` cadence never makes; all three are the 1.0 tag's decision.

**No public signature names a dependency's type.** A third-party type in a published signature chains this crate's major version to that crate's, and to the choice of the dependency at all. YAML errors pass through one adapter for this reason, which also strips the parser's own API names from the message.

## Diagnostics

**Route on `code`, never on message text or type.** Every failure is a `Diagnostic`, and `RenderError` is a non-empty list of them with no taxonomy beyond their codes. Rejected: a failure type taxonomy, which would fork routing between types and codes and which a binding cannot carry anyway.

**Fatal means won't render, in both directions.** There are two severities and nothing else: `Error` blocks the stage that raised it, `Warning` never does. A fatal `validation::*` diagnostic means the document does not render, and a document that does not render carries one. Rejected: lint levels, warning promotion and a strict mode. A host that needs a warning to fail treats that code as an error itself.

**A code classifies; it never quotes.** Where a code is minted from a foreign message, as the Typst backend does, it comes from a closed set keyed on the message's shape, with one residual code for the rest. A code spelled from the message would put author text, a searched path or a symbol name, into a routing key and give the key one value per input.

**Codes are a published vocabulary.** [Diagnostic Codes](../docs/reference/diagnostic-codes.md) lists every code. A code leaves only in a release whose migration guide names it.

**The args contract.** `message` is the canonical English and `args` is what it interpolates, so a consumer with its own string table selects a sentence by `code` and fills it from `args`.

- Quillmark prose never rides under a key. Text minted per site stays in `message`; a coarser sentence the consumer owns beats a fluent one half in the wrong language.
- Values keep their JSON shape, since joining and pluralizing are locale decisions.
- `hint` is a function of `code` and `args`, so a datum a hint branches on is an arg. Rejected: a `hint_code`, which would be derived state on the wire.
- `path` is never an arg.
- Per code, keys are append-only and never retyped, and value spellings are as frozen as keys. A rename is a `!` change.

The table of codes and keys lives in [Diagnostic Codes § Args](../docs/reference/diagnostic-codes.md#args), and a test holds it to what the code mints. That test cannot catch a rename, which edits both sides in one commit, so the keys a named consumer outside this repository reads are pinned by a second list that does not move with the table.

**A warning rides the carrier of the stage that raised it.** Load warnings ride the quill, parse warnings the parse result, a markdown write's its receipt, and a compile's the session's current compile. A render reports what the render sees, and a session's warnings swap with its compile, so a failed edit keeps the last good set.

**Conform warns where a write would refuse.** For a value the strict write would refuse, `Quill::conform` raises that write's `edit::*` diagnostic re-namespaced `conform::*` and demoted to a warning, args and path intact, and leaves the value as authored. An ingestion pass must open a document it can repair, not reject it.

**One address crosses.** Every address that reaches a consumer, on a diagnostic, a mutator error or a region, is a `DocPath`, minted by one serializer, so a click and the diagnostic on the same place compare equal. The plate grammar (`$cards.<kind>.<ordinal>`) is published in every quill and keeps its spelling; it translates to a `DocPath` at the boundary and never crosses itself.

## The schema and the render

**What earns a `Quill.yaml` key.** A key earns its place when some surface is otherwise *wrong*, not merely underserved, and wrong needs a witness: a document that overflows, misrenders, validates falsely or is edited by the wrong control. A key then states its behavior on all four surfaces (plate, editor, authoring schema, `validate`), and "inert here, deliberately" is a valid answer that is written down. A preference is not a witness: a key costs its teaching surface from the day it exists.

**The commitment ladder: authored › `default:` › blank.** The render fills every absent value from the first source that has one. Quillmark never writes a `default` or a blank into a document. A persisted blank is indistinguishable from an authored empty, so it erases the absence signal and blinds a later schema migration to author intent, and a persisted default freezes it against a quill change.

**Null ≡ absent, finally.** A present-null value and an omitted one are one state, on every surface. `removeField` is the one unset verb. Rejected: a tri-state absent/null/value, which doubles every field's state space for one rarely authored distinction and makes a loaded-then-saved document sprout `field: null` lines.

**A blank is a property of the field, not a member of its domain.** An enum's blank is `""` and is never in `values:` (a load error), because a blank inside the domain is a real choice nobody made, and a cosmetic reorder of `values:` would change what an unanswered document renders. At `integer`, `number` and `boolean` the blank reads as an answer, so a field whose plate must see "unanswered" declares itself optional, `t?`, which renders `none`. Rejected: a uniform `none` blank, which Typst arithmetic and comparison reject, costing every plate the totality the blank exists to buy.

**A render fails only where Quillmark would have to invent what the author wrote.** Malformed input, a value that will not read as its type or markup the grammar cannot read, is fatal. Unanswered input blank-fills. Unclaimed input, an undeclared key or a card of an unknown kind, renders and warns, and stays in the document for a later schema to read. A line break in a one-line `text` folds to a space and warns. Malformed is fatal because the plate is total: every substitute (the blank, the default, a guessed coercion) asserts something the author did not write.

**Coercion is the type predicate; validation reads its result.** Validation judges each value in the form the render floor builds, so a type has one predicate. Document payloads are lenient (a bare scalar where text is expected, a one-element list), while schema literals are strict, so a schema never teaches authors a spelling it would refuse.

**Blank-fill is total at every depth.** A declared address is present on the plate however much of its container the document left out, so a plate reads it directly, never through a guarded accessor. This holds because a literal is declared where its value position is (a `default:` on a typed dictionary is a load error) and absence is inherited: each value position below an absent container cuts its own ladder.

**Variants open at most one level of conditionality.** An enum's `variants:` may sit on a card field or a typed dictionary's property, and is refused in an array element, a matrix column or another variant's field, a ban inherited by any object inside them. One level is what lets a form bind once at open, a plate branch once with no guard inside the branch, and one name be one field across worlds. A value stranded in a world the discriminant left is kept and warns, rather than being dropped at coercion, so flipping the discriminant and back loses no answers.

**The plate contract.** A quill's plate must render the empty document, its `$quill` and nothing else. A plate branching on an enum covers `values ∪ blank` exhaustively, since an `else` renders a member nobody chose. It reads a variant's fields only inside the branch that selects them. `qmcli check <quill>` holds a quill outside the fixtures to this.

**A `default:` is an answer; a `seed:` is a prompt.** A default is what an unanswered field renders and is never persisted. A seed is starter content written into a new card, which then belongs to the card. A seed equal to what the field renders anyway is refused at load, since it freezes that floor into every card.

**Content fields are stored per codec, and the schema decides the codec.** Every content field is stored as a canonical content object, and a `text` field's spells `codec: "plain"`, so a schema-free path keeps the literal codec. `Quill::conform` derives the stored form from the current schema and value alone, holding no record of the type a value was written under.

**A text field has a type and a shape, and neither bends the other.** `type` says how characters are read, `text` literally and `richtext` as marks. `shape` says how much the value holds: `line`, `lines` or `blocks`, each holding all the one before it does. A newline and a blank line mean the same in every shape that holds them, and the body is a `richtext` of `blocks`. Syntax a shape does not hold is text, so a recipient numbered `1.` in a `lines` field is never a list. The schema-bound readers escape it in the source before the one parser runs, and a schema-free read takes a value as blocks. Rejected:

- A boolean `multiline`: formatted lines had no spelling, so a quill declared blocks and its plate split paragraphs back into lines.
- A line count such as `lines: 1`: it caps length and says nothing of structure.
- A newline rule per field: one keystroke meant two things across the fields of a form.

**A declared type change is a new quill version.** The next bound load rewrites every stored value in a retyped field, and scalar to content is lossy: markup in the string is consumed as structure. Nothing enforces the version bump, because an in-place schema edit at the same version matches every check.

**`$quill` is a pairing assertion, not a resolver.** Quillmark loads exactly one quill and enforces the reference against it: the name first, then the selector. It never picks among versions; resolution belongs to a higher layer. A selector names a compatible series, so there is no `@latest` and no lone major.

**A canonical ref is immutable within a process.** The caches between a document and its rendered output key on the ref, and none exposes invalidation, by design. To invalidate is to replace the `Quill` instance with a new one at a new ref.

**A PDF claims PDF/UA-1 only where it conforms, and no author opts in.** Every Typst PDF render tries UA-1; a refusal exports a plain tagged PDF and warns at the source, and a document with form fields exports plain because a stamped widget has no accessible name. Rejected: a `Quill.yaml` opt-in, which asks every author to know a standard, and a fatal refusal, which would stop a document from rendering over its accessibility.

**`Quill.yaml` parses strictly and reports every problem in one pass**, so a typo never loads as a silently ignored key. `quill.requires` is read first and reported alone, so a newer Quillmark's keys are not reported as typos by an older one.

**A quill's cards are peers of one `schema:` block, and the file, the API and a document spell a card one way.** `main` and each kind are keyed as a document's `$kind` names them, `quill.schema` returns the block's own shape, and a load diagnostic names a card as the quill spells it. A card's own key is no kind name there, so a `main:` left out is reported as that. Rejected: a top-level `main:` beside a `card_kinds:` map, which gave the root one address in the file and the API and another in every document.

**A card takes a body only where its kind declares `body:`.** The document format always has room for Markdown after the frontmatter, and the quill decides whether anything reads it. A kind declaring no `body:` has none: no editor offers one, the plate receives no `$body`, and prose typed there renders without it and warns. A bare `body:` declares one, since YAML reads it as null and null is not absent here. The body has no type, default or `ui`: it is a `richtext` of `blocks`, the Markdown region itself. Rejected: a body on by default with `enabled: false` to remove it, because a form or a certificate built without the switch offered a body editor whose prose nothing printed.

## Writing a document

**A verb that needs a schema lives on the writer or reader; `Document` is quill-free.** The typed writer (`quill.writer(doc)`) and reader own every schema-shaped verb. `Document` holds the opaque store and the content writes, which navigate by address and never consult a schema. The verb names the write path: **store** is verbatim, **set** is typed, **apply**, **revise** and **replace** are the content write.

**Every write holds every invariant but the schema.** An unchecked write still holds names, bounds, card ids and canonical content. On the typed path an undeclared name is a typo, refused at the write, never a fallback to the opaque store, and so is a member a typed dictionary or every world of a variant-bearing enum leaves undeclared, since an editor draws only what the schema declares. A member the stored value already carries, equal, passes, so a read-modify-write of a container holding unclaimed input lands and the input stays for a later schema.

**No revision counter.** Equality answers whether this is the content last compiled; a hash answers whether the value a writer read is still the value stored. A counter answers only whether something was written, so it re-applies on a reload that changed nothing and invalidates every base a hash would keep.

**Writers and card cursors are ephemeral.** They hold an address, never a cache, and read through the document on every call. A content write names its card by `$id`, because an index shifts onto another card when cards move, and an equal value there passes the base.

**The values form is a projection, never a storage format.** A read never coerces a scalar; canonicalizing is what a write does. A content value written through `set` is a cold import and loses its anchors; the revise is the write that keeps them.

## The content model

**One value per field, and nothing derived is stored.** A content value is flat text, block and container records by id, range marks, host-minted anchors, and islands holding nested content in slots. Nesting lives only in the blocks' container paths, so a container can never dangle or cycle. An item's number is computed on read.

**One spelling per value.** A write decodes only a value in canonical form and refuses any other; `normalize` is the producer's verb. Decoding then encoding is therefore the identity, and equal values serialize to equal bytes. A stored value is read leniently: one not in canonical form is rewritten to it with a `content::noncanonical_read` warning, so the host stores the row again.

**Every id Quillmark mints is a function of the values in play.** None comes from an RNG, clock or process state, so the same markdown imports to the same bytes and hashes hold.

- An import mints structural ids positionally, past the highest number the value holds.
- A write mints a new block's id from a digest of the value it lands on, so a retired block id returns only on a write against that same value, and a writer naming one is refused rather than landing on a stranger. Rejected: a stored high-water mark, state the value would carry for no reader but the minter.
- A card that spells no valid `$id` mints one from a hash of the first index no card holds.
- Anchor ids are the host's: no content determines what a comment refers to, so Quillmark mints none.

**The change laws hold for every change.** Apply then invert is the identity; compose agrees with applying in sequence; position mapping agrees with apply; parse and serialize round trip; every change yields a valid value or fails and changes nothing; repair is total and deterministic. They are property tests, and a change that breaks one is wrong.

**A `Change` is session-scoped.** Its JSON carries no version, so a host persists values, never changes.

**`apply` never grows a mark.** A splice states the marks its inserted text carries, so every inverse is exact. Growth at a mark's edge is a producer's default, not apply's.

**A split keeps the left half's id; a join keeps the left block's.** Neither rewrites a record a concurrent `setBlock` could be aimed at, and collab's Y form keeps the same boundary.

**Markdown is a projection, not storage.** A round trip loses anchors, ids, constructs markdown cannot spell and the author's exact spelling. A write that must keep them goes through `apply`, or through the annotated read, whose tags a revise reads back. A revise or replace that would remove an `x-` island refuses, since markdown cannot spell one and its writer may never have seen it.

**A newline is a line break, in Markdown as in the plain codec.** A newline inside a paragraph imports as a hard break and a blank line as a paragraph break, and export writes a hard break as a newline, so the two codecs read one keystroke one way. CommonMark's soft break is not kept: a field's YAML block and a form's text box hold the lines their writer typed, and folding them printed an address as one line. A heading, a table cell and a footnote's note are one line each and read a newline as a space. Rejected: the rule for fields alone, which left the body the one place Enter meant a space.

**No silent drop.** For every construct, quill and backend, the outcome is honored, declined with a signal, or refused at the write. A surface that cannot spell a construct carries it opaquely or refuses; it never re-encodes without it. The parity corpus (`crates/fixtures/resources/parity/`) pins every construct on every surface.

## Storage

**A stored row is a versioned envelope, frozen per tag.** Every blob carries a `schema` tag, and each tag has its own DTO tree, never changed once shipped. Readers dispatch on the tag and refuse an unknown one rather than guess. The tag is a hand-set constant tied to the last wire change, not the crate version.

**Serialization is byte-deterministic within a tag**, which content hashing depends on. Outside content, order is insertion order, because payload item order is source order and matters. Inside content, every object's keys are sorted, because order there carries no meaning.

**A stored row stays readable within a major release.** Within a major:

- the lenient read of a non-canonical value stays, however long ago it was stored;
- a bound a value is held to only loosens, since a lowered bound makes a stored row unreadable;
- a legacy tag's reader stays; a tag retires only in a major release, because Quillmark cannot count its hosts' rows;
- a change to the content encoding stays readable permanently, because content inside an untagged payload value is reachable by no migration hop.

**Adding a built-in vocabulary member is a storage-version event.** Block kinds, container kinds, mark types and island types are closed sets, and a name outside them refuses the row. Projecting an unknown kind as a paragraph would move canonical bytes on a read with no edit. A name under the reserved `x-` prefix is not a member: it rides as written, so a construct that must open in an older build ships under an `x-` name first.

**Closed envelopes, opaque carriers.** An unknown key on a content object refuses at a write's decode, so a newer build's key fails loudly in an older reader. Island props and `x-` attrs are opaque and round-trip untouched.

**A hash holds within one storage tag.** `Document::hash` digests the tag, so a storage bump moves it for an equal document.

## Comments

**The thread lives outside the document.** A comment is a thread the host stores, joined to the document by one anchor whose id is the thread's id. No body, author or status enters content, so a reply never moves the document's bytes.

**A write never deletes a thread.** Every write's receipt names each anchor it dropped. A dropped anchor is placed again by `reattach` or reported orphaned, and the thread stays in the host's store either way.

**Re-attachment is exact or nothing.** `reattach` places an anchor only where its quote and context are found exactly once, and is at least as strict as revise's own floor for moving one, or it would undo that refusal. Rejected: nearest match, partial quote and edit distance, each of which attaches a comment to text it never discussed.

**A transient anchor is never stored.** An anchor whose id opens with `~` moves with its text and rides the wire and every copy, but storage, the annotated read and every hash leave it out, so placing one never stales a writer's base. Equality still sees it, because a write lands only a value that differs. Rejected: a flag on the anchor, a stored key older readers refuse for a value never stored; refusing a stored `~` id on load, which tightens a bound on stored rows.

**A host keeps the stored document, never the markdown.** Plain markdown drops every anchor. Recovering from markdown by re-attaching every stored selector is a search that can orphan, so it is the fallback, not the design.

## The bindings

**`Engine` carries only what every backend does.** A capability one backend alone has is a free function in that backend's namespace taking the engine, `quillmark::typst::workspace(&engine, …)` and `typstWorkspace(engine, …)` in `@quillmark/wasm`, so a second backend's needs never grow `Engine` and a caller reads from the name which backend a call requires. Rejected: a backend-gated method on `Engine`, which made the generic type list what one backend can do. Attachments are document input, not a capability: every backend's open receives them, and a backend that draws no image refuses an `image` field when the quill loads.

**Every binding verb is identical to core, or names its one forced difference**: an FFI constraint, a language idiom, or a surface the binding omits on purpose. WASM is the reference surface and new contract work lands there first; Python mirrors it within storage, render and the writer.

**What checking a quill means lives in `Engine::check`, once.** The native CLI calls it directly and npm `quillmark` calls it through WASM, so the two tools cannot disagree on a quill. A shell adds no rule of its own to a quill's verdict; it only reports it. Rejected: a check per shell, which forked the verdict the moment one shell grew a lint the other lacked.

**The native CLI is a subset of npm `quillmark`.** It has `render` and `check`, and npm `quillmark` accepts every native invocation with the same exit code, report and files. The conformance file shipped in `@quillmark/wasm` pins that, and both tools run it. A verb or flag added to the native CLI is added to npm `quillmark` and the conformance file in the same release. Rejected: two full CLIs, which drifted in grammar, defaults and exit codes.

**A binding speaks its host's units.** Storage and core count Unicode scalar values. WASM converts to UTF-16 code units and Python speaks code points, at every surface that takes or answers an offset.

**WASM delivery follows the function kind.** A synchronous verb throws, a promise-returning verb rejects, and nothing does both. `init` returns its memoized promise by identity rather than being `async`, so its one guard rejects explicitly: a synchronous throw there escapes a caller's `.catch`.

**The `init` gate is the only way into WASM.** The core surface is reachable only from what `init` resolves to, so a call before instantiation is unwritable rather than a convention. The package builds with `--target web`. Rejected: `--target bundler`, whose fix rewrites the wasm import to a top-level await that lands on every consumer's static module graph.

**Exactly one copy of the WASM package per process.** Two copies are two linear memories and two `Document` classes, and every seam taking a handle refuses one from the other copy.

**A trap latches its build.** After `runtime::backend_trapped` the build's state is undefined, so every later call into that build module rejects with the same trap without running, whichever `Engine` or `LiveSession` makes it. The build is one instance per realm and a host calls it from more than one place, so the latch lives where every call passes. Rejected: a latch in each caller, which missed a trap caught by another caller and kept compiling on the broken build.

**An options object refuses a key it does not read.** The underlying reader ignores unknown keys, so a misspelled option would read as absent and the call would go ahead on its default.

## Preview

**Two verbs, one session type.** `render` is a stateless one-shot; `open` returns a `LiveSession` that owns preview. `update` is transactional: on failure the last good compile and its warnings stay live. It reports dirty pages, not new handles. Rejected: a frozen snapshot type and a change counter, which protect a cross-edit reader the single preview consumer does not have.

**A paint is a complete raster, and the painter owns the canvas.** The consumer never composites; regions are an overlay sidecar, never a compositing input. Rejected: a per-session raster cache, whose per-page buffers bring back the unbounded memory the viewport-bounded design exists to avoid; canvas as an `OutputFormat`, which would leak `wasm_bindgen` into core.

**A region comes only from what the plate declares**: ink generated through the helper, a `qm.region` claim, or a form widget. Rejected: inferring a region from plate syntax, whose lexical extent is not provenance and moves when a plate is rewritten into an equivalent form.

**A claim is a fallback, and ink belongs to exactly one field.** The innermost producer wins, so wrapping only adds regions and never moves one. A claim never takes a stroke, which would steal clicks from the content beneath, or out-of-flow ink opened outside it, such as page chrome, a footnote or a float.

**Hit tolerance is the caller's number.** A pointer's imprecision is a screen quantity, so only the consumer, who knows the display scale, can convert it to points. Quillmark holds no default.

## The Typst backend

**A declared type means the same thing at every depth.** Every type lowers to its native Typst value unless it has a canonical rendering, and only content does; a date lowers to a native `datetime`, because every rendering of a date is the plate's typographic decision. The lowering dispatches on the schema node beside each value, never on a table of field names, which is what makes it depth-invariant.

**Ink is addressed, not carried on the value.** A plate computes with `qm.data.x` and prints with `qm.ink(..)`. Ink born at its generated entry survives being passed through a binding, a parameter or a vendored package, and gives each card's field its own identity, which is what makes regions work.

**The helper imports as a module and in no other form.** Any other import of it is refused, so a helper export never shadows a plate's own names.

**An image reference names an attachment the host supplies, never a quill path or a network address.** A document is quill-free but for `$quill`, which is a selector, so a path into one quill's file tree would bind documents to something nothing versions, and a fetch would make a render read the network. The host supplies each key's bytes with the session and adds or removes one later, and a key with no drawable bytes draws nothing and warns on the field naming it. Rejected: resolving a reference against the quill's assets or a document's directory inside the engine; a CLI reads files beside the document and supplies them as attachments, confined to that directory.

**A key is a relative path in one grammar, checked once in core.** Segments of ASCII letters, digits, `.`, `-` and `_`, joined by `/`, none empty, `.` or `..`, at most 255 bytes, so a host can store a key as a file path. Any other string draws nothing and warns `image::invalid_key` where it is named; `references` omits it, and the typed write and every verb handed bytes under it refuse it. The rest is reserved, so the grammar may loosen and never tighten. Rejected: opaque keys, which left each host to guard `..` and absolute paths itself; and normalizing a string into a key, which lets two spellings name one image.

**A note one content repeats prints once.** Markdown reads each reference to one definition into a note of its own, so the emitter labels a note's first footnote and points every later footnote whose note markup is identical at that label, per content block, which keeps the label unique to the document. Two definitions with the same text print as one note, which reads the same on the page. Rejected: sharing one note between islands in the content model, which every editor and codec would have to carry.

**Escaping is total and one character to its bytes.** Document text can inject no markup, and the per-segment source map that click-to-caret reads stays exact. Smart quotes pass through, so the quill decides them with a set rule.

**One address grammar, two implementations.** The plate helper and core's `QuillConfig::field_at` each implement the schema address grammar, and a test holds both to one table, so one address binds on either backend. Rust code that resolves an address calls `field_at`: acroform binds by it, and a Typst widget's inherited tooltip reads its description through it, so a third walk would be a third implementation the table does not hold.

## Word export

**Word structure comes only from tags.** A paragraph, heading, list number, table or piece of page furniture in a Word file is what an element tag Typst leaves in the frames, a probe the backend adds, or a hint the quill emits says it is. Positions fill in numbers only: indents, spacing, tab stops, widths. A tolerance may decide a number, never a kind. Rejected: structure inferred from where ink sits or how a package spells it, which failed on each quill a rule had not been fitted to.

- A gap inside a line that no glyph sets is one of two places a width picks what Word gets: a space when it is word sized, and when it is wider a tab to where the next run starts on a line Typst ends itself, its last or one a break forces, and elsewhere a space its character spacing widens to the gap, by at most an em past its own width, beyond which it is a tab there too. Typst leaves no item for the spacing an `h` or a stack sets, so no tag can say, and each choice prints the next run where Typst set it. Rejected: a tab on every line, whose stop holds only on the line it was measured on, so where Word wrapped elsewhere it jumped to a far stop mid-sentence.
- Space that opens a line a break forces, past where the paragraph's other lines start, is a tab to where its text starts: Word starts that line at the paragraph's indent, and the line is Typst's own, so the stop holds. Rejected: dropping it, which set a notary form's `§` at the margin.
- The other is the order of a right-to-left line's runs. The engine leaves a line's runs in reading order, but sets the pieces one right-to-left run's font fallback splits it into left to right, so pieces that abut are turned back. No tag or glyph says where one run ends and the next begins, and a piece with no strong letter goes where the bidi algorithm puts a neutral. Direction itself comes from the glyphs' order and the probed `dir` and `lang`, never from where ink sits.
- A widened space stretches at most an em past a space's width, since Word spaces each letter typed into it that far apart; a gap that wide on a line Word wraps elsewhere jumps to its tab stop instead. Rejected: no cap, which spread text typed into a wide gap across it.
- A widened space gives back what justification took from its line's words, since Word never sets a space narrower than its face's and would otherwise wrap the line sooner than Typst.
- A line's last tab, where the line ends at its container's edge and Word does not wrap it, stops right at that edge, so what follows stays flush whatever widths Word's glyphs take. A right-to-left line takes a space either way, since its tab stops count from the other edge, and so does a centred or right-aligned one, since Word counts a left tab stop there from where the line starts.
- A shape belongs to text only through the element that drew it. A level `line` Typst sets as a block of its own in the flow is a paragraph's bottom border, held where its block is held. The fill and stroke a `block`, `box` or `rect` with a body paints behind its own content, which the probe says it has, are the shading and borders of that content where it is running text and nothing else, so they move with it in an edit; the corner radius is dropped. Rejected: a rule given to the heading nearest it, which is ink position deciding a kind.
- Which sides of such content carry a border is the stroke the probe records, not where the stroke's ink lies, since Typst draws a stroke that differs by side or rounds a corner as segments of its own after the fill.
- A level `line` that a box in running text draws and nothing else, or the stroke an empty box has on its bottom side alone, is a fill-in line: on a line Typst ends itself, an underlined tab to a left stop where the line ends, and elsewhere as many underlined no-break spaces as span it, then a word joiner. Both are what a person makes in Word, and text typed into either is set as text. Rejected: a page-anchored shape, which Word left behind when text above it grew; one no-break space character spacing widens to the line's width, which spaced every letter typed into it that far apart and which other readers may set one space wide.
- A `repeat` of one character Word has a leader for is its copies as text. Where only text follows a fill-in line or such a repeat on a line Typst ends at the edge, it is a tab with a leader to a right stop there.
- A blank another tab stop of its paragraph lies inside, as a longer blank on the line above sets, is underlined spaces too, since Word ends a tab at the first stop past where it starts.
- The word joiner after a blank's no-break spaces keeps them from being the last thing on its line, trailing spaces LibreOffice leaves without their underline.
- Every other shape drawn in the body's flow is anchored in the paragraph that follows it, its offset counted down from that paragraph's top, so it moves down with text added above it; across, it keeps its place on the page. A shape inside a `place` aligned to its container or floating, or in page furniture, keeps its place on the page, since Typst set it against the page. A `place` with neither is set where the flow reaches it, so its box is anchored the same way, as a heading's number set in the margin is. Rejected: every shape anchored to the page, which Word left behind while the text slid under it, and set orange-book's section numbers lines above their titles.
- An underline's, strike's or highlight's shape is its text's formatting through any inline element it holds, so a rounded highlight is its text's shading, not a picture beside it.
- A shape drawn between two runs of one node's text, as a wrapped heading's underline is under each of its lines, stays inside the paragraph that text forms. A shape that ended a run would split one heading into a paragraph per line, each without the heading's style.
- A shape or placed box a table cell holds is anchored in a paragraph of that cell, its offsets counted from the cell's edge and the top of that paragraph, above its space before, which is where Word counts from. Word lays a shape anchored in a cell out in the cell, so it cannot keep a place on the page there. Only a text box or a footnote passes its cells' shapes out, since Word anchors nothing inside either. A node's shapes after its last paragraph are anchored in that paragraph, so a heading takes its underline to the page Word sets it on. Rejected: a cell's shapes anchored after their table, which set each on the page the table ends on.
- A heading whose show rule sets it inside a block gives its style to the one paragraph under its tag that prints text. Where several print, as a chapter label above a title does, the style goes to the one whose text holds the heading element's own `body`, and those before it keep with it; where no one paragraph does, none is styled. The element's field names the title, so ink position decides nothing, and one Heading paragraph lists the heading once in Word's navigation and table of contents. Rejected: all of them unstyled, which left the chapter out of both; every one styled, which lists the heading twice.
- A heading whose tags sit inside a paragraph's, as a run-in heading's show rule sets it, is a heading paragraph and the text either side of it its own paragraphs, each but the last with its mark hidden and joined to the next, as Word's style separator is. The heading keeps its style for Word's navigation and table of contents and the text stays on its line. Rejected: the heading as text of its paragraph, which drops it from both.
- A block's or pad's content edges are its probed width, alignment, inset and padding, resolved against what holds it, never where its ink sits. Content past the text area keeps that overhang as negative indents, and a table there as a wider grid with a negative indent. Typst sets a cell's inset as a pad around the cell's body, so the first pad directly in a cell with an inset is the cell's own and moves no edge. Rejected: edges from ink, under which centred text in a wide block centred on the text area; and every pad as padding, which counted each cell's inset twice.
- A placed box that holds no text, under text Typst paints after it, is anchored behind the text. Word sets running text over only what lies behind it, so a full-bleed cover image in front would hide a title.
- Lines of one node that no break opportunity joins are lines Typst set apart, as a stack's children are, and each keeps its own line. Which characters Typst may break between is the engine's knowledge, so the reader decides it, and lowering joins only what the reader calls a wrap.
- A group Typst parents to an element that stays in the flow, as it does each piece of a table cell broken across pages, is read under that element, and what one piece leaves open the next reopens, as Typst's own PDF tagger does. The cell's tags hold none of its content then, so a reader that walks the pieces under whatever the flow has open empties every cell of the row.

**The Word writer knows no Typst and no quill.** `quillmark-docx` depends on neither Typst nor core, and no Typst type, element name or field crosses into it. Its lowering never branches on a quill and holds no quill's constants. A Typst upgrade then touches only the backend's reader, and lowering is tested from layout values built in Rust.

**A Word file carries what a paragraph property can hold, and leaves line and page breaks to Word.** Positions, the space between elements, indents, alignment, number formats, keeps and forced breaks are carried as measured, which is what a document standard is made of. Which word ends a line and which line ends a page are Word's. Rejected: Typst's own line and page breaks, which hold only if the quill adopts Word's line model and moves its PDF ink to do it.

- Word's automatic hyphenation is off, and a word Typst splits at a line's end carries an optional hyphen where Typst split it. Typst's optimal line breaking hyphenates seldom; Word's hyphenates whenever a word reaches the hyphenation zone, so it sets several hyphens in a justified paragraph Typst sets with none, and each moves the line breaks after it. Rejected: automatic hyphenation in every paragraph Typst may hyphenate, which is every justified one.
- The space above a line runs from the line before's descent, a fifth of that line's pitch, to its own top, four fifths of its pitch above its baseline, each line at its own pitch. Rejected: one pitch for both, under which a line after a shorter or taller one sat off by a fifth of the difference, and a line made tall by a picture rose 8.5 pt with the shape anchored to it.
- A space Word cannot hold because it is negative, as above a page's first line that Typst sets closer to the margin than Word's baseline four fifths down an exact line allows, is taken from the next gaps on the page that can hold it. That line still sits low, and the gap below it is tighter than Typst's by as much, so what follows lands where Typst sets it. Rejected: zero in its place, which kept every gap but set each line below that much lower, so charged-ieee's first column ended a line early.
- In a cell or text box, where no gap after may hold that space, a one-line paragraph gives it back from its own exact line: a shorter line raises the baseline, as far as the line's ink still clears its top, which Word clips. A negative inset or leading Typst pulls a title up with does this. Rejected: the debt left unpaid, which set ledger-rail's masthead row 9 pt taller in Word and everything below it that much lower; and the shorter line alone, which ended a row of two grid cells up to half a point above where the next table is measured from.
- That shorter line's bottom rises a fifth of the cut, and space after puts it back where the row's height counts on, so a cell whose line was cut less than its neighbour's does not end the row elsewhere.
  - A table's first row at a page's top starts at the margin the same way, and a cell's first line takes what it cannot hold from the row's top margin before the gaps below it. Word gives every cell of a row the largest of their top margins, and likewise bottom, so a row carries one of each and a cell that needs more takes it as space before its first paragraph or after its last, as a framed card's padding does. Rejected: the row started where Word's line model puts the line, above the margin, which Word cannot do, so the whole table and all after it sat that much low.
  - A table that opens the body, or a page a break starts, keeps the space Typst sets between the top margin and its first row as an empty paragraph that tall above it, since a table has no space before. Rejected: none, which set clean-math-thesis's title-page logos 20 pt high.
- A page Typst fills to its bottom margin ends its last line there at the baseline, and Word's exact line reaches a fifth of its height below it, so that much comes out of the largest space above a paragraph on the page. Rejected: Typst's gaps as measured, under which Word moved each such page's last line to a page of its own, as orange-book's copyright page did, and every page after it ran one late. A page that left out a fractional spacing gives nothing up, since Word sets what follows it higher already.
- A break with nothing after it still starts the empty page Typst prints, as a last paragraph with a page break before it.
- A negative `v` the quill writes is never taken back from the gaps after it: Word drops it, and they keep Typst's size. Rejected: taking it back too, under which fine-lncs's `v(-9mm)` set its title on its author line.
- Lines of one node that Typst set apart further than half a line pitch beyond a pitch, as a stack's children with space between them are, are paragraphs of their own, the gap the later one's space before. Their distance is the quill's, never a pitch, so it sets no line height, not even for other paragraphs in the same face. Rejected: one paragraph at the gap's exact pitch, which set its first line low and gave each piece of a word Word wrapped the whole gap.
- A paragraph of one line is as tall as the spacing Typst sets between paragraphs and its line box, where that is less than its leading and the line box, and never under 1.2 em. Word sets a paragraph's next baseline at least its exact height below, so a one-line paragraph as tall as a wrapped line set each such line lower by what the leading exceeds the spacing. Its line box is measured in its own text's face and size, even where the edges are a block's measured from the first text in it, as a 32 pt name above a 10 pt line in one block: the name's box set that line 11 pt low.
- A `box`'s text keeps its spaces and hyphens unbreakable only where Typst set the box on one line. A box Typst wrapped, as one holding a letter's body is, wraps in Word too. Rejected: every box unbreakable, under which LibreOffice cut each line of such a body mid-word at the page's edge.
- A cell of a column sized to its content keeps its lines unwrapped in Word only where Typst wrapped none of them, since a column Typst sized to content and then capped at the room left still wraps its text.
- A line Typst lets run past its box unwrapped, as a word too long for a narrow column does, keeps its own width as the paragraph's room, past its box's edges as indents, and a paragraph none of whose lines wrap has its unkerned excess and 2 pt more beyond each line, a column sized to its content a point more, for Word measuring the same face a little wider. In a cell the room never starts left of the cell, and grows right instead. Word breaks a word wider than its room between letters, a line each, and clips what a cell holds left of its edge. Rejected: room past the cell's left edge, under which Word cut the timeline's dates to their last letters.
  - A content-sized column's point comes first from its cells' margins on the side the text does not start from, the right of start-aligned text and the left of end-aligned, so the text stays where Typst sets it and the grid keeps Typst's widths; only what the margins cannot give widens the column. Rejected: the column always a point wider, which moved every column right of it by a point per column, and gave nothing where its neighbour wraps and cannot narrow, so Word wrapped a word that only just fits.
- A line number Typst draws in the margin is Word's own line numbering on the section, at the distance Typst sets it from the text and in its face and size, counting by the step every number Typst shows is a multiple of, and a paragraph with no numbered line, or no text, suppresses it. Rejected: each number as text in a box anchored to the page, which LibreOffice stacked into the text where its paragraph moved to another page.
- A framed block's bottom padding runs from its last line box to where Typst draws the bottom line, not the block's inset: Word measures it from the line box, which reaches below Typst's text. Rejected: the inset, which set each heading's rule 3 pt low and pushed a checklist's last item into the next column.
- A picture after a line of text starts below that line's descent. Rejected: a fifth of the picture's own height, which set a tall picture too high and, once taken from the next gaps, its caption against it.
- Text no element tags is the exception: it is a paragraph per printed line, with a notice. Nothing says where its paragraphs end, so joining its lines would run separate paragraphs together.
- A fractional spacing is not a measure: its height is the room Typst's page break left, so the block after it takes the space above it that paragraphs alike in it take, with `docx::spacing_dropped`. Word has no space that shrinks, and the fixed height put what follows on a page of its own wherever Word set the text before it a line longer. Rejected: the block after it anchored to the bottom of the page, which Word cannot do inside a table cell, where such spacing usually sits, and which takes the block out of the flow an editor types in.
- A paragraph in a table cell keeps with the next only where its row is held with the one after, as a header row is. Word reads a keep in a cell as holding the whole row with the next row, so a heading's own keep there moves its row to the next page. Each cell paragraph states its keep, since a heading's style carries one. Rejected: no keep in the heading styles, which a heading typed in Word would then lack.
- A paragraph's one line that overflows a row Typst sized at a length, or a block of fixed height, is an exact line as tall as the room the box leaves, its runs lowered to Typst's baseline, or further where their glyphs' ink would reach above the line's top. Word grows a row or pushes on what follows to hold a taller line, sets an exact line's baseline four fifths of the way down however short it is, and clips the ink above its top, where Typst draws a glyph taller than its line box. Rejected: an exact row height, which clips every cell in the row; and lowering to Typst's baseline alone, under which Word cut the newsletter's quotation mark in half.
  - A run drops only as far as its glyphs' ink needs, not the face's whole ascent, which set that mark well below its rule.

**A `columns` block in the body is a continuous section set in its columns.** Word moves text between columns only within a section, so the block's content reflows as Typst's does. Rejected: one column everywhere, under which a two-column cheat sheet ran to five pages.

- Each node in it is measured from the column it starts in, as on a page set in columns, so a table that runs on into the next column keeps its cells' indents and margins.
- A cell, text box, note or list holds no section break, and a page already set in columns holds no columns inside them, so there the block is one column with a notice.

**Space comes from Typst's layout, and ink lands where Typst draws it.** A picture Typst draws in a box other than the one its layout gives it, as a scale, rotation or move without `reflow` does, is a paragraph of one line as tall as the layout box, with the picture anchored in it where Typst draws it, in front of the text. The probe around each of the three says whether it reflows and how far it moves. Word sizes an inline picture's line to the picture, so a signature scaled four times over took four times its space and pushed the page's last line onto the next. Rejected: the picture inline at its drawn size.

- The anchor moves with its paragraph, not with a word in it, so a picture Typst sets mid-sentence stays at that paragraph's top in an edit.
- A table in the body's flow whose first row Typst sets above the first page's text area, as a block a quill pulls into the top margin with a negative pad, floats at Typst's offset from the margins, with text kept off its sides, and the body flows below it. It stays a table; where it starts decides only whether Word holds it in the flow or at an offset. Word gives a block in the flow no space above it below zero, so the table sat a whole margin low. Rejected: the block in the first page's header, which infers page furniture from where ink sits.
- A float Typst sets at the foot of the first page sits in that page's footer, and the footer reaches up to just past the last line Typst keeps above it, not to the float's top. Word ends the body where the footer begins and knows no float clearance, so the body took the lines Typst moved to the next page.

**Every walk of the frames shares one barrier rule and one marker recognizer.** An artifact, and a group whose logical parent is a footnote or a place, is out of the flow around it: inside it, what the flow has open (a field's claim, an underline, a bracket, an equation already carried) does not apply, and it is restored at the end. The span scan and the Word reader both take this rule and Quillmark's `__qm_` metadata markers from `tags.rs`. Rejected: a rule per walk, under which a paragraph crossing a page break lends its underline to the next page's header in one reader and not the other.

**An equation is Office Math read from Typst's math IR, or a picture of all of it.** The reader resolves each equation's body again into the IR Typst's own layout and MathML export read, and builds the writer's math tree from it, so the writer knows OMML and no Typst. An item with no Office Math form, a box or other content set inside math, makes the whole equation a picture under `docx::rasterized`, so none of it is lost. Rejected: an HTML compile to collect each equation's MathML, matched to the paged equations in order, which pays a second compile per export and lets one unmatched equation shift every one after it.

- The IR is resolved under the library's base styles and the equation's own show-set rules, not the styles around it in the document. A quill's show rule on a math element then does not reach the Word file; the content it restyles does. Where a show rule changes what an equation prints, as equate's sub-numbers or a label set inside the math do, the letters and digits its ink paints differ from the Office Math's and its number's, and the equation is a picture, since Office Math built from the IR would print what the page does not.
- An equation's ink is all the flow's ink between its start and end tags, in whatever frames and on whatever pages Typst sets them, so an inline equation that wraps or whose start tag ends the line before it, and a display equation whose end tag Typst moves to the next page, are Office Math too. Its item takes the box of its ink on the line or page it starts on. Rejected: only the ink in the frame its start tag is in, which left each of those as its glyphs' text.
- A display equation is a math paragraph, its number at the end Word's own: a `#` and the number in an `m:eqArr` row. Word sets math that shares a paragraph with any text or tab in inline style, with limits beside a sum and fractions shrunk. Word has no number at the start, so one Typst sets there stays text before a tab and the equation sets inline. Rejected: tabs to centre the equation and push the number to the margin, which set every numbered equation inline.
- A display equation's space above is in its line's at-least height, its space before zero. Word for Mac draws a math paragraph lower by its space before without making room for it, so the equation overlaps the paragraph after it. Rejected: space before, as every other paragraph takes it.
- Where a show rule sets an equation's lines as equations of their own and each has an Office Math form, those carry it, and a reference to it leads to the first.
- The document's default font is named on the paragraph styles that inherit from none, `Normal` among them, never in `w:docDefaults`. Word for Mac draws the characters it supplies for math, such as an operator, a radical sign, a delimiter, an accent or a brace, from the font `w:docDefaults` names, at one size without stretching, and an embedded subset of a text face prints a blank where it lacks one. Rejected: those characters as ordinary runs, which do not stretch and which Word does not edit as math.
- A math engine bakes a character's style into its code point, as `𝑥` is an italic `x`. The writer gives each back to Word as the plain letter and OMML's style, since Word searches, spell-checks and edits the plain letter.

**A probe emits only labelled metadata, and the export compile is checked against the live one.** The Word export compiles the session's sources a second time with show and set rules in the library's base styles that record what Typst lays out without tagging it, and each returns its element unchanged. A probe brackets or precedes its element and never labels it, since a second label warns. The export reads the probed compile only when its ink equals the live compile's, so a probe that moved ink costs the export its structure, never the document its layout. Rejected: probes in every compile, which a session pays for on each keystroke.

- The rule for a `\n` is the one probe that returns something else: a `linebreak`, which the line break probe marks. Typst's regex match sees every line break as a `\n` and hands it over as text, and a space before text does not collapse the way it does before a line break.

**A Typst list is one Word numbering instance.** Each list, nested ones included, takes its own `w:num` with a start override, and the ancestors' numbers in a full marker are text. Word keeps one counter per level per `w:num`, and a `%N` reads the same `w:num`. A shared one then lets a sibling list's marker, start or count leak into another. Rejected: nesting through the parent's `w:num`, under which the last nested list's marker won for all of them and counts ran on where Typst restarts.

**A bracket closes under the element it opened in, and a marker at an element's edge belongs to that element.** A bracket's close counts only against a bracket opened under the innermost open element; one still open when its element ends closes there, with a notice for a quill hint. One unclosed label then costs one paragraph its live number. Rejected: a close that reaches past an element boundary, under which one unclosed label swallowed most of a document's words with no notice, and a box that starts a paragraph cut the paragraph off.

- Typst sets a zero-width marker that leads a paragraph before the paragraph's start tag, and one that trails it after the end tag. So a bracket opened just before an element and closed inside it counts as opened inside it, and a close just after an element's end claims the bracket that end closed. Rejected: moving brackets into a paragraph when it starts, which cannot tell a bracket around the paragraph's first words from one around the paragraph and those after it.
