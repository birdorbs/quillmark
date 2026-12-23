import { WorkerEngine, init } from '@quillmark/wasm'
import { latex } from 'quillmark-latex'
import quillYaml from '../../quills/status_report/Quill.yaml?raw'
import plate from '../../quills/status_report/plate.tex?raw'
import markdown from '../../quills/status_report.md?raw'

const [text, status, pages, download] = ['textarea', 'pre', 'main div', 'button'].map((s) => document.querySelector(s))
const encoder = new TextEncoder()

const { Quill, Document } = await init()
const quill = Quill.fromTree(new Map([['Quill.yaml', encoder.encode(quillYaml)], ['plate.tex', encoder.encode(plate)]]))
const engine = new WorkerEngine({ backends: [latex({ tectonic: '/tectonic.wasm', bundle: '/bundle/' })] })

text.value = markdown
const session = await engine.open(quill, Document.parse(markdown))
await paint(Array.from({ length: session.pageCount }, (_, page) => page))
download.disabled = false

async function paint(dirty) {
	while (pages.children.length > session.pageCount) pages.lastChild.remove()
	while (pages.children.length < session.pageCount) pages.append(document.createElement('canvas'))
	await Promise.all(dirty.map((page) => session.paint(pages.children[page].getContext('2d'), page, 2)))
	status.textContent = session.warnings.map((warning) => warning.message).join('\n')
}

text.addEventListener('input', async () => {
	try {
		const { dirtyPages } = await session.update(Document.parse(text.value))
		await paint(dirtyPages)
	} catch (error) {
		status.textContent = error.message
	}
})

download.addEventListener('click', async () => {
	const { artifacts } = await session.render({ format: 'pdf' })
	const href = URL.createObjectURL(new Blob([artifacts[0].bytes], { type: 'application/pdf' }))
	Object.assign(document.createElement('a'), { href, download: 'report.pdf' }).click()
	URL.revokeObjectURL(href)
})
