/**
 * The Document API over the canonical flow:
 * `Quill.fromTree(tree)` → `Document.parse(markdown)` →
 * `engine.render(quill, doc, opts)`, against the Typst backend build.
 */

import { describe, it, expect } from 'vitest'
import {
  Engine,
  Quill,
  Document,
  importMarkdown,
  exportMarkdown,
  normalize,
  invert,
  diff,
  diffRange,
  inheritedMarks,
  mapPos,
  repair,
  isInline,
  isLines,
  isPlain,
  parseDocPath,
  formatDocPath,
  formatDiagnostic,
} from '@quillmark-wasm'
import * as renderBuild from '@quillmark-wasm'
import { TRANSIENT_ANCHOR_PREFIX } from '@quillmark-wasm/runtime'
import {
  makeQuill,
  makeCard,
  caughtFrom,
  expectEditCode,
  initBuildSync,
  TEST_PLATE,
  TEST_MARKDOWN,
} from './test-helpers.js'

initBuildSync(renderBuild, 'render')

/** Read a field value from a card's payloadItems list by key. */
const field = (card, key) =>
  card.payloadItems.find((i) => i.type === 'field' && i.key === key)?.value

/** True when a field key is absent from a card's payloadItems. */
const hasField = (card, key) =>
  card.payloadItems.some((i) => i.type === 'field' && i.key === key)

describe('Document.parse', () => {
  it('reads quillRef, payload fields, body content, cards and warnings', () => {
    const doc = Document.parse(TEST_MARKDOWN)

    expect(doc.quillRef).toBe('test_quill')
    expect(doc.documentCard.title.text).toBe('Test Document')
    expect(field(doc.documentCard, 'author')).toBe('Test Author')
    for (const key of ['quill', '$quill', '$body', '$cards']) {
      expect(hasField(doc.documentCard, key)).toBe(false)
    }
    expect(doc.documentCard.body.text).toContain('Hello World')
    expect(exportMarkdown(doc.documentCard.body)).toContain('Hello World')
    expect(doc.cards).toEqual([])
    expect(doc.warnings).toEqual([])
  })
})

// The DTO's content rules are core's (`core/src/document/dto.rs`).
describe('Document JSON DTO: toStored / fromStored', () => {
  it('toStored emits a plain JSON string under the newest schema version', () => {
    const dto = Document.parse(TEST_MARKDOWN).toStored()
    expect(typeof dto).toBe('string')
    expect(JSON.parse(dto).schema).toBe(Document.currentStorageVersion())
    const carded = Document.parse(`${TEST_MARKDOWN}\n\n# note ::\n`).toStored()
    expect(JSON.parse(carded).schema).toBe(Document.currentStorageVersion())
  })

  it('round-trips a mutated document with cards back to an equal handle', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    doc._uncheckedStoreField('title', 'New Title')
    doc._uncheckedInsertCard(makeCard('note', { author: 'Alice' }, 'Hello'))

    const restored = Document.fromStored(doc.toStored())

    expect(restored.equals(doc)).toBe(true)
    expect(restored.documentCard.title.text).toBe('New Title')
    expect(restored.cards[0].kind).toBe('note')
    expect(exportMarkdown(restored.cards[0].body)).toBe('Hello')
  })

  it('storageVersionOf reads the schema tag off any payload, or undefined', () => {
    // A future version reads back as-is, though fromStored rejects it.
    const future = '{"schema":"quillmark/document@9.0.0","main":{}}'
    expect(() => Document.fromStored(future)).toThrow()
    expect(Document.storageVersionOf(future)).toBe('quillmark/document@9.0.0')

    expect(Document.storageVersionOf('{"foo":"bar"}')).toBeUndefined()
    expect(Document.storageVersionOf(TEST_MARKDOWN)).toBeUndefined()
  })
})

describe('Quill.fromTree + engine.render', () => {
  // A value conform cannot rest warns on `doc.warnings` and renders, and a
  // render's warnings are its own: an image under Typst declines there. Each
  // warning's `args` is declared `Record<string, unknown>`, so it must read as
  // one on the far side.
  it('a load warning and a render warning carry their args as plain objects', () => {
    const NOTES_QUILL_YAML = `quill:
  name: notes
  version: "1.0.0"
  backend: typst
  description: A quill holding a list of richtext notes

schema:
  document:
    body:
    fields:
      notes:
        type: array
        items:
          type: richtext
          shape: blocks
`
    const NOTES_PLATE = `#import "@local/quillmark-helper:0.2.0" as qm

#qm.data.at("$body")`

    const engine = new Engine()
    const quill = Quill.fromTree(
      makeQuill({ name: 'notes', plate: NOTES_PLATE, quillYaml: NOTES_QUILL_YAML }),
    )
    const doc = quill.parse(
      '~~~yaml\n$quill: notes\nnotes: [42]\n~~~\n\nAlpha ![a](images/a.png)\n',
    )

    const loaded = doc.warnings.find((d) => d.code === 'conform::field_decode')
    expect(loaded).toBeDefined()
    expect(loaded.args).not.toBeInstanceOf(Map)
    expect(loaded.args.field).toBe('notes')

    const result = engine.render(quill, doc, { format: 'svg' })
    expect(result.artifacts.length).toBeGreaterThan(0)
    expect(result.warnings.map((d) => d.code)).not.toContain('conform::field_decode')
    const missing = result.warnings.find((d) => d.code === 'image::missing')
    expect(missing).toBeDefined()
    expect(missing.args).not.toBeInstanceOf(Map)
    expect(missing.args.key).toBe('images/a.png')
  })
})

