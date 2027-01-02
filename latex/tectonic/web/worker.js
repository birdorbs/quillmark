// The Worker behind `LatexEngine`: the backend's build, its sessions, and one
// answer per message, in the order they were posted.
import init, { Session } from './pkg/quillmark_latex_tectonic.js'
import { Bundle, engine } from './tectonic.js'

let typeset
const sessions = new Map()
const snapshot = (session) => JSON.parse(session.snapshot())

const calls = {
	async start({ wasm, tectonic, bundle }) {
		const [module, files] = await Promise.all([
			WebAssembly.compileStreaming(fetch(tectonic)),
			Bundle.open(bundle),
			init({ module_or_path: wasm }),
		])
		typeset = engine(module, files)
	},
	open({ session, quill, doc, today, attachments }) {
		const opened = new Session(typeset, quill, doc, today, attachments)
		sessions.set(session, opened)
		return snapshot(opened)
	},
	update({ session, doc }) {
		const live = sessions.get(session)
		const dirtyPages = [...live.update(doc)]
		return { dirtyPages, ...snapshot(live) }
	},
	paint: ({ session, page, scale }) => sessions.get(session).paint(page, scale),
	render: ({ session, format }) => sessions.get(session).render(format),
	free({ session }) {
		sessions.get(session)?.free()
		sessions.delete(session)
	},
}

let last = Promise.resolve()
self.onmessage = ({ data }) => {
	last = last.then(async () => {
		try {
			self.postMessage({ id: data.id, value: await calls[data.op](data) })
		} catch (error) {
			// The build throws its diagnostics as JSON; anything else ends the Worker.
			const diagnostics = typeof error === 'string' ? JSON.parse(error) : undefined
			self.postMessage({ id: data.id, diagnostics, fatal: diagnostics ? undefined : String(error?.message ?? error) })
		}
	})
}
