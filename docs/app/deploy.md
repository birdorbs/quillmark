---
title: "Deploy Quillmark App"
description: "Deploy Quillmark App: run quillmark serve on a Node host for the web page and the API, or quillmark build for a static site, with sizing, hostnames and access control."
sidebar:
  label: "Deploy"
---

Quillmark App deploys two ways. A host that runs Node runs `serve` and gets the web page and the [API](api.md). A host that only serves files takes the static site `build` writes, which is the web page alone.

| | `quillmark serve` | `quillmark build` |
|---|---|---|
| Host | Runs Node 22 or later and gives it a port | Serves files: GitHub Pages, Netlify, Vercel, a bucket |
| Web page | Yes | Yes |
| API | Yes | No |
| Renders | In the visitor's browser for the page, on the server for the API | In the visitor's browser |
| Server memory | About 1.5 GiB per render worker | None |

Run the gate before either: `npx quillmark check` fails on a quill that does not render and on an `app.yaml` or `app.css` the app would refuse.

## serve on a Node host

```sh
npx quillmark serve --host 0.0.0.0
```

`serve` binds `127.0.0.1` by default, this machine alone, so a deploy names the address. The port is `--port`, else the `PORT` variable a platform sets, else `listen.port` in `app.yaml`, else `4175`.

It answers only the hostnames it is told, so list the names the app is reached by:

```yaml
# app.yaml
allow_hosts: [forms.example.org]
```

A project that wants every deploy on one release pins it with `npm install --save-dev quillmark` and runs `npm ci` before `npx quillmark serve`.

### Who can reach it

**There is no authentication and no rate limit.** Anyone who reaches the address can open every quill served and call the API. Put the app behind a reverse proxy or on a private network that decides who gets in and how often one caller may ask.

The proxy also sets the headers that depend on where the app sits: `Content-Security-Policy` and `Strict-Transport-Security`. Behind one, `/api/link` builds its links from `X-Forwarded-Host` and `X-Forwarded-Proto`.

### Size the machine

The web page renders in each visitor's browser, so visitors cost the server only the download, about 12 MB on a first visit. The API renders on the server, in worker processes:

- Each worker holds about 170 MB at rest, and one render can grow it to 4 GiB.
- A worker past 1.5 GiB after a job is replaced, and so is one that passes the render timeout, so a document that exhausts the engine costs that worker and not the server.
- Requests beyond the workers wait in a queue, and a full queue answers `503`.

Give the container roughly 1.5 GiB per worker plus the main process, and set the count to what it has:

```yaml
# app.yaml
limits:
  workers: 2
  render_timeout_ms: 30000
```

`GET /healthz` reports whether the workers are ready, for a platform's health check. [Running in Production](../integration/operations.md) explains why a render needs these bounds.

### Without the page, or without the API

`web.enabled: false` serves the API alone, and `api.enabled: false` the page alone.

## build for a static host

```sh
npx quillmark check && npx quillmark build
```

`build` writes the app into `dist/`: the page, the packed quills and the theme. Any file host serves it, at a root or a subpath, with no base path to configure. Rendering happens in the visitor's browser, so there is no server to size and no API.

A static host owes the site four things: `assets/*` served immutable, `quiver/quiver.json` never cached at the edge, a `404` for a missing path, and https. The [quillmark README](https://github.com/birdorbs/quillmark-js/tree/main/packages/cli#shipping-it) has the reasons and the config for Vercel, Netlify and GitHub Pages.

The [gallery](https://quillmark.dev/gallery/) is a `build` deployed with this site.
