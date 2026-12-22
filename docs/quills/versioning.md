---
title: "Quill Versioning"
description: "Version Quillmark quills by what a change costs a stored document: when to bump PATCH, MINOR or MAJOR, and how documents pin a quill version."
---

A quill's version says what a change costs a document already stored against it.

## The `version` field

Each quill declares its version in `Quill.yaml` as `MAJOR.MINOR.PATCH`. It is required, and a missing or invalid value fails the load.

```yaml
quill:
  name: my_quill
  backend: typst
  description: A professional document format
  version: "1.2.0"
```

:::caution[Write three segments, quoted]
A two-segment `1.2` fails to load: write `1.2.0`. An unquoted `1.10` is YAML's number `1.1`, never a version.
:::

## Choosing the bump

Bump on every change to a published quill, even a fix, by what the change costs a stored document:

| Bump | A stored document | Changes |
|---|---|---|
| **PATCH** | needs no change | Fixes, presentation changes, a new optional field, a new enum member, a `values:` reorder, a field's `shape` widened: `line` to `lines`, or a `richtext`'s `lines` to `blocks` |
| **MINOR** | migrates mechanically | A field renamed, a type changed with a lossless mapping (`date` → `datetime`), an enum member renamed |
| **MAJOR** | migrates with loss of data or function | A field or enum member removed with no counterpart, a field's meaning changed |

This is not standard semver. The compatibility boundary is `MAJOR.MINOR`: every patch in one series reads the documents an earlier patch stored, unchanged. The rule is the same below and above `1.0.0`, so `0.x` promises no less than `1.x`.

Reordering a field's `values:` is PATCH: a field's blank is `""` rather than `values[0]`, so no document's rendered output changes. It still moves picker order, the schemas' `enum` lists, and acroform dropdown order.

Adding or narrowing a number's `min` or `max` is MAJOR unless every stored value already fits, since a value outside them does not render. Widening or dropping one is PATCH.

Narrowing a field's `shape` is MAJOR unless every stored value already fits the narrower one: a `richtext` holding what its shape does not stops validating, and a `text` holding a second line renders it as a space.

## How writers select a version

A writer's document targets a version in the `$quill` line of its root block:

```markdown
~~~
$quill: my_quill@1.2
$kind: main
title: Quarterly Report
~~~
```

| Selector | Meaning |
|---|---|
| `my_quill` | Any version |
| `my_quill@1.2` | Any 1.2.x |
| `my_quill@1.2.0` | Exact version |

Pin documents with `@MAJOR.MINOR`, so every patch in that series reads them; the seeded, empty and example documents, and a document built from the authoring form, pin this way.

A selector is digits only. `my_quill@1` fails to parse: a major spans MINOR bumps, each of which needs stored documents rewritten, so it selects no compatible series. There is no `@latest`: the bare name matches any version.

## Compatibility checks

A selector is a pin, not a resolver: Quillmark renders with the quill it is handed and never picks among versions. At render time, and in `dry_run`, it rejects a quill whose name differs from the `$quill` line (`quill::name_mismatch`) or whose version falls outside the selector (`quill::version_mismatch`). Fix either by rendering with the quill the document targets, or by correcting the `$quill` line.

The host picks which matching quill to hand Quillmark; in Rust, `quillmark_core::version::VersionSelector::matches` tests a candidate's version against the selector.

## Drafts

A version below `0.1.0` is a draft. `quillmark init` and `quillmark adopt` start a quill at `0.1.0`; give one a draft version to keep it out of a deployed app while it is written beside released quills. `quillmark check` and `serve --watch` include drafts. `serve`, `build` and `pack` leave a `quills/` folder's drafts out unless given `--drafts`, which `serve` and `build` also take as `drafts: true` in [`app.yaml`](../app/config.md); each names the drafts it left out, and refuses a folder of drafts alone. A quill named on its own is served, built or packed whatever its version.