describe('Document editor surface: storeField / removeField', () => {
  it('storeField writes a field and removeField returns it, undefined when absent', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    doc._uncheckedStoreField('title', 'Updated')
    const { title } = doc.documentCard
    expect(title.text).toBe('Updated')
    expect(doc.removeField('title')).toEqual(title)
    expect(doc.documentCard.title).toBeUndefined()
    expect(doc.removeField('title')).toBeUndefined()
  })
})

describe('Document editor surface: addresses', () => {
  it('an address is a plain object, and every own key of it counts', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    const write = (addr) => () => doc._uncheckedStoreField(addr, 'x')
    expect(write(new Map([['card', 0]]))).toThrow('addr must be a plain object, not a `Map`')
    expect(write(Object.create({ card: 0 }))).toThrow('addr must be a plain object')
    expect(write(Object.defineProperty({}, 'crad', { value: 0 }))).toThrow('unknown key `crad`')
    expect(write(Object.create(Object.assign(Object.create(null), { crad: 0 })))).toThrow('unknown key `crad`')
    expect(doc.documentCard.title.text).toBe('Test Document')
  })

  it('a value whose read throws is refused, and the document stays readable and writable', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    const revoked = Proxy.revocable({}, {})
    revoked.revoke()
    const getter = { get a() { throw new Error('getter threw') } }
    for (const bad of [revoked.proxy, getter]) {
      for (const verb of [
        () => doc._uncheckedStoreField('title', bad),
        () => doc._uncheckedStoreField('title', { deep: [bad] }),
        () => doc._uncheckedInsertCard(makeCard('note', { x: bad })),
        () => doc.storeExt({}, bad),
        () => doc.replace({}, bad),
        () => doc.apply({}, { steps: [bad] }),
        () => doc.applyBlocks({}, [bad]),
      ]) {
        expect(verb).toThrow(/throws: .*(revoked|getter threw)/)
      }
    }
    expect(() => doc.read({ get card() { throw new Error('getter threw') } })).toThrow(/throws: getter threw/)
    doc._uncheckedStoreField('title', 'y')
    expect(doc.documentCard.title.text).toBe('y')
  })

  it('a number JSON cannot hold is refused, where it would read back as null', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    for (const n of [NaN, Infinity, -Infinity]) {
      expectEditCode(() => doc._uncheckedStoreField('title', { n: [n] }), 'runtime::not_finite')
      expectEditCode(() => doc._uncheckedInsertCard(makeCard('note', { n })), 'runtime::not_finite')
    }
    expect(doc.documentCard.title.text).toBe('Test Document')
    expect(doc.cards).toEqual([])
  })
})

describe('Document editor surface: setQuillRef / replace / revise', () => {
  it('setQuillRef changes the quillRef and refuses an invalid one', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    doc.setQuillRef('new_quill')
    expect(doc.quillRef).toBe('new_quill')
    expectEditCode(
      () => doc.setQuillRef('INVALID QUILL REF WITH SPACES'),
      'parse::invalid_quill_reference',
    )
  })

  it('replace({}, content) lands a content and carries the anchors it omits', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    doc.replace({}, importMarkdown('hello world').content)
    doc.apply({}, { steps: [{ anchor: { id: 'c1', start: 6, end: 11 } }] })
    const { warnings } = doc.replace({}, importMarkdown('hello brave **world**').content)
    expect(exportMarkdown(doc.documentCard.body)).toBe('hello brave **world**')
    expect(doc.documentCard.body.anchors).toEqual([{ id: 'c1', start: 12, end: 17 }])
    expect(warnings).toEqual([])
  })

  // Island `props` and unknown `attrs` are opaque host payload, and
  // every consumer of them (key canonicalization, the hash key, the JS→JSON
  // conversion, the tree's own drop) recurses one frame per level. On wasm32 the
  // stack is 1 MB and an overflow is a trap that takes the module down rather than
  // an error the host can catch, so an over-deep value must throw and leave the
  // module serving. `replace` is the reachable door: the value arrives from JS and
  // one loop builds it.
  it('replace rejects a deeply nested props instead of trapping the module', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    let deep = []
    for (let i = 0; i < 5000; i++) deep = [deep]
    const rt = importMarkdown('body').content
    rt.islands = [{ id: 'i1', type: 'image', props: deep }]
    // Matched on the message: a slot/shape complaint would pass a bare toThrow
    // while the depth door stayed open.
    expect(() => doc.replace({}, rt)).toThrow(/nests deeper/)
    doc.replace({}, importMarkdown('after').content)
    expect(doc.documentCard.body.text).toBe('after')
  })

  // Every door taking opaque host JSON carries the guard, not just `replace`:
  // a payload item's `value` crosses on the same `serde_wasm_bindgen` recursion.
  it('insertCard rejects a deeply nested payload item value instead of trapping the module', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    let deep = []
    for (let i = 0; i < 5000; i++) deep = [deep]
    const card = makeCard('note', { ok: 1 }, 'Hello')
    card.payloadItems[0].value = deep
    expect(() => doc._uncheckedInsertCard(card)).toThrow(/nests deeper/)
    doc._uncheckedInsertCard(makeCard('note', { ok: 2 }, 'Hello'))
    expect(doc.cardCount).toBe(1)
  })
})

