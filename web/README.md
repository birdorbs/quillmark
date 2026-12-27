# quillmark.dev

The documentation site, an [Astro Starlight](https://starlight.astro.build) build that `.github/workflows/docs.yml` deploys on each release.

## Edit a page

Most pages are in [`docs/`](../docs/), in Starlight's own syntax: a `title` in the frontmatter, `:::note` asides, and `.mdx` where a page uses tabs. Pages only this site has, the home page and any page that mounts a component, are in [`pages/`](pages/).

Do not edit `src/content/docs/`: `scripts/sync.mjs` rewrites it from both directories before every build. In a page from `docs/`, link to another page by its relative path, which `sync.mjs` rewrites as the site's path, so one link works on GitHub and on the site. A page in `pages/` is copied as it is, so it links by the site's path.

A new page goes into a topic in `scripts/llms.mjs`, or the build fails.

The site serves people and agents deciding on Quillmark, building a quill, running the app or rendering from code, and carries the reference for a quill's own files. A package's API reference is its types or docstrings, the diagnostic codes are in [`prose/references/`](../prose/references/diagnostic-codes.md), and the migration guides in `docs/migrations/` stay on GitHub.

## Run it

With Node 24 or later:

```sh
npm ci
npm run converter   # build converter/pkg/, which the Typst to Word page imports; once, and after a change to the export
npm run dev      # sync, then serve at :4321
npm run check:demos # open every demo document over the installed packages, fail on an error or a warning
npm run build    # sync, build into dist/, fail on a broken internal link, then write llms.txt and its topic files
```

`npm run converter` needs the `wasm32-unknown-unknown` target and the `wasm-bindgen-cli` version that `Cargo.lock` names.

## Agent entry points

`scripts/llms.mjs` writes these after the build: `llms.txt` lists every page with its description and size under its topic, each topic's pages are one `llms-<topic>.txt` under 60k characters, and `llms-full.txt` holds them all.

## The live editor

`src/components/LiveQuill.svelte` mounts `@quillmark/svelte`'s editor and preview over a quill handed to it as files, from the published packages.

## The Typst to Word converter

`/typst-to-word/` converts Typst to Word in the browser. It deploys with the site, so the page runs the `quillmark-docx` the release carries.

- **The module.** [`converter/`](converter/) is the site's own Rust package: a Typst `World` over the files the page holds, around `quillmark-docx`'s export, compiled to WASM by `converter/build.sh`, which brotli-compresses it with Node. GitHub Pages compresses with gzip at best, so `converter/wasm.ts` fetches the compressed file and inflates it as it streams, with the browser's own brotli decoder or `brotli-dec-wasm` where it has none.
- **The worker.** `converter/worker.ts` runs the module off the page's thread, fetches each `@preview` package a document imports from Typst Universe, and fetches a font file from this site the first time a conversion asks for one of its faces.
- **The fonts.** The converter holds no font bytes: its font book is built from `converter/fonts.json`, a catalog of every face of the library [`fonts/library.json`](fonts/library.json) pins. `scripts/fonts.mjs` lays the library into `public/fonts/library/` and writes the catalog, reading each face with the converter's own WASM.

To add a font family, add it to `fonts/library.json` with its sources and run `node scripts/fonts.mjs --pin`. An alias lists a family again under another name, as Arial under TeX Gyre Heros, its metric-compatible clone, which `quillmark-docx` writes as Arial.
