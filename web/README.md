# quillmark.dev

The documentation site, an [Astro Starlight](https://starlight.astro.build) build that `.github/workflows/docs.yml` deploys on each release. Pages are authored in [`docs/`](../docs/); `scripts/sync.mjs` rewrites each into `src/content/docs/` before every build. The site carries task pages and the reference for a quill's own files; each package's API reference is its README, and the migration guides in `docs/migrations/` stay on GitHub. Pages only this site has, the home page and any page that mounts a component, live in [`pages/`](pages/) and are copied in as they are.

```sh
npm ci
npm run dev      # sync, then serve at :4321
npm run build    # sync, build into dist/, and fail on a broken internal link
```

`src/components/LiveQuill.svelte` mounts `@quillmark/svelte`'s editor and preview over a quill handed to it as files, from the published packages.