describe('Document comment anchors: anchorContexts / reattach / droppedAnchors', () => {
  const MD = '~~~yaml\n$quill: q\n~~~\n\nThe committee met on Monday to plan.\n\n# note ::\n\nA note.\n'
  const anchoredDoc = () => {
    const doc = Document.parse(MD)
    doc.apply({}, { steps: [{ anchor: { id: 'm1', start: 14, end: 27 } }] })
    return doc
  }

  it('anchorContexts reads each anchor as a selector at its path', () => {
    const doc = anchoredDoc()
    const context = { id: 'm1', path: 'document.body', quote: 'met on Monday', prefix: 'The committee ', suffix: ' to plan.' }
    expect(doc.anchorContexts()).toEqual([context])
    expect(doc.anchorContext('m1')).toEqual(context)
    expect(doc.anchorContext('nope')).toBeUndefined()
  })

  it('a transient anchor rides the wire and no stored row, annotated read or hash', () => {
    const doc = anchoredDoc()
    const [stored, hash, base] = [doc.toStored(), doc.hash(), doc.hashAt({})]
    const id = `${TRANSIENT_ANCHOR_PREFIX}s1`
    const placed = doc.apply({}, { steps: [{ anchor: { id, start: 4, end: 13 } }] }, { base })
    expect(placed.hash).toBe(base)
    expect(doc.documentCard.body.anchors.map((a) => a.id)).toEqual([id, 'm1'])
    expect(doc.clone().anchorContext(id).quote).toBe('committee')
    expect([doc.toStored(), doc.hash()]).toEqual([stored, hash])
    for (const read of [doc.toMarkdown(undefined, { annotated: true }), doc.toMarkdown({}, { annotated: true })]) {
      expect(read.anchors.map((a) => a.id)).toEqual(['m1'])
    }
  })

  it('reattach places a dropped anchor where its quote and context are found once', () => {
    const doc = anchoredDoc()
    const before = doc.anchorContexts()
    const { applied } = doc.revise({}, 'Minutes.\n\nThe committee met on Monday to plan.')
    expect(doc.anchorContexts().map((c) => c.id)).toEqual(['m1'])

    const reopened = Document.parse(doc.toMarkdown())
    const { reattached, orphaned } = reopened.reattach(before)
    expect(orphaned).toEqual([])
    expect(reattached).toEqual([{ ...before[0], prefix: 'Minutes.\nThe committee ' }])
    expect(reopened.anchorContexts()).toEqual(doc.anchorContexts())

    const strict = Document.parse(doc.toMarkdown())
    expect(strict.reattach(before, { 'document.body': applied }).orphaned).toEqual(before)
    expect(() => strict.reattach(before, { 'document.body': { ops: [] } })).toThrow(/reattach/)
  })
})

describe('Card ids', () => {
  const MD = '~~~yaml\n$quill: q\n~~~\n\n# note ::\n\nA note about the orchard rows.\n'

  it('a composable card carries its $id through markdown and placement', () => {
    const doc = Document.parse(MD)
    const id = doc.cards[0].id
    expect(id).toMatch(/^c[a-z2-9]{5}$/)
    expect(doc.documentCard.id).toBeUndefined()
    expect(doc.toMarkdown()).toContain(`# note ::\n\n~~~yaml\n$id: ${id}\n~~~\n`)
    expect(Document.parse(doc.toMarkdown()).cards[0].id).toBe(id)

    doc._uncheckedInsertCard(makeCard('note', {}, 'Placed.'))
    expect(doc.cards[1].id).toMatch(/^c[a-z2-9]{5}$/)
    expect(doc.cards[1].id).not.toBe(id)
    doc._uncheckedInsertCard({ ...makeCard('note'), id: 'chosen' })
    expect(doc.cards[2].id).toBe('chosen')
    expectEditCode(() => doc._uncheckedInsertCard({ ...makeCard('note'), id }), 'edit::duplicate_card_id')
    expectEditCode(() => doc._uncheckedInsertCard({ ...makeCard('note'), id: '-x' }), 'edit::invalid_card_id')
  })

  it('a selector names its card, and reattach follows the card wherever it moved', () => {
    const doc = Document.parse(MD)
    doc.apply({ card: doc.cards[0].id }, { steps: [{ anchor: { id: 'n1', start: 17, end: 29 } }] })
    const [selector] = doc.anchorContexts()
    expect(selector).toMatchObject({ path: 'cards.note[0].body', cardId: doc.cards[0].id, quote: 'orchard rows' })
    expect(doc.toMarkdown(undefined, { annotated: true }).anchors[0].cardId).toBe(doc.cards[0].id)

    const reopened = Document.parse(doc.toMarkdown())
    reopened._uncheckedInsertCard(makeCard('note', {}, 'An earlier note.'), 0)
    const { reattached, orphaned } = reopened.reattach([selector])
    expect(orphaned).toEqual([])
    expect(reattached[0].path).toBe('cards.note[1].body')
    expect(reopened.reattach([{ ...selector, id: 'n2', cardId: 'nobody' }]).orphaned.length).toBe(1)
  })
})

