# Quillmark for JavaScript

Quillmark makes PDF and Word documents from your JavaScript data, in Node and in the browser. A **quill** is a document template: the fields a document fills in, and how they flow into a layout in [Typst](https://typst.app). Your code fills in the fields, Quillmark checks them, and you get back a PDF, SVG, PNG, or Word file.

![An invoice template's typed fields, the values filled in, the error raised when a quantity is the word "six", and the finished invoice with its totals calculated.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png)

[Try it in the browser](https://play.quillmark.dev/), look through the [gallery](https://quillmark.dev/gallery/), or read [why Quillmark](https://quillmark.dev/getting-started/why/).

- **Typed fields**: a misspelled field or a value of the wrong type throws an error that names the field.
- **Layout outside your code**: fonts, margins and page breaks live in the quill, and JavaScript passes values.
- **Existing PDF forms**: a quill can also [fill a form you already have](https://quillmark.dev/quills/acroform-backend/).
- **Runs where your code does**: rendering is WebAssembly, so a page can make a PDF without sending the data to a server.

This is the library. To render from a terminal, or turn a Typst project into a Word file, use the [`quillmark`](https://www.npmjs.com/package/quillmark) command line.

## Install

```bash
npm install @quillmark/wasm
```

Node 22 or later, or a current browser. The package is an ES module and ships its TypeScript types.

## Quick start

This makes one certificate per person, in Node. A quill is two files in a folder, here `certificate`.

`certificate/Quill.yaml` declares the fields:

```yaml
quill:
  name: certificate
  version: 0.1.0
  backend: typst
  description: A certificate of completion

schema:
  main:
    fields:
      name: { type: text }
      course: { type: text }
      hours: { type: integer }
      awarded: { type: date }
```

`certificate/plate.typ` lays them out:

```typst
#import "@local/quillmark-helper:0.2.0" as qm
#let field(name) = qm.ink(qm.data, name)

#set page(width: 8in, height: 4.5in, margin: 0.4in, fill: rgb("#f3efe6"))
#set text(fill: rgb("#1c2522"))

#rect(width: 100%, height: 100%, stroke: 1.5pt + rgb("#2c5845"))[
  #set align(center + horizon)
  #text(13pt, fill: rgb("#2c5845"), smallcaps[Certificate of Completion])

  #text(36pt, field("name"))

  completed #field("hours") hours of *#field("course")*

  #field("awarded")
]
```

Save this next to the folder as `make-certificates.mjs` and run `node make-certificates.mjs`:

```js
import { readFileSync, writeFileSync } from "node:fs";
import { init, Engine } from "@quillmark/wasm";

const people = [
  { name: "Ada Lovelace", course: "Analytical Engines", hours: 12, awarded: "2026-03-14" },
  { name: "Alan Turing", course: "Computable Numbers", hours: 8, awarded: "2026-03-15" },
];

const { Quill, Document } = await init();
const engine = new Engine();
const quill = Quill.fromTree(new Map(
  ["Quill.yaml", "plate.typ"].map((file) => [file, readFileSync(`certificate/${file}`)]),
));

for (const person of people) {
  const doc = new Document("certificate");
  quill.writer(doc).setAll(person);
  const result = await engine.render(quill, doc, { format: "pdf" });
  writeFileSync(`${person.name}.pdf`, result.artifacts[0].bytes);
}
```

It writes `Ada Lovelace.pdf` and `Alan Turing.pdf`:

![The certificate made for Ada Lovelace: 12 hours of Analytical Engines, dated 2026-03-14, on cream paper inside a green border.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/certificate.png)

For Word files, use `format: "docx"` and a `.docx` name. An `hours` of `"twelve"` stops the script before that certificate renders:

```text
Error: field 'hours' could not be coerced to its schema type: string is not a valid integer
```

`fromTree` takes a quill's files by path, so add every image and font a quill uses to the map.

### In the browser

The same code runs in a page: `fetch` the quill's files in place of `readFileSync`, and offer `result.artifacts[0].bytes` as a download. Vite's dev server needs one setting, or the package cannot find its WebAssembly:

```js
// vite.config.js
export default { optimizeDeps: { exclude: ["@quillmark/wasm"] } };
```

## Next

| To | Read |
|---|---|
| Build documents from your data, add images, or write the body in Markdown | [Render from Code](https://quillmark.dev/integration/) |
| Put a form editor with a live preview in your app | [Editor and Preview](https://quillmark.dev/embed/editor/) |
| Design a quill of your own beside a live preview | [Creating Quills](https://quillmark.dev/quills/creating-quills/) |
| Save documents and load them again later | [Persistence](https://quillmark.dev/integration/persistence/) |
| Have a language model fill documents | [Fill Documents from an LLM](https://quillmark.dev/integration/llm/) |

## Used by

[TongueToQuill](https://tonguetoquill.com): 150K+ real-world documents exported for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Status

Quillmark is pre-1.0, and any release can change the API. Its [stability statement](https://github.com/birdorbs/quillmark#status) says what any release can change and what every release keeps, and the [changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md) records each one. Report bugs in [GitHub issues](https://github.com/birdorbs/quillmark/issues).

Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0.

## API reference

### Initialization

`init` resolves to the core surface: `Quill`, `Document`, and the free
functions. Everything after the await is the synchronous surface the rest of
this README describes.

```js
import { init, Engine } from "@quillmark/wasm";
const { Quill, Document } = await init();
```

The same line works everywhere: the binary streams from a URL in a browser and
is read off disk under Node, chosen by the package's `#quillmark-env` subpath
import rather than a runtime environment check. No bundler plugin is required:
the builds are `--target web`, so nothing in the package graph imports a `.wasm`
module or carries a top-level await, and a static `import` of this package is
safe anywhere, SSR included.

`init` is idempotent and concurrency-safe: every non-conflicting call returns
the same promise, so several entry points may each `await init()` for one
instantiation. Destructure at **every** entry point (route loader, hydration
path, worker) rather than threading one result around. A failed init clears the
memo, so a retry works. Each realm initializes its own copy, a Worker included.

**Backends need nothing.** `Engine` instantiates a backend inside its lazy load,
on the first render against it.

**Overriding the source.** `init(source)` accepts bytes, a `Response`, a
`WebAssembly.Module`, or a URL, for hosts that route assets themselves or embed
the binary. Pass it on the first call; a later call passing a *different* source
rejects with `runtime::init_conflict` rather than silently ignoring it. Passing
the same value again is fine, so several entry points may each
`await init(BYTES)` against one constant.

**Both failures reject.** `runtime::init_conflict` and `runtime::init_failed`
alike ride the returned promise, so one `catch` around `await init(...)` covers
the gate. The core surface has no static export, so a call site that skips the
await has no name to call.

**Vite's dev server** pre-bundles dependencies, which moves the package away
from its binary. Exclude it:

```js
// vite.config.js
export default { optimizeDeps: { exclude: ["@quillmark/wasm"] } };
```

A load failure surfaces as `runtime::init_failed`, whose hint names that line.


### `new Engine(options?)`
Create the render dispatcher. Routes each quill to its backend by
`quill.backendId`, lazily loads that backend binary, and renders against
clones in the backend's memory, freeing the document clone after each call and
caching the quill clone for as long as that `Quill` lives.
`render`, `open`, `load`, and `supportedFormats` are **async** (the first call
may load a backend). Pass `{ backends }` to register or override backend descriptors.
Each entry is a descriptor (`{ [backendId]: { load, formats } }`) where `load`
is the lazy thunk returning the backend module and `formats` is the
**required** static capability manifest. A malformed descriptor throws at
`new Engine(...)`, naming the backend id, and so does any options key other
than `backends`.

**The format probe is always free.** `supportedFormats` depends only on
`quill.backendId`, and answers from the descriptor's required `formats`
manifest: never loading the multi-MB backend binary and never cloning the
quill. Use it as a non-failing pre-render probe.

**An editor does not wait on the render build.** `open` reads the document
before it awaits the backend load, so a session opened while the build loads
compiles the document as it stood at the call. Mount the editor on core, start
the load, and open once it lands:

```js
void engine.load(quill);          // start the fetch as soon as the quill resolves
mountEditor(quill, doc);          // core alone
await engine.load(quill);         // memoized: the same load
const session = await engine.open(quill, doc); // one compile, current document
```

`load` reads only `quill.backendId` and clones nothing. A failed load rejects
with `runtime::backend_load_failed`, and the next call retries.

A render that traps (out of memory, past its 2 GiB budget, a panic) rejects
with `runtime::backend_trapped`, the `WebAssembly.RuntimeError` on `cause`. The
build's state is then undefined, so every later call into that build, from any
`Engine` or session, rejects with the same trap without running: terminate the
Worker or restart the process.

### The two input paths: `Document.parse` vs `quill.parse` / `quill.conform`

`Document.parse` is the quill-free **transport input path** (migrations, `$ext`
stamping, a quill that will not load, opening a document to fix its `$quill`).
It needs a root `~~~` block carrying a `$quill` line, and a content field stays
as authored.

`quill.parse` is the **bound input path**, and the primary one. It is
`Document.parse` followed by `conform`: the returned document's declared
content fields are in their stored form, one per codec (a `richtext` field as the canonical
content object, a `text` field as its literal string), so `getStored`
answers "content object or string?" by the field's declared codec rather than by how the
document was built. Parse warnings and the `conform::*` warnings both ride
`doc.warnings`.

`quill.conform(doc)` is the same walk in place on a document that arrived any
other way (`fromStored`, a stored row), returning the `conform::*` `Diagnostic[]`
(`[]` when everything rested). It is idempotent and a byte no-op on an
already-canonical document, YAML comments included, so calling it on every load
is safe. A value the strict write refuses stays as authored under a warning. Both throw
when the document declares a `$quill` this quill does not answer to, before any
mutation.

```ts
const doc = quill.parse(markdown);          // in its stored form
const stale = Document.fromStored(row);
const diags = quill.conform(stale);         // converges in place
```

### Storage compatibility across versions

Persist `doc.toStored()`, not `doc.toMarkdown()`: the DTO wire format is frozen
per `schema` version, whereas Markdown syntax evolves, and `toMarkdown` output
is normalised rather than byte-equal to the source. `Document.storageVersionOf`
discriminates the two formats without exceptions as control flow: it answers
`undefined` for anything that is not a storage DTO.

```ts
const doc = Document.storageVersionOf(content)
  ? Document.fromStored(content)
  : Document.parse(content);
```

The tag model, what upgrading reads, and the one-time rewrites a release asks of stored rows are in [Persistence](https://quillmark.dev/integration/persistence/).

An anchor whose id opens with **`TRANSIENT_ANCHOR_PREFIX`** (from `@quillmark/wasm`) never reaches `toStored`, the annotated `toMarkdown` or a hash, while the live document carries it like any other: [Persistence § Transient anchors](https://quillmark.dev/integration/persistence/#transient-anchors).

`Document.currentStorageVersion()` is the tag every save this build makes writes; a row under an older tag this build reads is not a mismatch. Use `storageVersionOf` after `fromStored` throws, to tell "a version this build does not read" from "corrupt":

```ts
try {
  return Document.fromStored(blob);
} catch (err) {
  const v = Document.storageVersionOf(blob); // undefined | string
  // v: a tag this build does not read; undefined: not a stored document
}
```

`storageVersionOf` does not validate the payload: it only reads the `schema` field, returning `undefined` for non-JSON, non-objects, or payloads that don't carry one.

### Cards, seeds, and addresses

To render a form editor, read field definitions from `quill.schema` (walk
`fields` in key order: declaration order is display order) and the authored
values from the `Document` payload: there is no separate form-view projection.
`quill.validate(doc)` scores it without invoking the backend.

`quill.exampleDocument()` returns the quill's example, a filled-in page whose
values are made up: the seeded document with each `example` the schema
declares committed, a field's as its value and a body's as the body;
`undefined` when the quill declares none.

An LLM writes a document as JSON: `quill.authoringSchema` is its JSON Schema,
`quill.fromAuthoring(reply)` builds and conforms the `Document` (the JSON twin of
`quill.parse`), and `quill.toAuthoring(doc)` exports any document back, every
rich-text field and body a Markdown string. A shape error throws
`authoring::invalid_shape` at its JSON path; a value of the wrong type lands
with a `conform::*` warning and `quill.validate(doc)` reports it at its
document path.

`quill.seedDocument()` returns a starter document: one card per kind, each
carrying the kind's `seed` from `Quill.yaml` and no other field;
`quill.seedCard(kind)` seeds one composable card. Both
return the read `Card` shape of `doc.main` / `doc.cards`, which `doc.unchecked.insertCard`
accepts directly:

```ts
doc.unchecked.insertCard(quill.seedCard("note"));                 // seed → append
doc.unchecked.insertCard({ kind: "note", body: "Plain **markdown**." });  // bare inline
doc.unchecked.insertCard({ kind: "note" }, 0);                    // insert at index 0
doc.unchecked.insertCard({                                        // fields → payload items
  kind: "note",
  payloadItems: [{ type: "field", key: "x", value: 1 }],
});
```

Reads and writes are two aligned shapes. A read `Card` always has `body:
Content` (canonical content, never a raw string): no narrowing, no guessing
whether the body was normalized. The write shape `CardInput` widens `body` to
`Content | string` (a markdown string imports to the content) and makes every
field but `kind` optional. Every `Card` is a valid `CardInput`, so `insertCard`
still takes exactly what `cards` / `removeCard` / `seedCard` return. A fresh
card is an object literal: one `{ type: "field", key, value }` per field in
`payloadItems`, in the order they should appear.

**One address for the whole surface.** Reads and writes navigate by an `Addr`:
`{ card?, field? }`, absent `card` = main, absent `field` = body, and a bare
string is shorthand for `{ field }`. So `doc.unchecked.storeField("qty", 3)` targets the
main card's `qty`, `doc.unchecked.storeField({ card: 2, field: "qty" }, 3)` a composable
card's. Reads are total over the field axis (`getStored` → `undefined` for
an absent field; only an out-of-range card throws); field writes throw on a body
address. `getStored` is the verbatim transport read, distinct from the interpreted
`quill.reader(doc).get`; `doc.toMarkdown(addr?, { annotated })` is the markdown
export, the whole document without an address, and with `annotated` its anchors
and islands spelled. A content field's stored
form follows its declared codec through the bound input path (a `richtext` field as
the content object, a `text` field as its literal string), and as authored
through the transport input path. For the `Content` either way read
`quill.reader(doc).getContent(addr)`, which decodes through the codec the
field's declared type names. Card-scoped verbs take a
`CardAddr` (`{ card? }`) first: `doc.getExt({ card: 2 })`. An address parses
strictly: a stray key throws rather than silently reading as `{}`. The main
card is `{}`, or **`MAIN_CARD_ADDR`** (from `@quillmark/wasm`), a frozen alias
that spells the intent: `doc.getExt(MAIN_CARD_ADDR)`.

### Typed writes: `commit*` is the default, `store*` is the quill-free primitive

A `Document` holds only a `$quill` *reference*, not the resolved schema, so typed
writes go through the schema-bound writer while the quill-free opaque store sits
on `Document` itself (**store** = verbatim, **set** = typed):

- **`quill.writer(doc)`: the typed input path whenever a quill is in hand.** Bind the
  schema once and issue bare `set` / `setAll` / `revise` / `addCard` /
  `card(i)`. Each resolves the field's schema `type`, coerces the
  value to its canonical form (`"3"` → `3`, a markdown string → a richtext
  content), and **fails now** on a mismatch instead of at render. A name the schema
  does not declare throws `UnknownField` rather than falling to the opaque store:
  on the typed path an undeclared name is a typo, not a fallback. The batch form
  (`setAll`) is all-or-nothing: an undeclared name aborts the whole write and its
  per-field diagnostics name every offending field, so a whole-form submit
  surfaces every typo the opaque store would silently absorb. (The raw wasm
  class carries the `_commitField` / `_commitFields` / `_addCard` / `_revise`
  ABI the writer delegates to, hidden from the `.d.ts`.)

- **`doc.unchecked`: the deliberate quill-free primitive.** `doc.unchecked.storeField(addr, value)`
  checks the field name and depth, stores each content value in its canonical form (an
  invalid one throws `edit::field_decode`), and defers every schema check, no quill required. Reach for it
  on purpose when you *want* the opaque store: quill-agnostic storage/migration
  infra that has no bundle and must write regardless of a drifted schema;
  store-now-validate-later editors holding in-progress input that `commit`
  would reject; or verbatim passthrough of fields the schema doesn't own. It is
  the lower layer, not a lighter `commit`: a typo'd field name stores silently
  and only surfaces at `quill.validate` / render.

Per-keystroke cost is the same either way (both mutate the in-memory `Document`
in place; no seam is crossed), so steering to the writer buys the type check for
free.

#### `DocumentWriter` / `CardWriter`: bind the quill once

`quill.writer(doc)` binds the quill's schema to the document once, so a form
editor or MCP writer that holds both issues bare verbs (the writer forwards to
the per-call `_commit*` ABI):

```ts
const ed = quill.writer(doc);                       // Rust `quill.writer(doc)` twin; new DocumentWriter(quill, doc) also works
ed.set("subject", "Q3 results");                    // strict-committed to the schema type
ed.setAll({ qty: "3", subject: "Q3" });             // all-or-nothing batch
ed.revise("subject", "Q3 **results**");             // typed AND anchor-preserving; returns the Receipt
ed.set("titel", "x");                               // throws UnknownField: a typo, not a fallback
ed.card(2).revise({}, "**note**");                  // a composable card's body: no field is the body
```

`DocumentWriter` / `CardWriter` are pure JS holding references to your existing
`quill` and `doc`: no WASM handle of their own, nothing to `free()`. `card(i)`
is lazy: it never throws; an out-of-range index throws `IndexOutOfRange` at the
write.

#### `DocumentReader`: the read twin

`quill.reader(doc)` carries the writer's ephemerality and schema authority:

```ts
const v = quill.reader(doc);
v.get("subject");                                   // the values form: every content leaf as its codec's text, else as stored
v.getContent("subject");                            // the same read as a `Content`, whichever write stored it
v.get({ card: 0 });                                 // a card's body markdown; its fields read through get
v.resolve();                                        // the render view: blank-filled, coerced, each field tagged with its source
```

`get` projects and `getContent` returns the `Content`; both decode through the codec
the field's **declared type** names, which is why they bind the quill and the
verbatim `doc.getStored` does not. An undeclared name throws `UnknownField`, a
type that is not a content leaf throws `FieldNotContent`, and an undecodable
value throws `FieldDecode`; an absent field reads back `undefined` and a
present-null `null`. A read never coerces a scalar (`qty: "3"` reads `"3"`);
`resolve()` is the coerced view.

### `engine.render(quill, parsed, opts?, today?, attachments?)` vs. `engine.open(quill, parsed, today?, attachments?)`

Use **`engine.render`** for one-shot exports (PDF/SVG/PNG/DOCX): compiles, emits
artifacts, done. Use **`LiveSession`** (returned by `engine.open`) for
reactive previews: the session is a persistent compiler. `paint` / `render` /
`regions` / `fieldAt` read its current compile without recompiling, except a
DOCX `render`, which compiles the session's sources once more with layout
probes to read the document's structure, and `update(doc)`
recompiles in place on each edit, returning a `ChangeSet` whose `dirtyPages`
tells you which pages to repaint (`dirty ∩ visible`). `update` is transactional:
on throw, every read keeps serving the last-good compile. Don't open a session
per export, and don't re-open per edit: `update` instead.

Both take the render date as an optional last argument (`YYYY-MM-DD`, default
the local date): what a `today` date field and a plate's `datetime.today()`
render as. A session keeps the date it opened with, so a preview left open past
midnight renders yesterday's until it is reopened.

`opts` takes `format`, `ppi`, `pages`, `regions` and `title`, on `engine.render` and
`session.render` alike. Any other key throws rather than reading as absent,
`today` included, so `engine.render(quill, doc, { today })` rejects instead of
rendering the local date. The date goes last:

```js
await engine.render(quill, doc, { format: "pdf" }, "2026-03-14");
```

A document that compiles to zero pages still produces a valid session
(`pageCount === 0`); `paint(ctx, 0, scale)` and `pageSize(0)` then throw. Branch on
`pageCount === 0` to render a "no pages to preview" UI rather than relying on
the throw.

Their `warnings` differ in reach. `engine.render` returns every
`quill.validate(doc)` warning but `backend::declined_construct`, then the
compile's own, a decline among them;
`session.render` and `session.warnings` carry the compile's alone, so read
`quill.validate(doc)` beside them. Neither carries the load's: those stay on
`doc.warnings`, and a revise's on its receipt. A DOCX render adds the
export's `docx::*` warnings: what the Word file leaves out or carries
differently from the laid-out page.

### Writer-supplied images

An image a writer supplies, an `image` field's `src` or a markdown image's `src`, names an attachment: bytes the host passes beside the document, never a path or a network address. A key is a relative path of ASCII letters, digits, `.`, `-` and `_` segments joined by `/`, such as `images/photo.jpg`, and `isAttachmentKey(s)` (on `init()`'s surface) tests one; `open`, `render` and `attach` throw `image::invalid_key` for any other string. `quill.references(doc)` lists the keys a document names; fetch their bytes and pass them as the trailing `attachments`, a `Map<string, Uint8Array>` or a plain object. A session copies them and keeps them across `update`, and `session.attach(key, bytes)` adds or replaces one, recompiling as `update` does:

```js
const keys = quill.references(doc);
const attachments = new Map(await Promise.all(keys.map(async (k) => [k, await store.get(k)])));
const session = await engine.open(quill, doc, undefined, attachments);
session.attach("images/photo.jpg", bytes);
```

A PNG or JPEG within the engine's ceiling draws: it decodes within 200 MB an image and 800 MB a session, at four bytes a pixel, eight for 16 bits a channel. Any other reference draws nothing and warns on the field naming it: `image::invalid_key` for a string that is no key, `image::missing`, `image::unsupported`, `image::too_large` or `image::over_budget`.

### Canvas Preview

`session.paint(ctx, page, scale)` rasterizes a page directly into a
`CanvasRenderingContext2D` (main thread) or
`OffscreenCanvasRenderingContext2D` (Worker), skipping PNG/SVG byte
round-trips.

`scale` is backing-store pixels per point. The painter owns `canvas.width` /
`canvas.height`, reducing `scale` where it must so neither exceeds 16384 px;
consumers own `canvas.style.*`. A canvas styled to fill its page box
needs nothing back from the paint:

```ts
canvas.style.width = "100%";                 // the box sets the display size
const cssPxPerPt = canvas.clientWidth / session.pageSize(0).widthPt;
if (cssPxPerPt > 0) {                        // 0 while the canvas has no layout box
  session.paint(canvas.getContext("2d")!, 0, cssPxPerPt * window.devicePixelRatio);
}
```

- Fold `devicePixelRatio`, in-app zoom, and `visualViewport.scale` into `scale`.
- A canvas with no layout box (`display: none` on it or an ancestor, detached,
  in a zero-width container) has `clientWidth` 0, and a 0 scale throws
  `backend::invalid_raster_scale`: skip the paint, and paint when a
  `ResizeObserver` reports a width.
- `paint` writes the whole backing store with `putImageData`, which ignores the
  2D context transform, `globalAlpha`, and clip. Give each visible page its own
  `<canvas>`: no compositing, sub-rect, or transform reaches through `paint`.
- `paint` is always a full repaint, and there is no per-page raster cache. Keep
  a page's canvas alive while it stays near the viewport: an idle canvas retains
  its pixels for free, whereas pooling one canvas across pages re-renders on
  every scroll.
- `pageCount` and `pageSize(page)` read the current compile, not the session:
  cache them between committed `update`s only. After one, the count is
  `ChangeSet.pageCount`, and every page in `ChangeSet.dirtyPages` needs its
  `pageSize` re-read.
- In a Worker, pass an `OffscreenCanvasRenderingContext2D`. An
  `OffscreenCanvas` has no layout box to measure, so the main thread posts the
  scale. Loading the WASM module inside the Worker is the host's
  responsibility.
- `paint` / `pageSize` throw on a page the compile does not have, a zero-page
  compile included, naming the index and the `pageCount` that excludes it. That
  throw is the whole contract: open the session and handle it.

### Schema model

A field declares no `required` key and an unanswered field draws no diagnostic; [`default`](https://quillmark.dev/quills/quill-yaml-reference/#default) is what an unanswered field renders.

### Errors

Every method that can fail throws a **`QuillmarkError`**: a JS `Error` with
`.diagnostics` attached. The type and a guard are exported from the root:

```ts
import { isQuillmarkError, type QuillmarkError } from "@quillmark/wasm";

try {
  const result = await engine.render(quill, doc);
} catch (e) {
  if (isQuillmarkError(e)) {
    for (const d of e.diagnostics) console.error(d.severity, d.message);
  } else {
    throw e; // not a quillmark failure: programming error, re-throw
  }
}
```

**Delivery follows the function, not the failure.** A synchronous method throws;
a promise-returning one rejects. The promise-returning surface is `init` and the
four `Engine` verbs (`render`, `open`, `load`, `supportedFormats`), so a programming
error reached through one of them (a foreign handle, an unregistered backend)
rejects like any other failure. Nothing here both returns
a promise and throws, so a `.catch` on a promise-returning call is a whole
guard.

`QuillmarkError` is a **structural interface, not a class**: the WASM layer
throws a real `Error` and attaches the property, so there is no constructor to
`instanceof` against. Narrow with `isQuillmarkError`, which also works on errors
from any build or WASM instance in the page.

`diagnostics` is always non-empty and its first entry is an error; [Diagnostic Codes](https://quillmark.dev/reference/diagnostic-codes/) has the shape, the code namespaces and the warnings that follow. The same shape applies to every throw site:

- `Document.parse`: parse errors (missing root `$quill` metadata, YAML
  errors, `parse::input_too_large` for inputs > 10 MiB).
- `Document` mutators (`unchecked.storeField`, `unchecked.insertCard`, the writer's `set`, etc.): a namespaced `edit::*` `code` on `diagnostics[0]`.
- `engine.render` / `session.render`: backend compilation failures and
  validation errors.
- An object argument carrying a key its verb does not read: the render
  options, `new Engine` options, an `Addr`, a `CardInput`. Every own string
  key counts, a non-enumerable one and one holding `undefined` included. The
  argument must be a plain object, its prototype `null`, `Object.prototype`
  of any realm, or a null-prototype object whose keys count too, so a `Map`, a
  class instance or `Object.create({ … })` throws. A payload item and a
  `$ext` or `$seed` value read their own
  enumerable keys alone: a non-enumerable or inherited key there is neither
  read nor refused.
  The diagnostic names the key or what was passed, and carries no `code`: it
  is a call site to fix, not a condition to route on.
- `engine.render(quill, parsed)` against a quill whose *name* differs
  (`quill::name_mismatch`) or whose *version* falls outside the document's
  selector (`quill::version_mismatch`): a throw, never a warning.
- The four `Engine` verbs against a quill whose declared `backend:` is not in
  the registry: `engine::backend_not_found`, the code core raises for the same
  condition, hinting the registered ids.
- The `Engine` verbs, `session.update`, and the writer/reader binds against a
  value that is not one of *this* copy's handles — the wrong type, or the right
  class from a second copy of `@quillmark/wasm`: `runtime::not_a_quill` /
  `runtime::not_a_document`, hinting `npm ls @quillmark/wasm` for the second
  case. Two copies are two WASM memories and two `Quill`/`Document` classes;
  dedupe to one. Elsewhere a foreign handle meets wasm-bindgen's own
  `expected instance of …`, which is not a `QuillmarkError`.

### Lifecycle

Handles begin at [`init`](#initialization), which instantiates the core build;
`Engine` instantiates a backend on the first render against it.

The wasm bindings are built with `--weak-refs`, so dropped `Document`,
`Quill`, and `LiveSession` handles are reclaimed by `FinalizationRegistry`
without manual `.free()` discipline. `.free()` is still emitted as an eager
teardown hook for callers that want deterministic release.

`engine.render` and `engine.open` read the `quill` and `doc` handles
synchronously, before their first await, so freeing a handle as soon as the
call returns: `try { return engine.render(quill, doc); } finally
{ doc.free(); }`: is safe even on the first render, while the backend
binary is still loading.

The package floor is Node 22+ (`engines: { node: ">=22" }`) and current
evergreen browsers; `--weak-refs` itself only needs Node 14.6+. The `using`
sugar ([explicit resource management][erm]) needs Node 24 and is optional;
an explicit `try` / `finally` is the equivalent, and the form that also runs
on Node 22 and in a browser that hasn't shipped it:

```ts
const session = await engine.open(quill, doc);
try {
  for (let p = 0; p < session.pageCount; p++) {
    session.paint(canvases[p].getContext("2d")!, p, scale);
  }
} finally {
  session.free();
}
```

[erm]: https://github.com/tc39/proposal-explicit-resource-management
