/**
 * The Typst-less `@quillmark/wasm/core` bundle: a `Quill` loads, validates,
 * seeds, and exposes schema/authoring/metadata with no engine and no render
 * surface. The render suites cover the superset.
 */
import { describe, it, expect } from 'vitest'
import * as core from '@quillmark-wasm/core'
import { Quill, Document } from '@quillmark-wasm/core'
import { caughtFrom, initBuildSync } from './test-helpers.js'

initBuildSync(core, 'core')

const enc = new TextEncoder()
const dec = new TextDecoder()

// Card field accessor (mirrors the payloadItems shape used across the suite).
const field = (card, key) =>
  card.payloadItems.find((i) => i.type === 'field' && i.key === key)?.value

// A minimal quill with one schema field: no plate/font needed; core never
// renders, it only reads config.
function makeCoreQuill() {
  const yaml = `quill:
  name: core_test
  version: "1.0.0"
  backend: typst
  description: Core build smoke test
schema:
  document:
    body:
    fields:
      title:
        type: text
        description: Document title
`
  return new Map([['Quill.yaml', enc.encode(yaml)]])
}

describe('@quillmark/wasm/core surface', () => {
  it('loads a quill with no engine and carries no render API', () => {
    // The engine and session live only in the render build.
    expect(core.Engine).toBeUndefined()
    expect(core.LiveSession).toBeUndefined()
    const quill = Quill.fromTree(makeCoreQuill())
    expect(quill.backendId).toBe('typst')
    expect(quill.metadata.name).toBe('core_test')
  })

  it('a quill round-trips through its .quill bundle, and other bytes are refused by code', () => {
    const quill = Quill.fromTree(makeCoreQuill())
    const bundle = quill.toBundle()
    expect(bundle).toBeInstanceOf(Uint8Array)
    expect([...Quill.fromBundle(bundle).toTree()]).toEqual([...quill.toTree()])

    const caught = caughtFrom(() =>
      Quill.fromBundle(enc.encode('not a zip'))
    )
    expect(caught?.diagnostics?.[0]?.code).toBe('quill::bundle_invalid')
  })

  it('a walk skips what fromTree drops: the reserved set and quill.exclude', () => {
    const yaml = dec
      .decode(makeCoreQuill().get('Quill.yaml'))
      .replace('quill:\n', 'quill:\n  exclude: ["*.pdf", "drafts/"]\n')
    const exclude = Quill.excludeOf(yaml)
    expect(exclude.excludes('paper.pdf', false)).toBe(true)
    expect(exclude.excludes('drafts', true)).toBe(true)
    expect(exclude.excludes('out', true)).toBe(true)
    expect(exclude.excludes('plate.typ', false)).toBe(false)
    exclude.free()

    const tree = new Map([
      ['Quill.yaml', enc.encode(yaml)],
      ['paper.pdf', enc.encode('render')],
      ['drafts/a.typ', enc.encode('draft')],
      ['out/paper.docx', enc.encode('render')]
    ])
    expect([...Quill.fromTree(tree).toTree().keys()]).toEqual(['Quill.yaml'])
  })

  it('schema, authoring, seed, and validate work without a backend', () => {
    const quill = Quill.fromTree(makeCoreQuill())

    expect(quill.schema.document).toBeDefined()
    expect(quill.schema.document.fields.title).toBeDefined()

    expect(quill.authoringSchema.properties.fields.properties.title).toBeDefined()
    expect(quill.toAuthoring(quill.fromAuthoring({ fields: { title: 'T' } }))).toEqual({
      fields: { title: 'T' },
      body: '',
    })

    const doc = quill.seedDocument()
    expect(doc).toBeInstanceOf(Document)

    expect(quill.validate(doc)).toEqual([])
  })

  it('exampleDocument commits the declared examples, undefined without one', () => {
    const plain = makeCoreQuill()
    plain.set('example.md', enc.encode('# From the file\n\n~~~yaml\n$quill: core_test\n~~~\n'))
    expect(Quill.fromTree(plain).exampleDocument()).toBeUndefined()

    const tree = makeCoreQuill()
    const yaml = dec.decode(tree.get('Quill.yaml'))
      .replace('        description: Document title\n', '        description: Document title\n        example: A made-up title\n')
      .replace('    body:\n', '    body:\n      example: Made-up prose.\n')
    tree.set('Quill.yaml', enc.encode(yaml))
    const quill = Quill.fromTree(tree)

    const doc = quill.exampleDocument()
    expect(doc.quillRef).toBe('core_test@1.0')
    expect(doc.documentCard.title.text).toBe('A made-up title')
    expect(doc.toMarkdown()).toContain('Made-up prose.')
    expect(quill.schema.document.fields.title.example).toBe('A made-up title')
    expect(quill.schema.document.body.example).toBe('Made-up prose.')
  })

  it('a card reads, takes and drops a label', () => {
    const doc = Document.parse('~~~yaml\n$quill: core_test\n~~~\n\n# note :: Law {#sec:law}\n')
    const [card] = doc.cards
    expect(card.label).toBe('sec:law')

    doc.setCardLabel(card.id, null)
    expect(doc.cards[0].label).toBeUndefined()
    doc._uncheckedInsertCard({ ...card, id: undefined })
    expect(doc.cards[1].label).toBe('sec:law')
    expect(() => doc.setCardLabel(1, 'a b')).toThrow(
      expect.objectContaining({
        diagnostics: [
          expect.objectContaining({ code: 'edit::invalid_label', path: 'cards.note[1]', args: { label: 'a b' } }),
        ],
      }),
    )
    expect(() => doc.setCardLabel(1, undefined)).toThrow(/string or null/)
  })

  it('a document holds one bibliography, guarded by its hash', () => {
    const doc = Document.parse('~~~yaml\n$quill: core_test\n$bibliography: "@book{a, title={A}}"\n~~~\n')
    expect(doc.bibliography).toBe('@book{a, title={A}}')

    const read = doc.bibliographyHash()
    doc.setBibliography('@book{b, title={B}}', { baseHash: read })
    expect(() => doc.setBibliography(null, { baseHash: read })).toThrow(
      expect.objectContaining({
        diagnostics: [
          expect.objectContaining({
            code: 'edit::stale_base',
            path: 'document.bibliography',
            args: { current: doc.bibliographyHash() },
          }),
        ],
      }),
    )
    expect(Document.fromStored(doc.toStored()).bibliography).toBe('@book{b, title={B}}')
    expect(() => doc.setBibliography(undefined)).toThrow(/string or null/)

    doc.setBibliography(null)
    expect(doc.bibliography).toBeUndefined()
  })

  it('seedCard commits a $seed overlay, and no field without one', () => {
    const yaml = `quill:
  name: seed_core
  version: "1.0.0"
  backend: typst
  description: Seed overlay smoke test
schema:
  document:
    body:
    fields:
      title:
        type: text
  note:
    body:
    fields:
      author:
        type: text
`
    const quill = Quill.fromTree(new Map([['Quill.yaml', enc.encode(yaml)]]))

    const doc = Document.parse(
      '~~~yaml\n$quill: seed_core@1.0.0\n$seed:\n  note:\n    author: Custom Author\n~~~\n',
    )

    // The per-kind overlay is read off documentCard.seed[kind] (undefined for unknown).
    const overlay = doc.documentCard.seed?.note
    expect(overlay.author).toBe('Custom Author')
    expect(doc.documentCard.seed?.missing).toBeUndefined()

    // seedCard commits the overlay; omitting it commits no field.
    expect(field(quill.seedCard('note', overlay), 'author').text).toBe('Custom Author')
    expect(quill.seedCard('note').payloadItems).toEqual([])
    // Total over the kind axis: an undeclared kind is undefined, not a throw.
    expect(quill.seedCard('missing')).toBeUndefined()

    // storeSeedOverlay writes an overlay; documentCard.seed reads it back; remove clears.
    const doc2 = Document.parse('~~~yaml\n$quill: seed_core@1.0.0\n~~~\n')
    doc2.storeSeedOverlay('note', { author: 'Written' })
    expect(doc2.documentCard.seed?.note.author).toBe('Written')
    doc2.removeSeedOverlay('note')
    expect(doc2.documentCard.seed?.note).toBeUndefined()
  })
})