describe('Content model: importMarkdown / exportMarkdown', () => {
  it('importMarkdown ∘ exportMarkdown round-trips a body', () => {
    const { content: rt, warnings } = importMarkdown('A **bold** line.')
    expect(typeof rt).toBe('object')
    expect(rt.text).toBe('A bold line.')
    expect(exportMarkdown(rt)).toBe('A **bold** line.')
    expect(warnings).toEqual([])
  })

  it('offsets cross in UTF-16 code units', () => {
    const doc = Document.parse('~~~yaml\n$quill: test_quill\n~~~\n\n😀 **bold**\n')
    const { text, marks } = doc.read({})
    expect(marks).toEqual([{ start: 3, end: 7, type: 'strong' }])
    expect(text.slice(3, 7)).toBe('bold')

    const { applied } = doc.apply({}, { steps: [{ splice: { at: 2, delete: '', insert: '!' } }] })
    expect(doc.read({}).text).toBe('😀! bold')
    expect(applied.steps[0].splice.at).toBe(2)
    expectEditCode(() => doc.apply({}, { steps: [{ splice: { at: 1, delete: '', insert: 'x' } }] }), 'edit::content_apply')
    expect(() => doc.replace({}, { text: '😀', blocks: [{ id: 'b0', kind: 'para' }], marks: [{ start: 1, end: 2, type: 'strong' }] })).toThrow(/inside a character/)
  })

  it('a title counts in UTF-16 as a text does', () => {
    const doc = Document.parse('# 😀 **bold**\n\n~~~yaml\n$quill: test_quill\n~~~\n')
    const at = { field: 'title' }
    const marks = [{ start: 3, end: 7, type: 'strong' }]
    expect(doc.documentCard.title.marks).toEqual(marks)
    expect(doc.read(at).marks).toEqual(marks)
    const { applied } = doc.apply(at, { steps: [{ splice: { at: 2, delete: '', insert: '!' } }] })
    expect(applied.steps[0].splice.at).toBe(2)
    expect(doc.documentCard.title.text).toBe('😀! bold')
    expect(doc.documentCard.title.marks).toEqual([{ start: 4, end: 8, type: 'strong' }])
    const { title } = doc.documentCard
    expect(doc.removeField(at)).toEqual(title)
  })

  it('a step holding a key it does not define is refused and writes nothing', () => {
    const doc = Document.parse('~~~yaml\n$quill: test_quill\n~~~\n\nhello world\n')
    const held = doc.read({})
    expect(() => doc.apply({}, { steps: [{ splice: { at: 0, delet: 'hello', insert: 'hi' } }] })).toThrow(/delet/)
    expect(() => doc.apply({}, { steps: [{ mark: { start: 0, end: 5, type: 'strong', add: true, qoute: 'hello' } }] })).toThrow(/qoute/)
    expect(doc.read({})).toEqual(held)
  })
})

describe('importMarkdown under a shape', () => {
  it('reads block syntax as text where the shape holds no block, and a newline as a space on one line', () => {
    const lines = importMarkdown('1. 123 OG/CC\n- *123* MXG/CC', 'lines').content
    expect(isLines(lines)).toBe(true)
    expect(exportMarkdown(importMarkdown('A long\nsubject', 'line').content)).toBe('A long subject')
    expect(isLines(importMarkdown('- item', 'blocks').content)).toBe(false)
    expect(() => importMarkdown('one', 'paragraph')).toThrow(/unknown shape/)
  })
})

describe('Content predicates: isInline / isLines / isPlain', () => {
  it('judge the single-line and plain constraints on a Content, throwing on a non-content', () => {
    expect(isInline(importMarkdown('One **bold** line.').content)).toBe(true)
    expect(isInline(importMarkdown('One.\n\nTwo.').content)).toBe(false)
    expect(isInline(importMarkdown('- item').content)).toBe(false)
    expect(isLines(importMarkdown('One **bold**\nline.\n\nTwo.').content)).toBe(true)
    expect(isLines(importMarkdown('- item').content)).toBe(false)
    expect(isPlain(importMarkdown('One.\n\nTwo.').content)).toBe(true)
    expect(isPlain(importMarkdown('One **bold** line.').content)).toBe(false)
    expect(() => isInline('One.')).toThrow()
    expect(() => isPlain({ not: 'a content' })).toThrow()
  })
})

describe('Document-model path: parseDocPath / formatDocPath', () => {
  // Every emitted shape routes on tagged segments, not on a regex.
  const cases = [
    ['document.title', [{ seg: 'document' }, { seg: 'title' }]],
    ['document.author', [{ seg: 'document' }, { seg: 'field', name: 'author' }]],
    [
      'document.recipients[0].name',
      [
        { seg: 'document' },
        { seg: 'field', name: 'recipients' },
        { seg: 'index', index: 0 },
        { seg: 'field', name: 'name' },
      ],
    ],
    ['document.body', [{ seg: 'document' }, { seg: 'body' }]],
    ['document.bibliography', [{ seg: 'document' }, { seg: 'bibliography' }]],
    ['cards[3]', [{ seg: 'card', kind: null, index: 3 }]],
    [
      'cards.indorsement[0].signature_block',
      [
        { seg: 'card', kind: 'indorsement', index: 0 },
        { seg: 'field', name: 'signature_block' },
      ],
    ],
    [
      'cards.skills[2].body',
      [{ seg: 'card', kind: 'skills', index: 2 }, { seg: 'body' }],
    ],
  ]

  it('parseDocPath and formatDocPath round-trip every emitted shape', () => {
    for (const [rendered, segs] of cases) {
      expect(parseDocPath(rendered)).toEqual(segs)
      expect(formatDocPath(segs)).toBe(rendered)
    }
  })
})

