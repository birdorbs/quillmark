// A page engine for `latex` quills beside `@quillmark/wasm`, whose own engines
// run no backend but the built-in ones. It takes that package's `Quill` and
// `Document` and answers as its `WorkerEngine` does, for the verbs it has.

const FORMATS = ['pdf', 'png']

function failure(code, message) {
	return Object.assign(new Error(message), { diagnostics: [{ severity: 'error', code, message }] })
}

/** The local date, which Quillmark renders on where a call names none. */
function localDate() {
	const now = new Date()
	return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map((n) => String(n).padStart(2, '0')).join('-')
}

const mapOf = (files) => (files instanceof Map ? files : new Map(Object.entries(files ?? {})))

export class LatexEngine {
	#files
	#running
	#ids = 0

	/**
	 * @param {object} at addresses the host serves
	 * @param {string | URL} at.tectonic Tectonic's WASI module
	 * @param {string | URL} at.bundle the directory of TeX files, ending in `/`
	 */
	constructor({ tectonic, bundle }) {
		const from = (address) => new URL(address, document.baseURI).href
		this.#files = {
			wasm: new URL('./pkg/quillmark_latex_tectonic_bg.wasm', import.meta.url).href,
			tectonic: from(tectonic),
			bundle: from(bundle),
		}
	}

	#start() {
		if (this.#running) return this.#running
		const worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' })
		const owed = new Map()
		const running = {
			call: (message) =>
				new Promise((resolve, reject) => {
					if (this.#running !== running) return reject(failure('latex::worker_ended', 'The LaTeX worker has ended.'))
					const id = ++this.#ids
					worker.postMessage({ ...message, id })
					owed.set(id, { resolve, reject })
				}),
			end: (error) => {
				worker.terminate()
				if (this.#running === running) this.#running = undefined
				for (const { reject } of owed.values()) reject(error)
				owed.clear()
			},
		}
		worker.onmessage = ({ data: { id, value, diagnostics, fatal } }) => {
			if (fatal) return running.end(failure('latex::worker_failed', fatal))
			const { resolve, reject } = owed.get(id)
			owed.delete(id)
			if (!diagnostics) return resolve(value)
			reject(Object.assign(new Error(diagnostics[0].message), { diagnostics }))
		}
		worker.onerror = (event) => running.end(failure('latex::worker_failed', event.message || 'its script did not load'))
		this.#running = running
		running.call({ op: 'start', ...this.#files }).catch(() => {})
		return running
	}

	#check(quill) {
		if (quill.backendId !== 'latex') {
			throw failure('engine::backend_not_found', `LatexEngine renders no '${quill.backendId}' quill.`)
		}
	}

	async supportedFormats(quill) {
		this.#check(quill)
		return FORMATS.slice()
	}

	async open(quill, doc, today = localDate(), attachments) {
		this.#check(quill)
		const session = ++this.#ids
		const worker = this.#start()
		const message = { op: 'open', session, quill: quill.toTree(), doc: doc.toStored(), today, attachments: mapOf(attachments) }
		return new LatexSession(worker, session, await worker.call(message))
	}

	async render(quill, doc, { format = 'pdf' } = {}, today, attachments) {
		const session = await this.open(quill, doc, today, attachments)
		try {
			return { ...(await session.render({ format })), warnings: [...quill.validate(doc), ...session.warnings] }
		} finally {
			session.free()
		}
	}

	terminate() {
		this.#running?.end(failure('latex::worker_ended', 'The LaTeX worker was terminated.'))
	}
}

class LatexSession {
	#worker
	#session
	#read

	constructor(worker, session, read) {
		this.#worker = worker
		this.#session = session
		this.#read = read
	}

	get pageCount() {
		return this.#read.pages.length
	}
	get warnings() {
		return this.#read.warnings
	}
	pageSize(page) {
		return this.#read.pages[page]
	}

	async update(doc) {
		const { dirtyPages, ...read } = await this.#call({ op: 'update', doc: doc.toStored() })
		this.#read = read
		return { pageCount: read.pages.length, dirtyPages }
	}

	async paint(context, page, scale) {
		const [width, height, rgba] = await this.#call({ op: 'paint', page, scale })
		Object.assign(context.canvas, { width, height })
		context.putImageData(new ImageData(rgba, width, height), 0, 0)
	}

	async render({ format = 'pdf' } = {}) {
		const files = await this.#call({ op: 'render', format })
		const mimeType = format === 'pdf' ? 'application/pdf' : 'image/png'
		return { artifacts: files.map((bytes) => ({ bytes, format, mimeType })), outputFormat: format, regions: [] }
	}

	free() {
		this.#call({ op: 'free' }).catch(() => {})
	}

	#call(message) {
		return this.#worker.call({ ...message, session: this.#session })
	}
}
