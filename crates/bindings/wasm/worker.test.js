/**
 * `WorkerEngine` against its own Worker half over a structured-clone port: Node
 * has no Web Worker, so what is under test is the protocol and what each side
 * holds. The `Engine` beside it is the reference: a worker session answers what a
 * live session answers.
 */
import { describe, it, expect, beforeAll, vi } from 'vitest'
import { Engine, WorkerEngine, init, isQuillmarkError } from '@quillmark-wasm/runtime'
import { serve } from '../../../pkg/runtime/worker-host.js'
import * as build from '../../../pkg/render/wasm.js'
import {
  SAMPLE_FORM_MARKDOWN,
  TEST_MARKDOWN,
  TEST_PLATE,
  initBuildSync,
  makeQuill,
  makeSampleFormQuill,
} from './test-helpers.js'

initBuildSync(build, 'render')

let Quill, Document
beforeAll(async () => {
  ;({ Quill, Document } = await init())
})

const QUILL_YAML = `quill:
  name: test_quill
  version: "1.0.0"
  backend: typst
  description: Test quill

typst:
  plate_file: plate.typ

schema:
  main:
    body:
    fields:
      title:
        type: text
      author:
        type: text
`
const PLATE = TEST_PLATE.replace('= #title', '= #qm.ink(qm.data, "title")')
const typstQuill = () => Quill.fromTree(makeQuill({ plate: PLATE, quillYaml: QUILL_YAML }))
const parse = (markdown = TEST_MARKDOWN) => Document.parse(markdown)
const bodied = (body) => parse(TEST_MARKDOWN.replace('This is a test document.', body))

/** A Worker running `serve` in this realm, its messages cloned and queued as a port's are. */
function workerOver(module = build) {
  const posted = []
  const inside = { onmessage: null, postMessage: (data) => deliver(() => worker, data) }
  const deliver = (to, data) => {
    const cloned = structuredClone(data)
    setTimeout(() => !worker.stopped && to().onmessage?.({ data: cloned }))
  }
  const worker = {
    posted,
    stopped: false,
    onmessage: null,
    onerror: null,
    postMessage(data) {
      posted.push(data.op)
      deliver(() => inside, data)
    },
    terminate() {
      this.stopped = true
    },
  }
  serve(inside, module)
  return worker
}

/** An engine and the Workers it has started, each over the build `make` answers. */
function engineOver(make = () => build) {
  const workers = []
  const engine = new WorkerEngine({
    worker: () => {
      workers.push(workerOver(make()))
      return workers.at(-1)
    },
  })
  return { engine, workers }
}

const codeOf = (promise) =>
  promise.then(
    () => undefined,
    (err) => (isQuillmarkError(err) ? err.diagnostics[0].code : err)
  )