describe('formatDiagnostic', () => {
  it('formats a plain diagnostic object and refuses an unknown severity', () => {
    const text = formatDiagnostic({
      severity: 'error',
      code: 'validation::coercion_failed',
      message: 'bad date',
    })
    expect(text).toContain('bad date')
    expect(text).toContain('validation::coercion_failed')
    expect(() => formatDiagnostic({ severity: 'fatal', message: 'bad ladder' })).toThrow()
  })
})

describe('Document-model path: pathFor / cardPath', () => {
  const MD = `~~~yaml
$quill: test_quill
~~~

Main body.

# note ::

~~~yaml
from: x
~~~

Kinded card.
`

  it('mints every address the Addr surface can name', () => {
    const doc = Document.parse(MD)
    const rows = [
      // An absent field is the body, an absent card the document card; a bare
      // string is the `{ field }` shorthand the Addr verbs take.
      [doc.pathFor(), 'document.body'],
      [doc.pathFor({}), 'document.body'],
      [doc.pathFor('intro'), 'document.intro'],
      [doc.pathFor({ field: 'intro' }), 'document.intro'],
      // A card root is kind-qualified off the live card's kind.
      [doc.pathFor({ card: 0 }), 'cards.note[0].body'],
      [doc.pathFor({ card: 0, field: 'from' }), 'cards.note[0].from'],
      [doc.cardPath(0), 'cards.note[0]'],
    ]
    for (const [minted, expected] of rows) {
      expect(minted).toBe(expected)
      // A minted path parses back.
      expect(() => parseDocPath(minted)).not.toThrow()
    }
  })
})

