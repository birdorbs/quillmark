---
title: "app.yaml and app.css reference"
description: "Every key of app.yaml and every property of app.css, the two optional files that name, configure and theme Quillmark App."
sidebar:
  label: "app.yaml & app.css"
---

Two optional files configure [Quillmark App](index.md). `app.yaml` names it and sets which quills it serves, and `app.css` themes it. Both sit beside `quills/`. Run there, `npx quillmark check` validates `app.yaml` and the theme it loads. It does not check an `app.css` with no `app.yaml` beside it, though `serve` and `build` still refuse a bad one.

## app.yaml

Every key is optional. An unknown key is refused, and so is a value of the wrong type.

```yaml
name: First Birdorbs Savings & Loan
description: The documents the bank sends.
quills: .
drafts: false
listen: { host: 127.0.0.1, port: 4175 }
allow_hosts: [documents.example.org]
web:
  enabled: true
  theme: app.css
  author_controls: false
  save: true
  links: { Handbook: https://example.org/handbook }
api:
  enabled: true
  mcp: false
  cors_origins: [https://intranet.example.org]
limits:
  workers: 2
```

### The app

| Key | Default | Sets |
|---|---|---|
| `name` | The directory's name | The app's name, in its header and the browser tab |
| `description` | None | The app's description |
| `quills` | The directory you run in | What is served: a directory holding `quills/`, a quill's own directory, or a `.quill` file. A relative path starts from the file's directory |
| `drafts` | `false` | Whether [drafts](../quills/versioning.md#drafts), versions below `0.1.0`, are served |

### Where it listens

`serve` reads these. A static build has no address of its own.

| Key | Default | Sets |
|---|---|---|
| `listen.host` | `127.0.0.1` | The address to bind. `--host` overrides it |
| `listen.port` | `4175` | The port. `--port` overrides the `PORT` variable, which overrides this |
| `allow_hosts` | None | The hostnames the app answers to besides localhost |

### The web page

| Key | Default | Sets |
|---|---|---|
| `web.enabled` | `true` | Whether the web page is served. `false` serves only the API |
| `web.theme` | `app.css` beside the file | The theme file |
| `web.links` | None | Links in the app's header, as labels mapped to `https://` addresses |
| `web.save` | `true` | Whether the app saves documents in the visitor's browser. Turn it off for a public demo or a shared computer |
| `web.author_controls` | `false` | Whether the app shows the author's controls, such as the document's source |

### The API

`serve` reads these.

| Key | Default | Sets |
|---|---|---|
| `api.enabled` | `true` | Whether the [HTTP API](api.md) is served |
| `api.mcp` | `false` | Whether `/api/mcp` answers [assistants](api.md#from-an-assistant), and validate answers [links](api.md#hand-a-document-to-a-person) |
| `api.cors_origins` | None | The origins whose browser pages may call the API |

### Limits

`serve` reads these.

| Key | Default | Sets |
|---|---|---|
| `limits.workers` | The CPU count less one, at most 4 | Render processes |
| `limits.queue` | 16 per worker | Requests that wait beyond the workers before a `503` |
| `limits.render_timeout_ms` | `30000` | How long one render may run before a `504` |
| `limits.document_bytes` | 1 MiB | The largest document |
| `limits.attachment_bytes` | 10 MiB | The largest attachment |
| `limits.request_bytes` | 25 MiB | The largest request |
| `limits.max_ppi` | `300` | The highest `ppi` a PNG render may ask |

[Deploy](deploy.mdx#size-the-machine) says how to choose the worker count.

### A file somewhere else

`--config <file>` names an `app.yaml` outside the working directory. Use it for a lone quill, since a file inside the quill's directory is packed with it.

## app.css

`app.css` sets the properties below on `:root`, optionally inside `@media`. Any other selector or property is refused, and so is anything that loads a file, such as `@import`, `@font-face` or `url()`.

```css
:root {
	--qm-accent: #14304f;
	--qm-radius: 4px;
	color-scheme: light dark;
}

@media (prefers-color-scheme: dark) {
	:root {
		--qm-accent: #e3b557;
	}
}
```

| Property | Sets |
|---|---|
| `--qm-bg` | The surface: a card of the editor, and the fields and panels that step off it |
| `--qm-fg` | The ink: text, labels and borders |
| `--qm-accent` | The one brand colour: the Download button, focus rings and the mark beside the active field |
| `--qm-danger` | Errors and the delete control |
| `--qm-review` | Proposed changes under review |
| `--qm-font` | The font family of the editor and its controls |
| `--qm-font-mono` | The monospace family |
| `--qm-font-size` | The base text size, which every other size derives from |
| `--qm-radius` | The corner radius of cards, with controls at half of it |
| `--qm-space` | The spacing base, which gaps and insets are multiples of |
| `--qm-tail` | The room left to scroll below the editor's last field |
| `color-scheme` | Whether the app offers light, dark or both |

A theme reaches the web page only. The fonts and colours of the rendered document belong to its quill.
