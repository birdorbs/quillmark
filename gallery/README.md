# gallery

The public gallery at [quillmark.dev/gallery/](https://quillmark.dev/gallery/): everyday quills as the app `quillmark build` writes, a static site that renders in the visitor's browser, with no server and no API behind it. The docs site's build gates it with `quillmark check` and builds it into `web/dist/gallery/` with the quillmark release `web/package.json` pins, so it deploys with the docs.

`invoice` is a copy of `crates/fixtures/resources/quills/invoice`, `status_report` of the fixture of that name with a description for readers, and `letter` is the starter letter `quillmark init` lays. The app opens on the first quill by name, so `invoice` leads. Try it locally from `web/`: `npm run gallery`, then serve `dist/` and open `/gallery/`.