// The write primitive and its pure helpers: `apply` runs a change all or
// none, its receipt's `inverse` undoes it, and `diff` answers without a
// document.
describe('Document apply: the write primitive', () => {
  const blankDoc = () => Document.parse('~~~yaml\n$quill: commit_test\n~~~\n\nBody.')

  it('a receipt carries the normalized change, the inverse that undoes it, and the next base', () => {
    const doc = blankDoc()
    const before = doc.read({})
    const base = doc.hash({})
    const receipt = doc.apply({}, { steps: [{ splice: { at: 0, delete: 'Body', insert: 'Text' } }] }, { base })
    expect(receipt.hash).toBe(doc.hash({}))
    expect(receipt.applied.steps).toHaveLength(1)
    const stale = expectEditCode(() => doc.apply({}, { steps: [] }, { base }), 'edit::stale_base')
    expect(stale.diagnostics[0].args).toEqual({ current: receipt.hash })
    expect(() => doc.apply({}, { steps: [] }, { baseMarkdown: 'Body.' })).toThrow(/unknown key `baseMarkdown`/)

    const after = doc.read({})
    const undone = doc.apply({}, receipt.inverse, { base: receipt.hash })
    expect(doc.read({})).toEqual(before)
    doc.apply({}, undone.inverse, { base: undone.hash })
    expect(doc.read({})).toEqual(after)
    doc.replace({}, before)

    // The change as written, its new block under a placeholder, inverts too.
    const written = { steps: [{ splice: { at: 4, delete: '', insert: '\n', blocks: [{ id: '?0', kind: 'para' }] } }] }
    doc.apply({}, written)
    expect(doc.read({}).blocks).toHaveLength(2)
    doc.apply({}, invert(written, before))
    expect(doc.read({})).toEqual(before)
  })

  it('diff answers without a document', () => {
    const before = importMarkdown('hello world').content
    const change = diff(before, importMarkdown('hello brave world').content)
    const doc = blankDoc()
    doc.replace({}, before)
    doc.apply({}, change)
    expect(doc.read({}).text).toBe('hello brave world')
  })

  it('the structural edits write on the document in UTF-16 offsets and answer receipts', () => {
    const doc = blankDoc()
    doc.replace({}, importMarkdown('😀 ab\n\n- one\n- two').content)
    const base = doc.hash({})
    const split = doc.splitBlock({}, 4, { base })
    expect(split.applied.steps[0].splice.at).toBe(4)
    expect(Object.keys(split.minted)).toEqual(['?0'])
    expect(split.minted['?0']).toMatch(/^b[a-z][a-z2-7]{5}$/)
    expect(doc.read({}).text).toBe('😀 a\nb\none\ntwo')
    expectEditCode(() => doc.splitBlock({}, 1 + 2, { base, id: 'mine' }), 'edit::stale_base')
    doc.splitBlock({}, 1 + 2, { base: split.hash, id: 'mine' })
    expect(doc.read({}).text).toBe('😀 \na\nb\none\ntwo')
    doc.joinBlocks({}, 'mine')
    doc.joinBlocks({}, split.minted['?0'])
    let c = doc.read({})
    expect(c.text).toBe('😀 ab\none\ntwo')

    const [, first, second] = c.blocks.map((b) => b.id)
    doc.indent({}, second)
    expect(doc.read({}).blocks[2].path).toHaveLength(4)
    doc.outdent({}, second)
    expect(doc.read({}).blocks[2].path).toHaveLength(2)
    const wrapped = doc.wrap({}, c.blocks[0].id, c.blocks[0].id, { kind: 'quote' })
    c = doc.read({})
    expect(c.blocks[0].path).toEqual([wrapped.minted['?0']])
    expect(c.containers.find((k) => k.id === wrapped.minted['?0']).kind).toBe('quote')
    expectEditCode(() => doc.indent({}, first), 'edit::content_apply')
    expect(() => doc.wrap({}, first, first, { kind: 'quote' }, { actor: 'ann' })).toThrow(/unknown key `actor`/)

    doc.deleteRange({}, 0, 6)
    c = doc.read({})
    expect(c.text).toBe('one\ntwo')
    expect(c.blocks[0].path).toHaveLength(2)
    expect(doc.blockAt({}, 5)).toEqual({ id: c.blocks[1].id, index: 1, path: c.blocks[1].path })

    doc.replace({}, importMarkdown('**bold** x').content)
    expect(inheritedMarks(doc.read({}), 4)).toEqual([{ type: 'strong' }])

    const insert = { steps: [{ splice: { at: 0, delete: '', insert: '😀' } }] }
    expect(mapPos(insert, 0)).toMatchObject({ pos: 2, deleted: false })
    expect(mapPos(insert, 0, 'before').pos).toBe(0)
    expect(() => mapPos(insert, 0, 'sideways')).toThrow(/assoc/)
  })

  it('diffRange lowers a range an editor knows as one exact splice', () => {
    const before = importMarkdown('😀 Paragraph one\n\ntwo').content
    const after = { ...before, text: '😀 Paraxgraph one\ntwo' }
    const { steps } = diffRange(before, after, { from: 7, to: 7 })
    expect(steps).toHaveLength(1)
    expect(steps[0].splice).toMatchObject({ at: 7, delete: '', insert: 'x' })
    expect(diff(before, after).steps[0].splice.delete).toBe('Paragraph')
    expect(() => diffRange(before, after, { from: 7 })).toThrow(/range.to/)
  })

  it('repair reads a merged state as a valid value, offsets in UTF-16', () => {
    const valid = importMarkdown('😀 **ab**').content
    expect(repair(valid)).toEqual({ content: valid, repairs: [], change: { steps: [] } })

    const merged = {
      text: '😀 ab\nc',
      blocks: [
        { id: 'b0', kind: 'para', path: ['gone'] },
        { id: 'b1', kind: 'para' },
      ],
      marks: [{ start: 3, end: 5, type: 'strong' }],
      anchors: [{ id: 'a', start: 4, end: 4, range: true }],
    }
    const { content, repairs } = repair(merged)
    expect(content.blocks[0].path).toBeUndefined()
    expect(content.marks).toEqual([{ start: 3, end: 5, type: 'strong' }])
    expect(content.anchors).toBeUndefined()
    expect(repairs).toEqual([
      { repair: 'missing_container', block: 'b0', container: 'gone' },
      { repair: 'collapsed_anchor', id: 'a' },
    ])
    expect(() => repair({ text: 1 })).toThrow(/repair/)
  })

  it('replace takes what normalize answers, and both refuse what is not valid', () => {
    const doc = blankDoc()
    const content = {
      text: 'a bold',
      blocks: [{ id: 'b0', kind: 'para' }],
      marks: [{ start: 2, end: 6, type: 'strong' }, { start: 3, end: 6, type: 'strong' }],
    }
    expect(normalize(content)).toEqual({ ...content, marks: [{ start: 2, end: 6, type: 'strong' }] })
    expect(() => doc.replace({}, content)).toThrow(/not in canonical form/)
    doc.replace({}, normalize(content))
    expect(doc.read({}).marks).toEqual(normalize(content).marks)
    expect(exportMarkdown(doc.read({}))).toBe('a\n**bold**')
  })
})

