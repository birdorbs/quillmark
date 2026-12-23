---
title: "JavaScript API"
description: "API reference for @quillmark/wasm, the Quillmark package for Node and the browser: init, Engine, Quill, Document, the typed writer and reader, live sessions and errors."
---

Every class, method and function of the [`@quillmark/wasm`](https://www.npmjs.com/package/@quillmark/wasm) package on npm. For a first render, start at [Render from Code](index.mdx#a-first-render).

```bash
npm install @quillmark/wasm
```

The package ships TypeScript types, whose comments hold each method's full contract.

## Load the package

```js
import { init, Engine } from "@quillmark/wasm";

const { Quill, Document } = await init();
```

`init` loads the WebAssembly and resolves to `Quill`, `Document` and the [helper functions](#helper-functions). Everything they do is synchronous. The same two lines work in Node, in a browser and in a server-rendered app, and a static `import` is safe in all three.

- **Call it wherever you need it**: each route, worker or entry point can `await init()`, and all but the first call in a realm are free. A worker loads its own copy.
- **It loads no renderer.** An editor that only parses and validates downloads the small core build. `Engine` fetches the render build on the first render.
- **To serve the core binary yourself**, pass bytes, a `Response`, a `WebAssembly.Module` or a URL to the first call. A later call with a different source rejects with `runtime::init_conflict`.
- **Vite's dev server** moves the package away from its binary, and `init` rejects with `runtime::init_failed`. Exclude it:

```js
// vite.config.js
export default { optimizeDeps: { exclude: ["@quillmark/wasm"] } };
```

The package needs Node 22 or later, or a current browser. An app must hold one copy of it: a `Quill` or `Document` from a second copy is refused with `runtime::not_a_quill` or `runtime::not_a_document`, and `npm ls @quillmark/wasm` finds the duplicate.

## `Engine`

One engine serves a whole process. Every method is async.

| Call | What it does |
|---|---|
| `new Engine({ fonts, backends })` | Both options are optional. `fonts` is an array of font files as `Uint8Array`, for text a writer sets in a font. `backends` maps a backend id to `{ load, formats }`, to add a renderer or load one from elsewhere |
| `render(quill, doc, options, today, attachments)` | Renders once and returns `{ artifacts, warnings, outputFormat, regions }`. Each artifact has `bytes`, `format` and `mimeType` |
| `open(quill, doc, today, attachments)` | Opens a [`LiveSession`](#live-preview) for a preview that follows edits |
| `load(quill)` | Fetches the quill's renderer ahead of the first render |
| `supportedFormats(quill)` | The formats the quill can render to, without loading the renderer |
| `fontFaces(quill)` | The font faces from `fonts` that a writer can choose in this quill |
| `check(quill, today)` | Renders the quill's empty, blank and example documents and returns every problem found |

`render`'s options are below. Any other key throws.

| Option | Meaning |
|---|---|
| `format` | `"pdf"`, `"svg"`, `"png"` or `"docx"`. Without one, the backend's first |
| `ppi` | Pixels per inch for PNG, 144 by default |
| `pages` | An array of page numbers to render, counted from 0 |
| `regions` | `true` also returns where each field landed on the page |
| `title` | The title written into a PDF or Word file |

`today` is the date the document renders as, a string `"YYYY-MM-DD"` rather than a `Date`, and defaults to the local date. It is an argument, not an option:

```js
await engine.render(quill, doc, { format: "pdf" }, "2026-03-14");
```

`attachments` holds the images a document names, as a `Map` or an object from key to bytes. [Images from your code](index.mdx#images-from-your-code) shows it, and `quill.references(doc)` lists the keys.

`typstWorkspace(engine, quill, doc, options, today)`, exported beside `Engine`, returns the files Typst's own tools need to compile the quill with this document's data.

## `Quill`

A loaded quill. Load it once and reuse it.

| Call | What it does |
|---|---|
| `Quill.fromTree(tree)` | Loads a quill from a `Map` or object of file path to `Uint8Array`. Include every image and font it uses |
| `Quill.fromBundle(bytes)` | Loads a `.quill` file |
| `toTree()`, `toBundle()` | The quill as files, or as `.quill` bytes |
| `Quill.excludeOf(quillYaml)` | Answers `excludes(path, isDirectory)`: which files in a quill's folder to leave out when you read it |

| Property | What it holds |
|---|---|
| `schema` | The fields and cards the quill declares, in display order. Draw a form from it |
| `authoringSchema` | A JSON Schema for the document a language model writes |
| `metadata` | Name, version, backend, author and description, with license and homepage where declared |
| `backendId` | `"typst"` or `"acroform"` |
| `warnings` | Problems found at load that did not stop it |

### Make a document

| Call | What it returns |
|---|---|
| `quill.parse(markdown)` | A document from Markdown, with its fields read by the quill's schema |
| `new Document("name")` | A blank document. A field left unset renders its default, or blank |
| `quill.emptyDocument()` | The same, already carrying the quill's name and version |
| `quill.seedDocument()` | A starter to fill in, with one card of each kind |
| `quill.seedCard(kind, overlay)` | One starter card. `overlay` replaces its starting values |
| `quill.exampleDocument()` | The quill's filled-in example, or `undefined` when it declares none |
| `quill.fromAuthoring(json)` | A document from the JSON a language model wrote. `quill.toAuthoring(doc)` is the reverse |
| `Document.parse(markdown)` | A document from Markdown when you do not have its quill |
| `Document.fromStored(json)` | A document saved with `toStored` |

### Check a document

| Call | What it does |
|---|---|
| `quill.validate(doc)` | Returns every problem as a [diagnostic](../reference/diagnostic-codes.md). An error blocks a render and a warning does not |
| `quill.conform(doc)` | Converts a document from `Document.parse` or `fromStored` to the quill's types in place, and returns a warning for each value it could not convert. Safe to call on every load |
| `quill.references(doc)` | The attachment keys the document's images name |
| `quill.compileData(doc, today)` | The JSON the layout receives |

`parse`, `conform` and `render` throw when the document names another quill, or a version this quill does not satisfy.

## Write fields

`quill.writer(doc)` writes by the schema: it converts each value to the field's type, and throws on a value that does not fit or a name the quill does not declare.

```js
const w = quill.writer(doc);
w.set("subject", "Q3 results");
w.setAll({ qty: "3", subject: "Q3" });         // all or nothing
w.revise({}, "The **body**, as Markdown.");
w.addCard("note", { author: "Basho" }, "Its body.");
w.card(0).set("author", "Issa");
```

| Call | What it does |
|---|---|
| `set(name, value)` | Writes one field and keeps comment anchors on the text that survives. Returns `{ droppedAnchors, warnings }` |
| `setAll(fields)` | Writes several and returns the same. If one is bad, none is written, and the error lists every bad one |
| `revise(addr, text)` | Rewrites the body or a text field, keeping comment anchors on the text that survives |
| `reviseDocument(markdown)` | Rewrites the whole document the same way |
| `addCard(kind, fields, body, at)` | Adds a card at the end, or at index `at`, and returns its `id` and warnings |
| `removeCard(card)` | Removes a card, named by index or `id`, and returns it |
| `card(card)` | A writer for one card, named by index or `id`, with `set`, `setAll`, `revise` and `hashAt` |
| `hash()`, `hashAt(addr)` | What a writer read. Pass it as `{ baseHash }` to `reviseDocument` or `revise`, and a write over a newer value throws `edit::stale_base` |

`doc.unchecked` writes without a quill, for storage and migration code: `storeField(addr, value)` and `insertCard(card, at)`. A misspelled name is stored as it is and surfaces only at `quill.validate`.

### Addresses

`addr` names one value in a document as `{ card, field }`. Without `card` it is the main card, and without `field` it is the body. A string is short for `{ field }`.

| Address | What it names |
|---|---|
| `"subject"` | The main card's `subject` |
| `{}` | The main body |
| `{ card: 2, field: "qty" }` | `qty` on the card at index 2 |
| `{ card: "c3xk7p" }` | The body of the card with that `id`, wherever it moves |

`doc.pathFor(addr)` gives the same address as the path a diagnostic or a region carries. `MAIN_CARD_ADDR` is `{}` under a name.

## Read fields

`quill.reader(doc)` reads by the schema, and an undeclared name throws.

| Call | What it returns |
|---|---|
| `get(addr)` | Rich text as Markdown, text as a string, any other value as stored. `undefined` when absent |
| `getContent(addr)` | The same field as a content object, for an editor |
| `getContentAt(addr, path)` | Content inside a list or object field, such as `[0]` |
| `resolve(today)` | The values a render uses, blanks and defaults filled in, each with its source |

Without a quill, `doc.getStored(addr)` returns the value exactly as stored.

A whole number too large for a JavaScript number, past 2^53, reads as a `bigint` everywhere a value does. It writes back unchanged, and `JSON.stringify` throws on it.

## `Document`

| Member | What it is |
|---|---|
| `main`, `cards`, `card(card)`, `cardCount`, `cardId(index)` | The main card and the others. A card has `kind`, `id`, `payloadItems` and `body`, and `card` takes its index or `id` |
| `quillRef`, `setQuillRef(ref)` | The quill the document names. `Document.quillRefHint()` describes the format |
| `warnings` | What the parse or load warned about |
| `removeField(addr)`, `moveCard(card, to)`, `removeCard(card)` | Changes that need no schema |
| `toMarkdown(addr, { annotated })` | The document, or one value, as Markdown. `annotated: true` also marks comment anchors |
| `equals(other)`, `hash(addr)`, `hashAt(addr)`, `clone()` | Compare and copy |
| `pathFor(addr)`, `cardPath(card)` | The path of a value or a card |

### Save and load

Save `doc.toStored()`, not Markdown. [Storing Documents](persistence.mdx) has what the format promises.

| Call | What it does |
|---|---|
| `toStored()` | The document as a versioned JSON string |
| `Document.fromStored(json)` | Loads it back, upgrading an older version |
| `Document.storageVersionOf(text)` | The version tag, or `undefined` for text that is not a stored document. Never throws |
| `Document.currentStorageVersion()` | The tag this release writes |

### Your own data on a document

`$ext` holds data of yours that never reaches the page. `$seed` holds the values new cards of a kind start with.

| Call | What it does |
|---|---|
| `getExt(addr)`, `storeExt(addr, value)`, `removeExt(addr)` | Read, replace or remove a card's `$ext` |
| `seedOverlay(kind)`, `storeSeedOverlay(kind, overlay)`, `removeSeedOverlay(kind)` | Read, merge or remove a kind's `$seed` |

### Edit content in place

These serve a rich-text editor. Each write takes `{ base }`, the `doc.hash(addr)` of the value you read, and returns a receipt with the applied change, the new hash and any comment anchors it dropped. They name a card by `id`, never by index. Offsets are JavaScript string indices.

| Call | What it does |
|---|---|
| `read(addr)` | The content object |
| `blocks(addr)`, `blockAt(addr, at)` | Its blocks, or the one holding an offset |
| `apply(addr, change)` | Runs a list of steps, all or none |
| `applyBlocks(addr, ops)` | Replaces, inserts or deletes blocks by id |
| `revise(addr, markdown)`, `replace(addr, content)` | Rewrites the value from Markdown or a content object |
| `splitBlock(addr, at)`, `joinBlocks(addr, id)`, `deleteRange(addr, start, end)` | Enter, Backspace, and deleting a selection |
| `indent(addr, first, last)`, `outdent(addr, first, last)`, `wrap(addr, first, last, kind)` | List nesting, and wrapping in a list or quote |
| `anchorContexts()`, `anchorContext(id)`, `reattach(selectors)` | Where each comment anchor sits, and putting back ones an edit dropped |

An anchor whose id starts with `TRANSIENT_ANCHOR_PREFIX` is [never saved](persistence.mdx#transient-anchors).

## Live preview

`engine.open` returns a `LiveSession`, which keeps one compile and updates it on each edit. To export once, use `render` instead. For a ready-made editor and preview, use [`@quillmark/svelte`](/embed/editor/).

```js
const session = await engine.open(quill, doc);
// after each edit:
const { dirtyPages } = session.update(doc);    // repaint these, if they are on screen
// when the preview closes:
session.free();
```

If `update` throws, the session keeps showing the last good compile. It also keeps the date it opened with.

| Member | What it does |
|---|---|
| `update(doc)`, `attach(key, bytes)` | Recompiles after an edit or with a new image, and returns `{ pageCount, dirtyPages }` |
| `render(options)` | Exports what is on screen. Synchronous |
| `pageCount`, `pageSize(page)` | How many pages, and a page's `widthPt` and `heightPt` |
| `paint(ctx, page, scale)` | Draws a page into a canvas |
| `warnings` | The compile's warnings. `quill.validate(doc)` has the rest |
| `fieldAt(page, x, y, tolPt)`, `positionAt(page, x, y, tolPt)` | The field under a click, and the text offset in it |
| `regions()`, `fieldBoxes(field)`, `locate(field, pos)` | Where fields, and offsets in them, sit on the page |
| `coverage()` | Which filled-in fields a click can reach |
| `widgets()`, `fit(index, text)` | A PDF form's boxes, and how one would set some text |

### Paint a page

`paint` sets the canvas's `width` and `height`. You set its CSS size:

```js
canvas.style.width = "100%";
const pxPerPt = canvas.clientWidth / session.pageSize(0).widthPt;
if (pxPerPt > 0) {
  session.paint(canvas.getContext("2d"), 0, pxPerPt * devicePixelRatio);
}
```

- A hidden canvas has no width, and a scale of 0 throws. Paint it when a `ResizeObserver` reports a width.
- Give each visible page its own canvas and keep it while the page is near the viewport. `paint` redraws the whole page and ignores the context's transform and clip.
- A document can compile to no pages. Check `pageCount` first, since `paint` and `pageSize` throw on a page that does not exist.
- A worker can paint into an `OffscreenCanvas`. Send it the scale from the main thread. [`WorkerEngine`](#render-in-a-web-worker) runs that worker for you.

Positions are PDF points from the page's bottom-left corner. To turn a click into one, divide by the CSS pixels per point and flip `y`:

```js
const { heightPt } = session.pageSize(0);
const field = session.fieldAt(0, event.offsetX / pxPerPt, heightPt - event.offsetY / pxPerPt);
```

## Render in a Web Worker

A compile holds the thread it runs on, and so does a paint, so a long document on a slow machine makes keystrokes wait. `WorkerEngine` runs the render build in a Web Worker. Quills and documents stay on the page, so editing them is still synchronous.

```js
import { init, WorkerEngine } from "@quillmark/wasm";

const engine = new WorkerEngine();
const session = await engine.open(quill, doc);
// after each edit:
const { dirtyPages } = await session.update(doc);
```

It has [`Engine`](#engine)'s methods, and `open` returns a `WorkerSession`: a `LiveSession` whose slow methods return promises.

| Member | How it answers |
|---|---|
| `update`, `attach`, `render`, `paint`, `coverage`, `fit`, `fieldAt`, `positionAt`, `locate` | With a promise |
| `pageCount`, `pageSize`, `warnings`, `regions`, `fieldBoxes`, `widgets` | At once, from the last compile whose `update` or `attach` resolved |

- **Updates do not queue up.** One made during a compile waits for it, and a later one takes its place, so all the edits made during a compile cost one more.
- **A crash ends the worker, not the page.** Its calls and sessions reject with `runtime::backend_trapped`, and the engine's next call starts another worker. Open the session again on it.
- **`engine.terminate()`** stops the worker at once, whatever it is running, and gives back its memory.
- **It needs a browser and the built-in backends.** In Node, or to add a backend, use `Engine`. `new WorkerEngine({ fonts, worker })` takes `fonts` as `Engine` does.
- **A Content-Security-Policy** needs `worker-src 'self'`.
- **A bundler that does not follow `new Worker(new URL(...))`** needs the package's `runtime/worker.js` built and named: `new WorkerEngine({ worker: () => new Worker(url, { type: "module" }) })`.

## Helper functions

`init` resolves to these beside `Quill` and `Document`.

| Function | What it does |
|---|---|
| `importMarkdown(markdown, shape)`, `exportMarkdown(content, { annotated })` | Markdown to a content object, and back |
| `formatDiagnostic(diagnostic)` | A diagnostic as the text the command line prints |
| `parseDocPath(path)`, `formatDocPath(segments)` | A diagnostic's `path` to segments, and back |
| `isAttachmentKey(key)` | Whether a string can name an attachment |
| `isInline(content)`, `isLines(content)`, `isPlain(content)` | Whether content fits a one-line, multi-line or plain-text field |
| `normalize(content)`, `repair(raw)` | The canonical form of a content object, or a valid one from a merge |
| `diff(before, after)`, `diffRange(before, after, range)`, `invert(change, before)` | The change between two values, and its undo |
| `mapPos(change, pos, assoc)`, `inheritedMarks(content, at)` | Where a cursor lands after a change, and the formatting typed text takes |

`VARIANT_DISCRIMINANT_KEY`, exported beside `init`, is the key that holds the chosen member of an `enum` field with variants.

## Errors

Every failure of a document, a quill or a render is an `Error` with a `diagnostics` array. Synchronous methods throw it; `init` and the `Engine` methods reject with it.

```js
import { isQuillmarkError } from "@quillmark/wasm";

try {
  await engine.render(quill, doc, { format: "pdf" });
} catch (error) {
  if (!isQuillmarkError(error)) throw error;
  for (const d of error.diagnostics) console.error(d.code, d.path, d.message);
}
```

Use `isQuillmarkError` rather than `instanceof`: `QuillmarkError` is a TypeScript type, not a class. [Diagnostic Codes](../reference/diagnostic-codes.md) lists every code. Two concern the render build:

- **`runtime::backend_load_failed`**: the render build did not download. The next call tries again.
- **`runtime::backend_trapped`**: a render ran out of memory or crashed. Every later render in that worker or process fails the same way, so restart it. [`WorkerEngine`](#render-in-a-web-worker) restarts its own.

## Memory

Quills, documents and sessions are freed when they are garbage collected. Call `free()` to release one sooner, as when a preview closes. `render` and `open` read the quill and document before they return a promise, so you can free both right after the call.
