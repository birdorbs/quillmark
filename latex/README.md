# LaTeX backend prototype

A Quillmark backend that typesets a LaTeX plate with [Tectonic](https://tectonic-typesetting.github.io), natively and in a browser. It is written as a project outside Quillmark's repository would be: it depends on the published crates and on the published `@quillmark/wasm`, and changes neither. It reaches Quillmark through `Engine::register_backend`.

| Crate | Licence | Holds |
|---|---|---|
| `quillmark-latex` | Apache-2.0 | The backend: content to LaTeX, the plate's `quillmark` package, page raster. It takes a TeX engine as a `TexEngine` and names none. |
| `tectonic` | GPL-3.0-or-later | Tectonic as that engine: Wasmtime natively, a WASI shim in a browser worker. |

Tectonic's crates declare MIT, but its PDF writer comes from dvipdfmx, whose files are GPL-2.0-or-later, so what links or bundles the engine ships under the GPL with its source. Neither the module nor any TeX file is in this repository.

## A LaTeX quill

`Quill.yaml` says `backend: latex` and names its document as `plate_file` under `latex:`. The document loads `quillmark`, and prints fields by their plate address:

```tex
\usepackage{quillmark}
\qmifblank{project}{}{\section*{\qm{project}}}
\qmifeq{state}{at_risk}{\textbf{At risk}}{}
\qmeachcard{milestone}{\subsection*{\qm{\qmthis.title}} \qm{\qmthis.$body}}
```

`quillmark-latex/src/quillmark.sty` describes each command. `tectonic/quills/status_report` is a whole one.

## Running it

It needs Tectonic's WASI module, `wasm/tectonic_wasi.wasm` of [mgilbir/tecgonic](https://github.com/mgilbir/tecgonic), and one or more TeX trees, such as TeX Live 2026's `texmf-dist`. From this directory:

```sh
export QUILLMARK_TECTONIC=…/tectonic_wasi.wasm QUILLMARK_TEX_BUNDLE=…/bundle
cargo run --release -p quillmark-latex-tectonic --example bundle -- $QUILLMARK_TECTONIC $QUILLMARK_TEX_BUNDLE …/texmf-dist
cargo test --release -p quillmark-latex-tectonic -- --ignored
cargo run --release -p quillmark-latex-tectonic --example render -- $QUILLMARK_TECTONIC $QUILLMARK_TEX_BUNDLE tectonic/quills/status_report tectonic/quills/status_report.md 2026-12-23 out
```

## In a JavaScript app

`tectonic/web` is the backend as an npm package, unpublished. `@quillmark/wasm`'s engines run no backend but their own, so it exports an engine beside them, `LatexEngine`, which takes that package's `Quill` and `Document` and answers as its `WorkerEngine` does:

```js
import { init } from '@quillmark/wasm'
import { LatexEngine } from 'quillmark-latex'

const { Quill, Document } = await init()
const engine = new LatexEngine({ tectonic: '/tectonic.wasm', bundle: '/bundle/' })
const session = await engine.open(Quill.fromTree(files), Document.parse(markdown))
```

- An app with quills of several backends picks the engine by `quill.backendId`.
- The page holds `@quillmark/wasm`'s core build. The Worker holds a build of the backend with a core of its own, and a quill's files and the stored document cross to it. A stored document names its storage version: a core reads its own and older ones, and refuses a newer one.
- The app serves Tectonic's module and the bundle, one file per TeX file, and passes their addresses. TeX files are fetched as a document first reads them. From another origin they need CORS headers.
- `engine.terminate()` is what stops a plate that never finishes.
- A session has `update`, `paint`, `render`, `warnings`, `pageCount` and `pageSize`, and no fields' places.

`tectonic/web/example` is an editor over it, built with Vite. With `wasm-bindgen-cli` 0.2.130 and the two variables above:

```sh
(cd tectonic/web && npm run build)
cd tectonic/web/example && npm install && npm run dev
```

## What it does not do

- Place a caret or a click inside formatted text: a field's place is its whole extent.
- SVG and Word export, tagged PDF, a document title from `RenderOptions`.
- Bibliographies, which print as their source, and `font_family` marks, which warn.
- Break a table across pages.
- Pass every TeX command in an equation. One outside `math.rs`'s list prints its equation as source and warns, since a writer's TeX could otherwise loop or read files.