describe('Document editor surface: card mutations', () => {
  const MD_WITH_CARDS = `~~~yaml
$quill: test_quill
~~~

Body.

# note ::

~~~yaml
foo: bar
~~~

Card one.

# summary ::

Card two.
`

  it('removeCard → insertCard round-trips a card with fields (read shape == write shape)', () => {
    const doc = Document.parse(MD_WITH_CARDS)
    const removed = doc.removeCard(0)
    expect(doc.cards.map((c) => c.kind)).toEqual(['summary'])
    expect(field(removed, 'foo')).toBe('bar')
    expect(doc.removeCard(5)).toBeUndefined()

    doc._uncheckedInsertCard(removed)
    const repushed = doc.cards[1]
    expect(repushed.kind).toBe('note')
    expect(field(repushed, 'foo')).toBe('bar')
  })

  it('a card or item carrying an unknown key is a loud error, not a silent drop', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    expect(() => doc._uncheckedInsertCard({ kind: 'note', stray: 1 })).toThrow(/stray/)
    const item = { type: 'field', key: 'x', value: 'Example', stray: true }
    expect(() => doc._uncheckedInsertCard({ kind: 'note', payloadItems: [item] })).toThrow(/stray/)
    expect(doc.cardCount).toBe(0)
  })

  it('a card the wire refuses carries the code its addressed mutator mints', () => {
    // Two doors onto one violation: what storeField / setQuillRef throw for a
    // name and a reference is what a card built from a wire throws.
    const doc = Document.parse(TEST_MARKDOWN)
    const withField = (key, value) => ({
      kind: 'note',
      payloadItems: [{ type: 'field', key, value }],
    })

    expectEditCode(() => doc._uncheckedInsertCard({ kind: 'BadKind' }), 'edit::invalid_kind_name')
    expectEditCode(() => doc._uncheckedInsertCard(withField('bad-name', 1)), 'edit::invalid_field_name')
    expectEditCode(
      () => doc._uncheckedInsertCard({ kind: 'note', quill: '@nope' }),
      'parse::invalid_quill_reference',
    )
  })
})

describe('Document.equals / clone', () => {
  it('compares by value across a clone, an emit round-trip and a mutation', () => {
    const a = Document.parse(TEST_MARKDOWN)
    expect(a.equals(Document.parse(TEST_MARKDOWN))).toBe(true)
    expect(a.equals(Document.parse(a.toMarkdown()))).toBe(true)

    const clone = a.clone()
    expect(a.equals(clone)).toBe(true)
    clone._uncheckedStoreField('title', 'Changed')
    expect(a.equals(clone)).toBe(false)
    expect(a.documentCard.title.text).toBe('Test Document')
  })
})

describe('Document editor surface: storeField / removeField / replace / revise (card)', () => {
  it('the annotated toMarkdown spells each anchor at its start and lists it at its path', () => {
    const doc = Document.parse('~~~yaml\n$quill: q\n~~~\n\nMain **body**.\n\n# note ::\n\nA note.\n')
    doc.apply({}, { steps: [{ anchor: { id: 'b', start: 5, end: 9 } }] })
    doc.apply({ card: doc.cards[0].id }, { steps: [{ anchor: { id: 'n', start: 2, end: 2 } }] })
    const read = doc.toMarkdown(undefined, { annotated: true })
    expect(read.markdown).toContain('Main <qm-anchor ref="b"></qm-anchor>**body**.')
    expect(read.markdown).toContain('A <qm-anchor ref="n"></qm-anchor>note.')
    expect(read.anchors).toEqual([
      { id: 'b', path: 'document.body', line: 'Main body.' },
      { id: 'n', path: 'cards.note[0].body', cardId: doc.cards[0].id, line: 'A note.' },
    ])

    expect(Document.parse(read.markdown).equals(Document.parse(doc.toMarkdown()))).toBe(true)
    const body = doc.read({})
    expect(exportMarkdown(body, { annotated: true })).toEqual({
      markdown: doc.toMarkdown({}, { annotated: true }).markdown,
      anchors: [{ id: 'b', line: 'Main body.' }],
    })
    expect(exportMarkdown(body)).toBe('Main **body**.')
  })
})

describe('Document editor surface: $ext', () => {
  it('card-level ext verbs target the card at index and take a card address only', () => {
    const doc = Document.parse(TEST_MARKDOWN)
    doc._uncheckedInsertCard({ kind: 'note', body: 'x' })
    doc.storeExt({ card: 0 }, { agent: { note: 'y' } })
    expect(doc.cards[0].ext.agent.note).toBe('y')
    expect(doc.getExt({ card: 0 }).agent.note).toBe('y')
    expect(doc.removeExt({ card: 0 }).agent.note).toBe('y')
    expect(doc.cards[0].ext == null).toBe(true)
    expect(() => doc.getExt({ field: 'title' })).toThrow()
    expectEditCode(() => doc.storeExt({ card: 5 }, {}), 'edit::index_out_of_range')
    expectEditCode(() => doc.removeExt({ card: 5 }), 'edit::index_out_of_range')
    expectEditCode(() => doc.getExt({ card: 5 }), 'edit::index_out_of_range')
  })
})

