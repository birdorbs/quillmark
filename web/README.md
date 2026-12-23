# quillmark.dev

The documentation site, an [Astro Starlight](https://starlight.astro.build) build that `.github/workflows/docs.yml` deploys on each release. Pages are authored in [`docs/`](../docs/) in Starlight's own syntax: a `title` in the frontmatter, `:::note` asides, and `.mdx` where a page uses tabs. `scripts/sync.mjs` copies them into `src/content/docs/` before every build, and writes each relative link between pages as the site's path, so one link works on GitHub and on the site. The site serves people and agents deciding on Quillmark, building a quill, running the app or rendering from code, and carries the reference for a quill's own files. A package's API reference is its types or docstrings, the diagnostic codes are in [`prose/references/`](../prose/references/diagnostic-codes.md), and the migration guides in `docs/migrations/` stay on GitHub. Pages only this site has, the home page and any page that mounts a component, live in [`pages/`](pages/) and are copied in as they are.

```sh
npm ci
npm run converter   # build converter/pkg/, which the Typst to Word page imports; once, and after a change to the export
npm run dev      # sync, then serve at :4321
npm run build    # sync, build into dist/, fail on a broken internal link, then write llms.txt and its topic files
```

After the site, `npm run gallery` builds [`gallery/`](../gallery/) into `dist/gallery/` with the quillmark release the script names, so quillmark.dev/gallery/ deploys with the docs.

`scripts/llms.mjs` writes the agent entry points after the build: `llms.txt` lists every page with its description and size under its topic, each topic's pages are one `llms-<topic>.txt` under 60k characters, and `llms-full.txt` holds them all. A new page goes into a topic there, or the build fails.

`src/components/LiveQuill.svelte` mounts `@quillmark/svelte`'s editor and preview over a quill handed to it as files, from the published packages.

`/typst-to-word/` converts Typst to Word in the browser. [`converter/`](converter/) is the site's own Rust package: a Typst `World` over the files the page holds, around `quillmark-docx`'s export, compiled to WASM by `converter/build.sh`, which needs the `wasm32-unknown-unknown` target, the `wasm-bindgen-cli` that `Cargo.lock` names, and Node, which brotli-compresses the WASM. GitHub Pages compresses with gzip at best, so `converter/wasm.ts` fetches the compressed file and inflates it as it streams, with the browser's own brotli decoder or `brotli-dec-wasm` where it has none. `converter/worker.ts` runs it off the page's thread, fetches each `@preview` package a document imports from Typst Universe, and fetches a font file from this site the first time a conversion asks for one of its faces. The converter holds no font bytes: its font book is built from `converter/fonts.json`, a catalog of every face of the library [`fonts/library.json`](fonts/library.json) pins, which `scripts/fonts.mjs` lays into `public/fonts/library/` with the catalog, reading each face with the converter's own WASM. A family is added there with its sources and `node scripts/fonts.mjs --pin`; an alias lists a family again under another name, as Arial under TeX Gyre Heros, its metric-compatible clone, which `quillmark-docx` writes as Arial. It deploys with the site, so the page runs the `quillmark-docx` the release carries.
