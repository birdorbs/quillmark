// { quill, bundle, module } opens a quill, each a URL or, for the quill, its
// files by path. { markdown, today } then answers { pdf, pages, warnings, ms }.
import init, { Renderer } from './pkg/quillmark_latex_tectonic.js'
import { Bundle, engine } from './tectonic.js'

let renderer

async function open({ quill, bundle, module }) {
	const [compiled, files] = await Promise.all([
		WebAssembly.compileStreaming(fetch(module)),
		Bundle.open(new URL(bundle, self.location.href)),
		init(),
	])
	renderer = new Renderer(quill, engine(compiled, files))
	return {}
}

function render({ markdown, today }) {
	const started = performance.now()
	const dirty = renderer.update(markdown, today)
	const typeset = performance.now()
	const [pdf] = renderer.render('pdf')
	const pages = renderer.render('png')
	return {
		pdf,
		pages,
		dirty,
		warnings: JSON.parse(renderer.warnings()),
		ms: { typeset: typeset - started, export: performance.now() - typeset },
	}
}

let queue = Promise.resolve()
self.onmessage = ({ data }) => {
	queue = queue.then(async () => {
		try {
			self.postMessage(data.quill ? await open(data) : render(data))
		} catch (error) {
			self.postMessage({ error: String(error?.message ?? error) })
		}
	})
}
