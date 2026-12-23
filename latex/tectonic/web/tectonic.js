// Tectonic's WASI module as the synchronous `typeset` the backend calls.
// It runs in a worker: a compile blocks its thread, and a synchronous fetch
// is a worker's alone.
import { ConsoleStdout, Directory, File, OpenFile, PreopenDirectory, WASI } from './node_modules/@bjorn3/browser_wasi_shim/dist/index.js'

/** A bundle served as files, each fetched when TeX first opens it. */
export class Bundle extends Map {
	#base
	#names

	constructor(base, names) {
		super()
		this.#base = base
		this.#names = new Set(names)
	}

	static async open(base) {
		const index = await fetch(new URL('index.json', base))
		if (!index.ok) throw new Error(`no bundle at ${base}: ${index.status}`)
		const bundle = new Bundle(base, await index.json())
		bundle.get('latex.fmt')
		return bundle
	}

	has(name) {
		return super.has(name) || this.#names.has(name)
	}

	get(name) {
		if (!super.has(name) && this.#names.has(name)) {
			const request = new XMLHttpRequest()
			request.open('GET', new URL(encodeURIComponent(name), this.#base), false)
			request.responseType = 'arraybuffer'
			request.send()
			if (request.status !== 200) throw new Error(`${name}: ${request.status}`)
			super.set(name, new File(new Uint8Array(request.response), { readonly: true }))
		}
		return super.get(name)
	}
}

/** `files`, `[path, bytes]` pairs, as a tree of directories. */
function tree(files) {
	const root = new Map()
	for (const [path, bytes] of files) {
		const parts = path.split('/')
		const name = parts.pop()
		let at = root
		for (const part of parts) {
			if (!at.has(part)) at.set(part, new Directory(new Map()))
			at = at.get(part).contents
		}
		at.set(name, new File(bytes))
	}
	return root
}

/** @returns the backend's `typeset(files, epoch)`. */
export function engine(module, bundle) {
	return (files, epoch) => {
		let log = ''
		const decoder = new TextDecoder()
		const printed = new ConsoleStdout((bytes) => {
			log += decoder.decode(bytes, { stream: true })
		})
		const fonts = files
			.filter(([path]) => /\.(otf|ttf|ttc)$/i.test(path))
			.map(([path, bytes]) => [path.split('/').pop(), bytes])
		const output = new PreopenDirectory('/output', new Map())
		const wasi = new WASI(
			[],
			['TECTONIC_FONT_DIR=/fonts', 'TECTONIC_CACHE_DIR=/cache', `SOURCE_DATE_EPOCH=${epoch}`],
			[
				new OpenFile(new File([])),
				printed,
				printed,
				new PreopenDirectory('/input', tree(files)),
				output,
				new PreopenDirectory('/bundle', bundle),
				new PreopenDirectory('/fonts', tree(fonts)),
				new PreopenDirectory('/cache', new Map()),
			],
			{ debug: false },
		)
		// An instance is of one job: TeX leaves its state in the memory.
		const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi.wasiImport })
		wasi.inst = instance
		const { malloc, memory, tectonic_compile } = instance.exports
		const args = ['/input/main.tex', '/output', '/bundle'].flatMap((path) => {
			const bytes = new TextEncoder().encode(path)
			const at = malloc(bytes.length)
			new Uint8Array(memory.buffer).set(bytes, at)
			return [at, bytes.length]
		})
		let code
		try {
			code = tectonic_compile(...args)
		} catch (error) {
			// TeX gives up on a document by exiting, which the shim throws.
			if (!/exit with exit code/.test(String(error))) return { message: `${error}; it last printed: ${log.slice(-300)}` }
			code = 1
		}
		const pdf = output.dir.contents.get('main.pdf')
		return code === 0 && pdf ? { pdf: pdf.data, log } : { log }
	}
}
