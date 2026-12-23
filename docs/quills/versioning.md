---
title: "Quill Versioning"
description: "Version Quillmark quills by what a change costs a stored document: when to bump PATCH, MINOR or MAJOR, and how documents pin a quill version."
---

A quill's `version` in `Quill.yaml` is `MAJOR.MINOR.PATCH`, quoted. Bump it by how much a change disturbs the documents already written. Quillmark does not migrate documents between quill versions: rewrite them, or keep serving the old version.

## Choosing the bump

Bump on every change to a published quill, even a fix, by what the change costs a stored document:

| Bump | A stored document | Changes |
|---|---|---|
| **PATCH** | needs no change | Fixes, presentation changes, a new optional field, a new enum member, a `values:` reorder, a `shape` widened (`line` to `lines`, or a `richtext`'s `lines` to `blocks`), a number's `min` or `max` widened or dropped |
| **MINOR** | migrates mechanically | A field renamed or moved between groups, a type changed with a lossless mapping (`date` → `datetime`), an enum member renamed |
| **MAJOR** | migrates with loss of data or function | A field or enum member removed with no counterpart, a field's meaning changed, a `shape` narrowed or a number's `min` or `max` added or narrowed, unless every stored value already fits |

This is not standard semver. The compatibility boundary is `MAJOR.MINOR`: every patch in one series reads the documents an earlier patch stored, unchanged. The rule is the same below and above `1.0.0`, so `0.x` promises no less than `1.x`.

## How writers select a version

A document targets a version in the `$quill` line of its first block:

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

Pin documents with `@MAJOR.MINOR`, so every patch in that series reads them. The documents Quillmark builds, such as the example document and one built from the authoring form, pin this way. `my_quill@1` fails to parse, and there is no `@latest`.

In your own code, you choose the version: Quillmark renders with the quill you hand it, and one that does not match the `$quill` line is an error. Quillmark App and [`@quillmark/quiver`](https://github.com/birdorbs/quillmark-js/blob/main/packages/quiver/README.md) choose for you.

## Drafts

A version below `0.1.0` is a draft. `quillmark init` and `quillmark adopt` start a quill at `0.1.0`. Give a quill a draft version to keep it out of a deployed app while you write it beside released quills. `quillmark check` and `serve --watch` include drafts. `serve`, `build` and `pack` leave a `quills/` folder's drafts out unless given `--drafts`. A quill named on its own is served, built or packed whatever its version.
