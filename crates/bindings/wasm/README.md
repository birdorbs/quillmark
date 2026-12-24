# Quillmark for JavaScript

**Turn data into documents.** Quillmark makes PDF and Word documents from your JavaScript data, in Node and in the browser. A **quill** is a document template: the fields a document fills in, and how they flow into a layout in [Typst](https://typst.app). Your code fills in the fields, Quillmark checks them, and you get back a PDF, SVG, PNG, or Word file.

![An invoice template's typed fields, the values filled in, the error raised when a quantity is the word "six", and the finished invoice with its totals calculated.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/invoice-hero-light.png)

[Try it in the browser](https://play.quillmark.dev/) or read [why Quillmark](https://quillmark.dev/getting-started/why/).

- **Typed fields**: a misspelled field or a value of the wrong type throws an error that names the field.
- **Layout outside your code**: fonts, margins and page breaks live in the quill, and JavaScript passes values.
- **Existing PDF forms**: a quill can also [fill a form you already have](https://quillmark.dev/quills/acroform-backend/).
- **Runs where your code does**: rendering is WebAssembly, so a page can make a PDF without sending the data to a server.

To render from a terminal, use the [`quillmark`](https://www.npmjs.com/package/quillmark) command line.

## Install

```bash
npm install @quillmark/wasm
```

Node 22 or later, or a current browser. TypeScript types included.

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
#let field(..args) = qm.ink(qm.data, ..args)

#set page(width: 8in, height: 4.5in, margin: 0.4in, fill: rgb("#f3efe6"))
#set text(fill: rgb("#1c2522"))

#rect(width: 100%, height: 100%, stroke: 1.5pt + rgb("#2c5845"))[
  #set align(center + horizon)
  #text(13pt, fill: rgb("#2c5845"), smallcaps[Certificate of Completion])

  #text(36pt, field("name"))

  completed #field("hours") hours of *#field("course")*

  #field("awarded", "[month repr:long] [day padding:none], [year]")

  #text(9pt, fill: rgb("#2c5845"))[Birdorbs Paper Company]
]
```

Save this next to the folder as `make-certificates.mjs` and run `node make-certificates.mjs`:

```js
import { readFileSync, writeFileSync } from "node:fs";
import { init, Engine } from "@quillmark/wasm";

const people = [
  { name: "Dwight Space", course: "Forklift Safety", hours: 12, awarded: "2026-03-14" },
  { name: "Jim Helvetica", course: "Paper Cut Prevention", hours: 8, awarded: "2026-03-15" },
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

It writes `Dwight Space.pdf` and `Jim Helvetica.pdf`:

![The certificate made for Dwight Space: 12 hours of Forklift Safety, dated March 14, 2026, from Birdorbs Paper Company, on cream paper inside a green border.](https://raw.githubusercontent.com/birdorbs/quillmark/main/docs/assets/gallery/certificate.png)

For Word files, use `format: "docx"` and a `.docx` name. An `hours` of `"twelve"` stops the script before that certificate renders:

```text
Error: `hours` is not an integer
```

`fromTree` takes a quill's files by path: include every image and font it uses.

## In the browser

The same calls work in a page. Pack the quill with `npx quillmark pack`, `fetch` the file, and load it with `Quill.fromBundle(bytes)`. Vite 7's dev server needs one setting to find the WebAssembly:

```js
// vite.config.js
export default { optimizeDeps: { exclude: ["@quillmark/wasm"] } };
```

### Live preview

For a ready-made editor and preview, use [`@quillmark/svelte`](https://quillmark.dev/embed/editor/). To paint pages yourself:

```js
const pages = document.querySelector("#pages"); // an empty element
const session = await engine.open(quill, doc);

function draw(numbers) {
  while (pages.children.length > session.pageCount) pages.lastChild.remove();
  while (pages.children.length < session.pageCount) pages.append(document.createElement("canvas"));
  for (const n of numbers) {
    const canvas = pages.children[n];
    canvas.style.width = "100%";
    const scale = canvas.clientWidth / session.pageSize(n).widthPt;
    if (scale > 0) session.paint(canvas.getContext("2d"), n, scale * devicePixelRatio);
  }
}
draw([...Array(session.pageCount).keys()]);

// After each edit to doc:
draw(session.update(doc).dirtyPages);
// When the preview closes:
session.free();
```

A hidden element has no width: draw every page once a `ResizeObserver` reports one.

To find the field under a click, give `session.fieldAt` the point in PDF units, measured from the bottom left of the page:

```js
pages.addEventListener("click", (e) => {
  const n = [...pages.children].indexOf(e.target);
  if (n < 0) return;
  const { widthPt, heightPt } = session.pageSize(n);
  const k = e.target.clientWidth / widthPt;
  console.log(session.fieldAt(n, e.offsetX / k, heightPt - e.offsetY / k, 4 / k)); // "main.name", "main.tags[0]", "main.body"
});
```

### A form of your own

In React, Vue or no framework, draw the form from `quill.schema`. This page makes one input for each field of the certificate above, shows what is wrong as people type, and downloads the PDF. `npx quillmark pack certificate -o public/certificate.quill` writes the file it fetches.

```html
<form id="form"></form>
<button id="download">Download PDF</button>
<script type="module" src="/form.js"></script>
```

```js
// form.js
import { init, Engine } from "@quillmark/wasm";

const { Quill, Document } = await init();
const engine = new Engine();
const file = await fetch("/certificate.quill");
const quill = Quill.fromBundle(new Uint8Array(await file.arrayBuffer()));
const doc = new Document("certificate");

const form = document.querySelector("#form");
const inputTypes = { integer: "number", number: "number", date: "date" };

for (const [name, field] of Object.entries(quill.schema.main.fields)) {
  const label = document.createElement("label");
  const input = document.createElement("input");
  const error = document.createElement("output");
  input.type = inputTypes[field.type] ?? "text";
  input.addEventListener("input", () => {
    error.value = "";
    try {
      if (input.value === "") doc.removeField(name);
      else quill.writer(doc).set(name, input.type === "number" ? input.valueAsNumber : input.value);
    } catch (e) {
      error.value = e.message;
    }
  });
  label.append(field.title ?? name, input, error);
  form.append(label);
}

document.querySelector("#download").addEventListener("click", async () => {
  const { artifacts } = await engine.render(quill, doc, { format: "pdf" });
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([artifacts[0].bytes], { type: "application/pdf" }));
  link.download = "certificate.pdf";
  link.click();
  URL.revokeObjectURL(link.href);
});
```

`quill.schema` describes every field, with its type, title, description and choices, for a form to draw. Read a value with `quill.reader(doc).get(name)`, write one with `quill.writer(doc).set(name, value)`, and clear one back to its default with `doc.removeField(name)`. The body has the address `{}`: read it with `get({})` and write it with `revise({}, markdown)`. Then show what `quill.validate(doc)` returns beside the field each `path` names.

### In a worker

A render holds the page's thread. `new WorkerEngine()` in place of `new Engine()` renders in a Web Worker instead. A session's `pageCount`, `warnings`, `pageSize`, `regions`, `links`, `widgets` and `fieldBoxes` still answer at once; its `update`, `attach`, `render`, `paint`, `fieldAt`, `positionAt`, `locate`, `coverage` and `fit` return promises, so the preview above awaits them:

```js
draw((await session.update(doc)).dirtyPages);

pages.addEventListener("click", async (e) => {
  const n = [...pages.children].indexOf(e.target);
  if (n < 0) return;
  const { widthPt, heightPt } = session.pageSize(n);
  const k = e.target.clientWidth / widthPt;
  console.log(await session.fieldAt(n, e.offsetX / k, heightPt - e.offsetY / k, 4 / k));
});
```

A host that serves the Worker's script itself passes `worker`, a function returning the `Worker`; the script is `@quillmark/wasm/worker`.

## Next

| To | Read |
|---|---|
| Add images, store documents, or handle errors | [Render from code](https://quillmark.dev/integration/) |
| Look up a method or an option | The package's commented types, `runtime/runtime.d.ts` and `core/wasm.d.ts` |
| Design a quill of your own beside a live preview | [Create a quill](https://quillmark.dev/quills/creating-quills/) |
| Have a language model fill documents | [Fill documents from an LLM](https://quillmark.dev/integration/llm/) |

## Status

Pre-1.0: any release can change the API. [What that means](https://quillmark.dev/getting-started/why/#stability). [Changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md), [issues](https://github.com/birdorbs/quillmark/issues).

Maintained by [birdorbs](https://birdorbs.com/) under Apache 2.0.
