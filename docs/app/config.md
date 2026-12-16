---
title: "app.yaml and app.css Reference"
description: "Every key of app.yaml and every property of app.css, the two optional files that name, configure and theme Quillmark App."
sidebar:
  label: "app.yaml & app.css"
---

Two optional files configure [Quillmark App](index.md). `app.yaml` names it and sets what it serves, and `app.css` themes it. Both sit beside `quills/`, and `quillmark check` validates both.

## app.yaml

Every key is optional. An unknown key is refused, and so is a value of the wrong type.

```yaml
name: Office forms
description: The forms the office fills in.
quills: .
drafts: false
listen: { host: 127.0.0.1, port: 4175 }
allow_hosts: [forms.example.org]
web:
  enabled: true
  theme: app.css
  author_controls: false
  links: { Handbook: https://example.org/handbook }
api:
  enabled: true
  cors_origins: [https://intranet.example.org]
limits:
  workers: 2
```

### The app

| Key | Default | Sets |
|---|---|---|
| `name` | The directory's name | The site's name, in the page's head and the browser tab |
| `description` | None | The site's description |
| `quills` | The working directory | What is served: a directory holding `quills/`, a quill, or a `.quill` file. A relative path starts from the file's directory |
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
| `web.enabled` | `true` | Whether the web page is served. `false` leaves the API alone |
| `web.theme` | `app.css` beside the file | The theme file |
| `web.links` | None | Links in the page's head, as labels mapped to `https://` addresses |
| `web.author_controls` | `false` | Whether the page shows the author's controls, such as the document's source |

### The API

`serve` reads these.

| Key | Default | Sets |
|---|---|---|
| `api.enabled` | `true` | Whether the [REST API](api.md) is served |
| `api.cors_origins` | None | The origins whose browser pages may call the API |

### Limits

`serve` reads these. They bound what one request may ask and what the server spends at once.

| Key | Default | Sets |
|---|---|---|
| `limits.workers` | The CPU count less one, at most 4 | Render processes, 1 or more |
| `limits.queue` | 16 per worker | Requests that wait beyond the workers before a `503` |
| `limits.render_timeout_ms` | `30000` | How long one render may run before a `504` |
| `limits.document_bytes` | 1 MiB | The largest document |
| `limits.attachment_bytes` | 10 MiB | The largest attachment |
| `limits.request_bytes` | 25 MiB | The largest request |
| `limits.max_ppi` | `300` | The highest `ppi` a PNG render may ask |

[Deploy](deploy.mdx#size-the-machine) says how to choose the worker count.

### A file somewhere else

`--config <file>` names an `app.yaml` outside the working directory. A lone quill has no `quills/` folder to sit beside, and a file inside a quill's directory is packed with it, so keep its `app.yaml` outside and name it with `--config`.

## app.css

`app.css` holds rules on `:root`, optionally inside `@media`, that set the properties below. Anything else is refused with its line: another selector or property, an `@import`, an `@font-face` or a `url()`. A theme changes colours, type and spacing, and cannot break the page or load a file.

```css
:root {
	--qm-accent: #0b7285;
	--qm-radius: 4px;
	color-scheme: light dark;
}

@media (prefers-color-scheme: dark) {
	:root {
		--qm-accent: #66d9e8;
	}
}
```

| Property | Sets |
|---|---|
| `--qm-bg` | The surface: a card of the form, and the fields and panels that step off it |
| `--qm-fg` | The ink: text, labels and borders |
| `--qm-accent` | The one brand colour: the Download button, focus rings and the mark beside the active field |
| `--qm-danger` | Errors and the delete control |
| `--qm-review` | Proposed changes under review |
| `--qm-font` | The font family of the form and its controls |
| `--qm-font-mono` | The monospace family |
| `--qm-font-size` | The base text size, which every other size derives from |
| `--qm-radius` | The corner radius of cards, with controls at half of it |
| `--qm-space` | The spacing base, which gaps and insets are multiples of |
| `--qm-tail` | The room left to scroll below the form's last field |
| `color-scheme` | Whether the page offers light, dark or both |

The page uses the visitor's system fonts, since a theme loads no file. The rendered page is not themed: its fonts and colours belong to each quill.
