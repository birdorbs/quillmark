---
title: "Running in Production"
description: "Run Quillmark in a long-lived service: bound each render, keep a server or a page responsive, and know what is safe to share and whom to trust."
---

A render has no time or memory limit of its own, so your service must set one. [Quillmark App](../app/deploy.mdx#size-the-machine) already does: it renders in worker processes under a timeout and a memory ceiling. This page is for a service that renders in its own process.

## Bound every render

A plate is a program, so a render's cost depends on the quill as much as on the document.

- **On a server**, render untrusted documents in a separate process, under a wall-clock timeout and a memory cap, and kill a process that passes either. A thread cannot be stopped: it keeps its core and memory until the render ends.
- **Under Node**, a render blocks the event loop until it ends, even behind a promise. Render in a [worker thread](https://nodejs.org/api/worker_threads.html) or a child process. Cap its memory with a cgroup or the container's limit: `ulimit -v` stops the package from loading.
- **In a browser**, use `WorkerEngine` in place of `Engine`, from engine 0.154. It renders in a Web Worker, so the page stays responsive, and `engine.terminate()` stops a render that takes too long. Call `engine.load(quill)` early: the renderer is a download of about 12 MB.
- **Cap the input** at the size your slowest quill renders within your timeout. Quillmark App's default cap, 1 MiB a document, is a start. A 10 MiB document can take 25 seconds and 3 GB, which is past what WebAssembly allows.

## Share across threads

One `Engine` and one loaded `Quill` serve a whole process, from any thread. Python releases the GIL during a render, so threads render in parallel, and `asyncio.to_thread(engine.render, …)` keeps an event loop serving.

The WebAssembly module keeps the memory of its largest render until its worker or process ends, so replace a worker that has grown past your budget.

## Trust and isolation

Quillmark makes no network requests, and a plate reads only files inside its quill.

- **A document is data.** Its text never runs as code, and it cannot name a file on your machine.
- **A quill is code.** Load and render a quill from someone you do not trust inside the same bounded process.
- **SVG output is part of your page.** Show SVG from an untrusted document through `<img>`, or sanitize it. A plate that passes a field to `#link` must check the address itself.

## Failures

A refusal is an error with [diagnostics](index.mdx#errors). Two failures cost more:

- **Python.** A crash inside the engine ends the process. It is a bug: [report it](https://github.com/birdorbs/quillmark/issues).
- **JavaScript.** A render that runs out of memory, at 2 GiB or less, rejects with `runtime::backend_trapped`, and so does every later render in that process or worker. Restart it. `WorkerEngine` restarts its own.