describe('WorkerEngine', () => {
  it('answers what an Engine answers', async () => {
    const { engine } = engineOver()
    const local = new Engine()
    const quill = typstQuill()
    const doc = parse()

    const options = { format: 'svg', regions: true }
    expect(await engine.render(quill, doc, options)).toEqual(await local.render(quill, doc, options))
    expect(await engine.supportedFormats(quill)).toEqual(await local.supportedFormats(quill))
    expect(await engine.check(quill)).toEqual(await local.check(quill))
    expect(await engine.fontFaces(quill)).toEqual(await local.fontFaces(quill))
  })

  it("answers a live session's reads, at the open and after an update", async () => {
    const { engine } = engineOver()
    for (const [quill, doc, next] of [
      [typstQuill(), parse(), bodied('One.\n\nTwo **bold**.')],
      [
        Quill.fromTree(makeSampleFormQuill()),
        parse(SAMPLE_FORM_MARKDOWN),
        parse(SAMPLE_FORM_MARKDOWN.replace('Ada', 'Grace')),
      ],
    ]) {
      const session = await engine.open(quill, doc)
      const live = await new Engine().open(quill, doc)
      const agree = async () => {
        expect(session.pageCount).toBe(live.pageCount)
        expect(session.pageSize(0)).toEqual(live.pageSize(0))
        expect(session.warnings).toEqual(live.warnings)
        expect(session.regions()).toEqual(live.regions())
        expect(session.links()).toEqual(live.links())
        expect(session.widgets()).toEqual(live.widgets())
        expect(session.regions().length).toBeGreaterThan(0)
        for (const { field, rect } of live.regions()) {
          expect(session.fieldBoxes(field)).toEqual(live.fieldBoxes(field))
          const at = [0, (rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2, 4]
          expect(await session.fieldAt(...at)).toEqual(live.fieldAt(...at))
          expect(await session.positionAt(...at)).toEqual(live.positionAt(...at))
          expect(await session.locate(field, 1)).toEqual(live.locate(field, 1))
        }
        expect(await session.coverage()).toEqual(live.coverage())
        expect(await session.fit(0, 'Ada')).toEqual(live.fit(0, 'Ada'))
        expect(await session.render({ format: 'pdf' })).toHaveProperty('outputFormat', 'pdf')
      }
      await agree()
      expect(await session.update(next)).toEqual(live.update(next))
      await agree()
      expect(() => session.pageSize(99)).toThrow(/out of range/)
    }
  })

  it('sends a quill once, and reads both handles before its first await', async () => {
    const { engine, workers } = engineOver()
    const quill = typstQuill()
    const doc = parse()
    const first = engine.open(quill, doc)
    doc.free()
    await first
    await engine.open(quill, parse())
    expect(workers[0].posted.filter((op) => op === 'quill')).toHaveLength(1)
    const foreign = build.Document.fromStored(parse().toStored())
    expect(await codeOf(engine.render(quill, foreign))).toBe('runtime::not_a_document')
  })

  it('compiles once for the edits made while one compiles, and settles them alike', async () => {
    const { engine, workers } = engineOver()
    const quill = typstQuill()
    const session = await engine.open(quill, parse())
    const before = session.regions()

    const changes = ['a', 'b', 'c', 'd'].map((body) => session.update(bodied(body.repeat(9))))
    expect(session.regions()).toEqual(before)
    const [, second, third, fourth] = await Promise.all(changes)
    expect(second).toBe(fourth)
    expect(third).toBe(fourth)
    expect(workers[0].posted.filter((op) => op === 'update')).toHaveLength(2)

    const live = await new Engine().open(quill, bodied('ddddddddd'))
    expect(session.regions()).toEqual(live.regions())
  })

  it('renders the last update made before it, a held one included', async () => {
    const { engine } = engineOver()
    const quill = typstQuill()
    const session = await engine.open(quill, parse())
    void session.update(bodied('one'))
    void session.update(bodied('two'))
    const { artifacts } = await session.render({ format: 'svg' })
    const { artifacts: want } = await new Engine().render(quill, bodied('two'), { format: 'svg' })
    expect(artifacts).toEqual(want)
  })

  it('keeps the last good compile across a refused update', async () => {
    const { engine } = engineOver()
    const session = await engine.open(typstQuill(), parse())
    const before = session.regions()
    const refused = bodied('x')
    refused.unchecked.storeField('title', { not: 'text' })
    const err = await session.update(refused).catch((e) => e)
    expect(isQuillmarkError(err)).toBe(true)
    expect(session.regions()).toEqual(before)
    expect((await session.update(bodied('y'))).pageCount).toBe(1)
  })

  it('paints the Worker raster into the canvas it was handed', async () => {
    const raster = { width: 0, height: 0 }
    vi.stubGlobal('ImageData', class {
      constructor(data, width, height) {
        Object.assign(this, { data, width, height })
      }
    })
    vi.stubGlobal('CanvasRenderingContext2D', class {})
    class Ctx {
      canvas = raster
      putImageData() {}
    }
    vi.stubGlobal('OffscreenCanvasRenderingContext2D', Ctx)
    vi.stubGlobal('OffscreenCanvas', class {
      getContext = () => new Ctx()
      transferToImageBitmap = () => ({ width: raster.width, height: raster.height })
    })
    const structured = globalThis.structuredClone
    vi.stubGlobal('structuredClone', (data) => {
      const cloned = structured(data)
      if (cloned.value?.width) cloned.value.close = () => {}
      return cloned
    })
    try {
      const { engine } = engineOver()
      const session = await engine.open(typstQuill(), parse())
      const ctx = { canvas: { width: 1, height: 1 }, drawImage: vi.fn() }
      await session.paint(ctx, 0, 2)
      const { widthPt, heightPt } = session.pageSize(0)
      expect(Math.abs(ctx.canvas.width - widthPt * 2)).toBeLessThan(1)
      expect(Math.abs(ctx.canvas.height - heightPt * 2)).toBeLessThan(1)
      expect(ctx.drawImage).toHaveBeenCalledOnce()
      expect(await session.paint(ctx, 99, 2).catch((e) => e)).toBeInstanceOf(Error)
    } finally {
      vi.unstubAllGlobals()
    }
  })

  it('a trap ends the Worker and all it holds, and the next call starts another', async () => {
    let trapping = true
    class TrappingEngine extends build.Engine {
      render(...args) {
        if (trapping) throw new WebAssembly.RuntimeError('unreachable')
        return super.render(...args)
      }
    }
    // A build per Worker, as a realm has: the latch is the module's.
    const { engine, workers } = engineOver(() => ({ ...build, Engine: TrappingEngine }))
    const quill = typstQuill()
    const session = await engine.open(quill, parse())

    const trapped = engine.render(quill, parse())
    const waiting = session.update(parse())
    expect(await codeOf(trapped)).toBe('runtime::backend_trapped')
    expect(await codeOf(waiting)).toBe('runtime::backend_trapped')
    expect(await codeOf(session.locate('main.$body', 0))).toBe('runtime::backend_trapped')
    expect(workers[0].stopped).toBe(true)

    trapping = false
    expect((await engine.render(quill, parse())).artifacts.length).toBeGreaterThan(0)
    expect(workers).toHaveLength(2)
  })

  it('terminate rejects what is in flight, and the engine starts again', async () => {
    const { engine, workers } = engineOver()
    const quill = typstQuill()
    const session = await engine.open(quill, parse())
    const waiting = session.update(parse())
    engine.terminate()
    expect(await codeOf(waiting)).toBe('runtime::worker_terminated')
    expect(await codeOf(session.update(parse()))).toBe('runtime::worker_terminated')
    expect((await engine.open(quill, parse())).pageCount).toBe(1)
    expect(workers).toHaveLength(2)
  })

  it('a freed session refuses its calls, a held update among them', async () => {
    const { engine, workers } = engineOver()
    const session = await engine.open(typstQuill(), parse())
    const running = session.update(parse())
    const held = session.update(parse())
    session.free()
    session.free()
    expect(await codeOf(held)).toBe('runtime::session_freed')
    expect((await running).pageCount).toBe(1)
    expect(await codeOf(session.update(parse()))).toBe('runtime::session_freed')
    expect(workers[0].posted.filter((op) => op === 'free')).toHaveLength(1)
  })

  it('a Worker that does not start or does not load is refused, and tried again', async () => {
    const quill = typstQuill()
    expect(await codeOf(new WorkerEngine().load(quill))).toBe('runtime::worker_failed')

    const { engine, workers } = engineOver()
    const loading = engine.load(quill)
    workers[0].onerror({})
    expect(await codeOf(loading)).toBe('runtime::worker_failed')
    await engine.load(quill)
    expect(workers).toHaveLength(2)
  })

  it('runs a quill in the Worker of the backend it names, and each backend in its own', async () => {
    let started
    // The render build under another id: what is tested is which Worker a call reaches.
    const own = {
      ...build,
      default: async (options) => void (started = options),
      Quill: { fromTree: (tree) => build.Quill.fromTree(tree) },
    }
    const workers = []
    const worker = () => {
      workers.push(workerOver(own))
      return workers.at(-1)
    }
    const backend = { id: 'other', formats: ['pdf'], worker, wasm: 'https://host/other.wasm', assets: { tex: 'https://host/tex/' } }
    const builtIn = []
    const engine = new WorkerEngine({
      worker: () => {
        builtIn.push(workerOver())
        return builtIn.at(-1)
      },
      backends: [backend],
    })
    const other = Quill.fromTree(
      makeQuill({ plate: PLATE, quillYaml: QUILL_YAML.replace('backend: typst', 'backend: other').replace('typst:', 'other:') })
    )
    expect(await engine.supportedFormats(other)).toEqual(['pdf'])
    expect(workers).toHaveLength(0)

    await engine.load(other).catch(() => {})
    expect(workers[0].posted).toEqual(['start', 'load'])
    expect(builtIn).toHaveLength(0)

    const typst = await engine.render(typstQuill(), parse(), { format: 'pdf' })
    expect(typst.artifacts).toHaveLength(1)
    expect(builtIn).toHaveLength(1)
    expect(workers[0].posted).toEqual(['start', 'load'])

    engine.terminate()
    expect([workers[0].stopped, builtIn[0].stopped]).toEqual([true, true])
    expect(() => new WorkerEngine({ backends: [{ ...backend, id: 'typst' }] })).toThrow(/two backends/)
    expect(() => new WorkerEngine({ backends: [{ ...backend, load: worker }] })).toThrow(/unknown key/)
    expect(() => new WorkerEngine({ backends: [{ id: 'other' }] })).toThrow(/a backend is/)
  })

  it('refuses options it does not know, and a font no build reads', async () => {
    expect(() => new WorkerEngine({ backend: {} })).toThrow(/unknown key/)
    const engine = new WorkerEngine({
      fonts: [new Uint8Array([1, 2, 3, 4])],
      worker: () => workerOver(),
    })
    const quill = typstQuill()
    expect(await codeOf(engine.load(quill))).toBe('engine::font_unsupported')
    expect(await codeOf(engine.render(quill, parse()))).toBe('engine::font_unsupported')
  })

  it('reads render options as an Engine reads them, and refuses what no message carries', async () => {
    const { engine } = engineOver()
    const local = new Engine()
    const quill = typstQuill()
    const doc = parse()
    const answer = (render) =>
      render.then(
        (result) => result.outputFormat,
        (err) => (isQuillmarkError(err) ? err.diagnostics[0].message : err)
      )
    const session = await engine.open(quill, doc)
    const live = await local.open(quill, doc)
    try {
      for (const options of [
        () => Object.create(Object.assign(Object.create(null), { format: 'svg' })),
        () => Object.create({ format: 'svg' }),
        () => new (class { format = 'svg' })(),
        () => Object.defineProperty({}, 'today', { value: '2026-03-14' }),
        () => new Map([['format', 'svg']]),
      ]) {
        const expected = await answer(local.render(quill, doc, options()))
        expect(await answer(engine.render(quill, doc, options()))).toEqual(expected)
        expect(await answer(session.render(options()))).toEqual(
          await answer(Promise.resolve().then(() => live.render(options())))
        )
      }
      for (const render of [
        engine.render(quill, doc, { format: 'svg', title: () => 'Title' }),
        session.render({ format: 'svg', title: () => 'Title' }),
      ]) {
        const err = await render.catch((e) => e)
        expect(isQuillmarkError(err), String(err)).toBe(true)
      }
    } finally {
      live.free()
    }
  })
})
