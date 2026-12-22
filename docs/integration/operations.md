---
title: "Running in Production"
description: "Run Quillmark in a long-lived service: bound each render yourself, size for it, and know what is safe to share across threads."
---

A render has no time or memory bound, so your service must bound it. [Quillmark App](../app/deploy.mdx#size-the-machine) already does: it renders in worker processes under a timeout and a memory ceiling. This page is for a service that renders in its own process.

## Bound every render

Quillmark limits the size of its input ([Markdown Specification §8](https://github.com/birdorbs/quillmark/blob/main/prose/references/markdown-spec.md#8-limits)) but not the work a render does: there is no deadline, cancellation or progress callback. Cost depends on the quill as much as the document. A plate is a Typst program, and Typst stops an infinite loop but not a long, expensive one.

- **Server.** For untrusted documents, render in a subprocess or worker pool under a wall-clock timeout and a memory cap, and kill a worker that passes either. A thread is no bound: one abandoned past its timeout keeps its core and memory until the render ends. Threads suit trusted input.
- **Memory cap.** For Python or Rust, `RLIMIT_AS`, a cgroup or the container limit caps a worker. Under Node, `@quillmark/wasm` reserves tens of gigabytes of address space it never touches, so an `RLIMIT_AS` or `ulimit -v` low enough to matter makes `init()` or the first render fail with `Cannot allocate Wasm memory for new instance`. Cap a Node worker with a cgroup or the container limit instead. A WASM render already stops at 2 GiB ([Failures](#failures)), and the module keeps its largest render's memory ([Memory over time](#memory-over-time)), so replace a worker that has grown past your budget.
- **Node.** A render blocks the event loop for its full length, even behind a promise: renders on one `Engine` run one after another, and the process answers nothing else meanwhile. Render in a [`worker_threads`](https://nodejs.org/api/worker_threads.html) Worker or a child process, one render per worker at a time, and call `worker.terminate()` to abort.
- **Input size.** The parse limits are a safety ceiling, not a sizing recommendation. On one x86_64 core, a 10 MiB document takes roughly 15–25 s and 2.5–3 GB natively through a plain quill, past what WASM allows a render. A plate that measures or queries per paragraph grows faster than its input. Cap untrusted documents at the size your slowest quill renders within your timeout, then measure it.
- **Browser.** A render blocks its thread for its full length, even behind a promise, so on the main thread it freezes the tab. Run the module in a Web Worker and call `worker.terminate()` to abort; that discards the module, so plan to load it again. Call `engine.load(quill)` early: the render build is about 10 MB gzipped, and the core build behind validation and editing is about 1 MB.

Time the `render` call yourself to find which quills are expensive.

## Sharing across threads

`Engine`, `Quill` and `Document` are safe to share across threads. One engine serves the whole pool, and one loaded `Quill` serves every request without copying. Open one `LiveSession` per editing session.

Python's `Engine.render` releases the GIL while it renders, so renders on separate threads run in parallel, and an asyncio loop that calls it through `asyncio.to_thread` keeps serving.

## Memory over time

Memory tracks concurrency and document size, not uptime. Under heavy concurrency, renders reuse less cached work, which costs time but never changes output.

WASM memory never shrinks: a module stays at the size of the largest render it has run until you discard it.

## Isolation

Quillmark makes no network requests, so a deployment needs no egress: a plate's `#import` resolves against the packages the quill ships in `packages/`, or fails. It has no ambient filesystem access either: a plate reads only files inside its quill.

## Untrusted input

A document is data. Its text reaches a plate escaped, never as Typst code, and it cannot name a file outside the quill.

A quill is code. A plate is a Typst program, and an acroform quill's `form.pdf` is parsed in full. Loading a quill from a directory skips symlinks and what `quill.exclude` leaves out, and refuses a quill over 2048 files, 32 MiB a file or 64 MiB in all. A `.quill` bundle is held to the same limits before it unpacks. Load a quill from someone you do not trust inside the same bounded worker as its renders.

SVG output keeps links live. A Markdown link in a document renders as plain text unless its target is an `http`, `https`, `mailto` or `tel` URL or has no scheme. A plate that links a field value itself (`#link(..)`) passes it through as written, so that plate must check it; Word output applies the scheme rule to every link. An inline SVG is part of your page's markup: show SVG from untrusted documents through `<img>`, or sanitize it first.

## Failures

A panic is a bug: report it. Nothing catches it, so it ends the CLI and the Python process and leaves the WASM module unusable.

Under WASM, a render may hold at most 2 GiB, or less where the browser gives the module less. Passing that, or running out of stack, traps the module. The call rejects with `runtime::backend_trapped`, and the module's state is undefined: every later render or session call in that process or Worker, from any `Engine`, rejects with the same trap without running. Replace the Worker or restart the process before rendering again. In a browser, `WorkerEngine` runs the module in a Worker of its own and starts another at the next call after a trap.

Every other failure returns an error or diagnostic, nearly always with a stable `code`. Route on the code, not its message ([the diagnostic shape](../reference/diagnostic-codes.md#the-diagnostic-shape)).
