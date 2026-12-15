# quillmark.dev

The documentation site, an [Astro Starlight](https://starlight.astro.build) build that `.github/workflows/docs.yml` deploys on each release. Pages are authored in [`docs/`](../docs/) in Starlight's own syntax: a `title` in the frontmatter, `:::note` asides, and `.mdx` where a page uses tabs. `scripts/sync.mjs` copies them into `src/content/docs/` before every build, and writes each relative link between pages as the site's path, so one link works on GitHub and on the site. The site carries task pages and the reference for a quill's own files; each package's API reference is its README, and the migration guides in `docs/migrations/` stay on GitHub. Pages only this site has, the home page and any page that mounts a component, live in [`pages/`](pages/) and are copied in as they are.

```sh
npm ci
npm run dev      # sync, then serve at :4321
npm run build    # sync, build into dist/, fail on a broken internal link, then flatten the MDX in llms-*.txt
```

After the site, `npm run gallery` builds [`gallery/`](../gallery/) into `dist/gallery/` with the quillmark release the script names, so quillmark.dev/gallery/ deploys with the docs.

`src/components/LiveQuill.svelte` mounts `@quillmark/svelte`'s editor and preview over a quill handed to it as files, from the published packages.