describe('quill.metadata', () => {
  const META_QUILL_YAML = `quill:
  name: meta_test_quill
  version: "0.2.1"
  backend: typst
  description: Metadata test
  license: Apache-2.0 OR MIT
  homepage: https://example.com/quills

typst:
  plate_file: plate.typ

schema:
  document:
    body:
    description: The document card schema
    fields:
      title:
        type: text
        description: The title

  indorsement:
    label: Endorsement
    title: { description: Who endorses, example: "The *next* office", max: 40 }
    body:
    description: Indorsement
    fields:
      signature_block:
        type: text
`

  it('exposes identity on metadata and schemas on dedicated getters', () => {
    const quill = Quill.fromTree(
      makeQuill({ name: 'meta_test_quill', plate: TEST_PLATE, quillYaml: META_QUILL_YAML }),
    )

    // metadata mirrors the `quill:` section of Quill.yaml: identity only, and
    // its key order is the one both bindings share.
    const meta = quill.metadata
    expect(Object.keys(meta)).toEqual([
      'name',
      'version',
      'backend',
      'author',
      'description',
      'license',
      'homepage',
    ])
    expect(meta.name).toBe('meta_test_quill')
    expect(meta.version).toBe('0.2.1')
    expect(meta.backend).toBe('typst')
    expect(meta.author).toBe('Unknown')
    expect(meta.description).toBe('Metadata test')
    expect(meta.license).toBe('Apache-2.0 OR MIT')
    expect(meta.homepage).toBe('https://example.com/quills')

    // An undeclared license or homepage is absent, not null.
    expect(Object.keys(Quill.fromTree(makeQuill()).metadata)).toEqual([
      'name',
      'version',
      'backend',
      'author',
      'description',
    ])

    // Plain objects, not Maps: they survive a JSON round-trip whole.
    const schema = JSON.parse(JSON.stringify(quill.schema))
    expect(schema.document.description).toBe('The document card schema')
    expect(schema.document.fields.title).toBeDefined()
    expect(Object.keys(schema)).toEqual(['document', 'indorsement'])
    expect(schema.indorsement.fields.signature_block).toBeDefined()
    expect(schema.indorsement.label).toBe('Endorsement')
    expect(schema.indorsement.title).toEqual({
      description: 'Who endorses',
      example: 'The *next* office',
      max: 40,
    })
    expect(schema.document).not.toHaveProperty('label')
    expect(schema.document).not.toHaveProperty('title')
  })

  it('surfaces the load\'s advisory diagnostics on quill.warnings', () => {
    const clean = Quill.fromTree(
      makeQuill({ name: 'meta_test_quill', plate: TEST_PLATE, quillYaml: META_QUILL_YAML }),
    )
    expect(clean.warnings).toEqual([])

    const WARNING_QUILL_YAML = `quill:
  name: warn_quill
  version: "1.0.0"
  backend: typst
  description: Carries one advisory

typst:
  plate_file: plate.typ

schema:
  document:
    body:
    fields:
      address:
        type: object
        properties:
          city:
            type: text
      title:
        type: text
`
    const quill = Quill.fromTree(
      makeQuill({ name: 'warn_quill', plate: TEST_PLATE, quillYaml: WARNING_QUILL_YAML }),
    )

    expect(quill.warnings.map((d) => d.code)).toEqual(['quill::field_after_object'])
    expect(formatDiagnostic(quill.warnings[0])).toContain('(quill::field_after_object)')
  })
})

// Which documents produce which diagnostics is core's, pinned in
// `crates/quillmark/tests/validate_test.rs`. Here: the result crosses as a
// plain JS array, and a diagnostic keeps its `code` / `path` / `hint`.
describe('quill.validate', () => {
  const QUILL_YAML = `quill:
  name: validate_smoke_test
  version: "1.0.0"
  backend: typst
  description: Smoke test for validate

schema:
  document:
    body:
    fields:
      title:
        type: text
      count:
        type: integer

  note:
    fields:
      prose:
        type: text
`

  const buildQuill = () => {
    return Quill.fromTree(makeQuill({ name: 'validate_smoke_test', quillYaml: QUILL_YAML }))
  }

  it('forwards a type_mismatch with canonical code, path, and hint as plain JSON', () => {
    const quill = buildQuill()
    const md = `# Hello

~~~yaml
$quill: validate_smoke_test
count: "not-a-number"
~~~
`
    const diags = JSON.parse(JSON.stringify(quill.validate(Document.parse(md))))
    const mismatch = diags.find((d) => d.code === 'validation::type_mismatch')
    expect(mismatch.path).toBe('document.count')
    expect(typeof mismatch.hint).toBe('string')
  })
})

// The authoring document and the authored/default/blank ladder are core's
// (`core/src/quill/authoring.rs`, `core/src/quill/resolved.rs`). Here: the
// schema DTO's shape and the authoring form crossing.
describe('value schema model', () => {
  const SCHEMA_QUILL_YAML = `quill:
  name: schema_test
  version: "1.0.0"
  backend: typst
  description: value coverage

typst:
  plate_file: plate.typ

schema:
  document:
    body:
    fields:
      title:
        type: text
        description: Document title (no default)
      subtitle:
        type: text
        default: "Untitled subtitle"
        description: Document subtitle (defaulted, shippable)
`

  const buildQuill = () =>
    Quill.fromTree(makeQuill({ name: 'schema_test', quillYaml: SCHEMA_QUILL_YAML }))

  it('a document crosses the authoring form and back', () => {
    const quill = buildQuill()
    const doc = quill.fromAuthoring({ fields: { title: 'Hello', subtitle: null }, body: 'Some *prose*.' })
    expect(doc.quillRef).toBe('schema_test@1.0')
    expect(quill.toAuthoring(doc)).toEqual({ fields: { title: 'Hello' }, body: 'Some *prose*.' })

    const caught = caughtFrom(() =>
      quill.fromAuthoring({ fields: [], cards: [{}] })
    )
    expect(caught?.diagnostics?.map((d) => [d.code, d.path, d.args?.pointer])).toEqual([
      ['authoring::invalid_shape', undefined, '/fields'],
      ['authoring::invalid_shape', undefined, '/cards/0/kind'],
    ])
  })
})
