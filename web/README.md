# quillmark.dev on Starlight

The documentation site as an [Astro Starlight](https://starlight.astro.build) build, standing beside the MkDocs build that still serves quillmark.dev. Pages stay authored in [`docs/`](../docs/); `scripts/sync.mjs` rewrites each from the MkDocs dialect into `src/content/docs/` before every build. The pages for the JavaScript packages are their READMEs, read from the npm packages this site installs, so each describes the release the embeds run; the table in `scripts/sync.mjs` names them, and a package upgrade that moves a file fails the sync until the table follows. Pages only this site has, the home page and any page that mounts a component, live in [`pages/`](pages/) and are copied in as they are.

```sh
npm ci
npm run dev      # sync, then serve at :4321
npm run build    # sync, build into dist/, and fail on a broken internal link
```

`src/components/LiveQuill.svelte` mounts `@quillmark/svelte`'s editor and preview over a quill handed to it as files, from the published packages.
