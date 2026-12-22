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
| Look up a method, an option or an error | [JavaScript API](https://quillmark.dev/integration/javascript/) |
| Build documents from your data, add images, or write the body in Markdown | [Render from Code](https://quillmark.dev/integration/) |
| Put a form editor with a live preview in your app | [Editor and Preview](https://quillmark.dev/embed/editor/) |
| Design a quill of your own beside a live preview | [Creating Quills](https://quillmark.dev/quills/creating-quills/) |
| Save documents and load them again later | [Storing Documents](https://quillmark.dev/integration/persistence/) |
| Have a language model fill documents | [Fill Documents from an LLM](https://quillmark.dev/integration/llm/) |

## Used by

[TongueToQuill](https://tonguetoquill.com): 150K+ real-world documents exported for 65K+ government users. Quillmark is not affiliated with or endorsed by the Department of Defense, the Department of the Air Force, or any Military Service.

## Status

Quillmark is pre-1.0, and any release can change the API. Its [stability statement](https://github.com/birdorbs/quillmark#status) says what any release can change and what every release keeps, and the [changelog](https://github.com/birdorbs/quillmark/blob/main/CHANGELOG.md) records each one. Report bugs in [GitHub issues](https://github.com/birdorbs/quillmark/issues).

Quillmark is maintained by [birdorbs](https://birdorbs.com/) and licensed under Apache 2.0.
