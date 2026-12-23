# LaTeX backend prototype

A Quillmark backend that typesets a LaTeX plate with [Tectonic](https://tectonic-typesetting.github.io), natively and in a browser. It is a workspace of its own: Quillmark's build, tests and packages neither contain nor depend on it. It reaches Quillmark through `Engine::register_backend`, and `@quillmark/wasm` through `WorkerEngine`'s `backends`.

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

`tectonic/web` is the backend as an npm package, unpublished. It exports `latex`, which an app hands to `@quillmark/wasm`'s `WorkerEngine`; every other call is the one a Typst quill takes:

```js
import { WorkerEngine, init } from '@quillmark/wasm'
import { latex } from 'quillmark-latex'

const { Quill, Document } = await init()
const engine = new WorkerEngine({ backends: [latex({ tectonic: '/tectonic.wasm', bundle: '/bundle/' })] })
const session = await engine.open(Quill.fromTree(files), Document.parse(markdown))
```

- The page holds the core build alone. A quill whose `backend` is `latex` compiles in a Worker of its own, which starts at the first call that needs it, and Typst's build is not loaded for it.
- The app serves Tectonic's module and the bundle, one file per TeX file, and passes their addresses. TeX files are fetched as a document first reads them. From another origin they need CORS headers.
- The backend's build links the core it was built with, so its version is to match `@quillmark/wasm`'s exactly. Nothing checks this yet.
- `Engine`, which runs on the page or in Node, takes no backend. The Worker needs a browser: it compiles by streaming and fetches synchronously.
- `engine.terminate()` is what stops a plate that never finishes.

`tectonic/web/example` is an editor over it, built with Vite. With `wasm-bindgen-cli` 0.2.130 and the two variables above:

```sh
../scripts/build-wasm.sh --ci
(cd tectonic/web && npm run build)
cd tectonic/web/example && npm install && npm run dev
```

## What it does not do

- Place fields on the page: no regions, so no click-to-edit, caret or coverage.
- SVG and Word export, tagged PDF, a document title from `RenderOptions`.
- Bibliographies, which print as their source, and `font_family` marks, which warn.
- Break a table across pages.
- Pass every TeX command in an equation. One outside `math.rs`'s list prints its equation as source and warns, since a writer's TeX could otherwise loop or read files.
