~~~
$quill: office_notice
$kind: main
title: The Printer Is Not Broken
author: Dwight Space
date: 2026-01-12
version: 1.0
tags:
  - printer
  - warning
description: >
  A notice with fields and a body,
  and no cards after the first.
~~~

# The Printer Is Not Broken

The printer is **resting**. Please stop asking it questions.

## How to print

A job goes in as a `~~~` block of fields and a Markdown body, and comes out as paper.

### What the fields hold

- **Strings**: `title: "The Printer"`
- **Numbers**: `version: 1.0`
- **Arrays**: `tags: [printer, warning]`
- **Objects**: `author: {name: "Dwight", email: "dwight@birdorbs.example"}`
- **Multi-line strings**: `>` or `|`

## If it jams

1. The **tray** is opened
2. The **paper** is removed, *gently*
3. The **printer** is thanked

```rust
use quillmark_core::document::Document;

let doc = Document::parse(markdown_content)?.document;
let title = doc.main().payload().get("title");
```

---

*Posted above the printer, at eye level.*
