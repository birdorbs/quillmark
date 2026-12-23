// `WorkerEngine`: the render build in a Web Worker. The page keeps the core build
// and every handle; a quill crosses as its file tree and a document as its stored
// form, the same data `Engine` clones into the build's memory in place. The
// Worker's half is `worker-host.js`. The contract is `runtime.d.ts`.
import {
	BUILT_IN_FORMATS,
	backendNotFound,
	quillmarkError,
	rejectUnknownKeys
} from './shared.js';
import { requireLocalDoc, requireLocalQuill } from './handles.js';

/**
 * A compile's reads, as the Worker sends them with it.
 * @typedef {{
 *   pages: import('./runtime.d.ts').PageSize[],
 *   warnings: import('../core/wasm.js').Diagnostic[],
 *   regions: import('./runtime.d.ts').FieldRegion[],
 *   boxes: Map<string, import('./runtime.d.ts').FieldRegion[]>,
 *   links: import('./runtime.d.ts').PageLink[],
 *   widgets: import('./runtime.d.ts').Widget[]
 * }} Snapshot
 */

/** @param {string} message */
const refused = (message) =>
	Object.assign(new Error(message), { diagnostics: [{ severity: 'error', message }] });

const OBJECT_KEYS = new Set(Object.getOwnPropertyNames(Object.prototype));

/**
 * Render options as the build reads them, as a value a message can carry. A
 * clone keeps no prototype, so an options object crosses as its own keys and
 * those of its prototype, a prototype of its own being the build's refusal.
 * @param {any} options
 */
function postedOptions(options) {
	let posted = options ?? undefined;
	if (typeof posted === 'object' && !(posted instanceof Map)) {
		const names = (/** @type {object} */ o) => Reflect.ownKeys(o).filter((k) => typeof k === 'string');
		let keys;
		try {
			const proto = Object.getPrototypeOf(posted);
			if (proto === null || Object.getPrototypeOf(proto) === null) {
				keys = [...names(posted), ...(proto ? names(proto).filter((k) => !OBJECT_KEYS.has(k)) : [])];
				posted = Object.fromEntries(keys.map((key) => [key, posted[key]]));
			}
		} catch (cause) {
			throw refused(
				`render options must be a plain object, not one whose read throws: ${/** @type {any} */ (cause)?.message ?? cause}`
			);
		}
		if (!keys) throw refused('render options must be a plain object, not one inheriting from another object');
	}
	try {
		return structuredClone(posted);
	} catch (cause) {
		throw refused(`render options: ${/** @type {any} */ (cause)?.message ?? cause}`);
	}
}

/** The failures after which a Worker is of no use, so the next call starts another. */
const FATAL = new Set(['runtime::backend_trapped', 'runtime::backend_load_failed']);

/** One Worker and the calls it owes an answer. */
class Connection {
	/** @type {Error | undefined} */
	#ended;
	#worker;
	/** @type {Map<number, { resolve: (value: any) => void, reject: (err: Error) => void }>} */
	#owed = new Map();
	#calls = 0;
	#handles = 0;
	/** @type {WeakMap<object, number>} */
	#quills = new WeakMap();
	/** Frees the Worker's half of a quill or a session nothing on the page holds. */
	#dropped = new FinalizationRegistry((/** @type {object} */ message) => this.post(message));

	/**
	 * @param {Worker} worker
	 * @param {Uint8Array[]} fonts
	 * @param {{ name: string, wasm: string, assets?: Record<string, string> }} files
	 */
	constructor(worker, fonts, files) {
		this.#worker = worker;
		worker.onmessage = ({ data }) => this.#settle(data);
		const died = (/** @type {any} */ event) =>
			this.end(
				quillmarkError(
					'runtime::worker_failed',
					`WorkerEngine: the Worker failed: ${event.message || 'its script did not load'}.`,
					"The script ships beside the package files; check the network tab for a 404 and the console for a Content-Security-Policy refusal (worker-src). Pass `worker` to start it from an address of your own."
				)
			);
		worker.onerror = died;
		worker.onmessageerror = died;
		this.post({
			op: 'start',
			fonts,
			...files
		});
	}

	get ended() {
		return this.#ended;
	}

	/** @param {{ id: number, value?: any, error?: { message: string, diagnostics?: any[] } }} reply */
	#settle({ id, value, error }) {
		const owed = this.#owed.get(id);
		if (!owed) return;
		if (!error) {
			this.#owed.delete(id);
			return owed.resolve(value);
		}
		const err = Object.assign(new Error(error.message), {
			...(error.diagnostics && { diagnostics: error.diagnostics })
		});
		if (FATAL.has(error.diagnostics?.[0]?.code)) return this.end(err);
		this.#owed.delete(id);
		owed.reject(err);
	}

	/** Stop the Worker; every call it owes, and every later one, rejects with `err`. @param {Error} err */
	end(err) {
		if (this.#ended) return;
		this.#ended = err;
		this.#worker.terminate();
		for (const { reject } of this.#owed.values()) reject(err);
		this.#owed.clear();
	}

	/** Send a message that has no answer. @param {object} message */
	post(message) {
		if (!this.#ended) this.#worker.postMessage(message);
	}

	/** @param {object} message @returns {Promise<any>} */
	call(message) {
		return new Promise((resolve, reject) => {
			if (this.#ended) return reject(this.#ended);
			const id = ++this.#calls;
			// Posted first: a value no message can carry throws here and is owed nothing.
			this.#worker.postMessage({ ...message, id });
			this.#owed.set(id, { resolve, reject });
		});
	}

	/** The number the Worker knows `quill` by, its files sent the first time. @param {any} quill */
	quill(quill) {
		let n = this.#quills.get(quill);
		if (n === undefined) {
			n = ++this.#handles;
			this.post({ op: 'quill', quill: n, tree: quill.toTree() });
			this.#quills.set(quill, n);
			this.#dropped.register(quill, { op: 'dropQuill', quill: n });
		}
		return n;
	}

	/** A number for a session about to open. */
	session() {
		return ++this.#handles;
	}

	/** @param {WorkerSession} session @param {number} n */
	watch(session, n) {
		this.#dropped.register(session, { op: 'free', session: n }, session);
	}

	/** @param {WorkerSession} session @param {number} n */
	free(session, n) {
		this.#dropped.unregister(session);
		this.post({ op: 'free', session: n });
	}
}

/** Bundlers find a Worker's script by this literal form. */
const startWorker = () => new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });

/**
 * One build, the backends it holds, and the Worker it runs in.
 * @typedef {{
 *   formats: Record<string, import('./runtime.d.ts').OutputFormat[]>,
 *   start: () => Worker,
 *   files: { name: string, wasm: string, assets?: Record<string, string> },
 *   connection?: Connection
 * }} Build
 */

/**
 * `backend` as a build of its own, copied.
 * @param {import('./runtime.d.ts').WorkerBackend} backend
 * @returns {Build}
 */
function buildOf(backend) {
	rejectUnknownKeys(backend, ['id', 'formats', 'worker', 'wasm', 'assets'], 'WorkerEngine backend');
	const { id, formats, worker, wasm, assets } = backend ?? {};
	if (
		typeof id !== 'string' ||
		!Array.isArray(formats) ||
		typeof worker !== 'function' ||
		typeof wasm !== 'string'
	) {
		throw new Error(
			'WorkerEngine: a backend is `{ id, formats, worker, wasm }`, as the package it ships in exports it.'
		);
	}
	return {
		formats: { [id]: formats.slice() },
		start: worker,
		files: { name: id, wasm, assets: { ...assets } }
	};
}

export class WorkerEngine {
	#fonts;
	/** Backend id → the build holding it. @type {Map<string, Build>} */
	#builds = new Map();

	/**
	 * @param {{
	 *   fonts?: Uint8Array[],
	 *   worker?: () => Worker,
	 *   backends?: import('./runtime.d.ts').WorkerBackend[]
	 * }} [options]
	 */
	constructor(options) {
		rejectUnknownKeys(options, ['fonts', 'worker', 'backends'], 'WorkerEngine options');
		const { fonts = [], worker = startWorker, backends = [] } = options ?? {};
		if (!Array.isArray(fonts) || !fonts.every((font) => font instanceof Uint8Array)) {
			throw new Error('WorkerEngine: `fonts` must be an array of Uint8Array.');
		}
		if (typeof worker !== 'function') {
			throw new Error('WorkerEngine: `worker` must be a function returning a Worker.');
		}
		if (!Array.isArray(backends)) {
			throw new Error('WorkerEngine: `backends` must be an array.');
		}
		// Kept for the engine's life: a Worker that ends takes its copy with it.
		this.#fonts = fonts.map((font) => font.slice());
		const builtIn = {
			formats: BUILT_IN_FORMATS,
			start: worker,
			files: { name: 'render', wasm: new URL('../render/wasm_bg.wasm', import.meta.url).href }
		};
		for (const build of [builtIn, ...backends.map(buildOf)]) {
			for (const id of Object.keys(build.formats)) {
				if (this.#builds.has(id)) throw new Error(`WorkerEngine: two backends are \`${id}\`.`);
				this.#builds.set(id, build);
			}
		}
	}

	/**
	 * The running Worker of `quill`'s build, or a new one where none runs.
	 * @param {any} quill
	 * @param {string} method
	 */
	#connected(quill, method) {
		const build = this.#buildOf(quill, method);
		if (!build.connection || build.connection.ended) {
			let worker;
			try {
				worker = build.start();
			} catch (cause) {
				throw Object.assign(
					quillmarkError(
						'runtime::worker_failed',
						`WorkerEngine: could not start a Worker: ${/** @type {any} */ (cause)?.message ?? cause}`,
						'WorkerEngine needs a browser; use Engine under Node. A page served from another origin than the package passes `worker`.'
					),
					{ cause }
				);
			}
			build.connection = new Connection(worker, this.#fonts, build.files);
		}
		return build.connection;
	}

	/**
	 * `quill`'s build, after checking the handle and its backend.
	 * @param {any} quill
	 * @param {string} method
	 */
	#buildOf(quill, method) {
		requireLocalQuill(quill, method);
		const build = this.#builds.get(quill.backendId);
		if (!build) throw backendNotFound(quill.backendId, [...this.#builds.keys()]);
		return build;
	}

	// Each verb below reads its handles before its first await, so the caller may
	// free them as soon as it returns.

	/**
	 * @param {any} quill
	 * @param {any} doc
	 * @param {object} [options]
	 * @param {string} [today]
	 * @param {import('./runtime.d.ts').Attachments} [attachments]
	 */
	async render(quill, doc, options, today, attachments) {
		const method = 'engine.render(quill, doc)';
		this.#buildOf(quill, method);
		requireLocalDoc(doc, method);
		const posted = postedOptions(options);
		const connection = this.#connected(quill, method);
		return connection.call({
			op: 'render',
			quill: connection.quill(quill),
			doc: doc.toStored(),
			options: posted,
			today,
			attachments: attachments ?? undefined
		});
	}

	/**
	 * @param {any} quill
	 * @param {any} doc
	 * @param {string} [today]
	 * @param {import('./runtime.d.ts').Attachments} [attachments]
	 */
	async open(quill, doc, today, attachments) {
		const method = 'engine.open(quill, doc)';
		this.#buildOf(quill, method);
		requireLocalDoc(doc, method);
		const connection = this.#connected(quill, method);
		const session = connection.session();
		const snapshot = await connection.call({
			op: 'open',
			session,
			quill: connection.quill(quill),
			doc: doc.toStored(),
			today,
			attachments: attachments ?? undefined
		});
		return new WorkerSession(connection, session, snapshot);
	}

	/** @param {any} quill */
	async load(quill) {
		await this.#connected(quill, 'engine.load(quill)').call({ op: 'load' });
	}

	/** @param {any} quill */
	async supportedFormats(quill) {
		return this.#buildOf(quill, 'engine.supportedFormats(quill)').formats[quill.backendId].slice();
	}

	/** @param {any} quill */
	async fontFaces(quill) {
		const connection = this.#connected(quill, 'engine.fontFaces(quill)');
		return connection.call({ op: 'fontFaces', quill: connection.quill(quill) });
	}

	/** @param {any} quill @param {string} [today] */
	async check(quill, today) {
		const connection = this.#connected(quill, 'engine.check(quill)');
		return connection.call({ op: 'check', quill: connection.quill(quill), today });
	}

	terminate() {
		for (const build of this.#builds.values()) {
			build.connection?.end(
				quillmarkError(
					'runtime::worker_terminated',
					'WorkerEngine: the Worker was terminated.',
					'A later call on the engine starts another Worker; open the session again on it.'
				)
			);
			build.connection = undefined;
		}
	}
}

export class WorkerSession {
	#connection;
	#session;
	/** @type {Snapshot} */
	#snapshot;
	#freed = false;
	/** Updates the Worker has not answered. */
	#compiling = 0;
	/**
	 * The update made behind one still compiling. A later one takes its place, so
	 * a burst of edits compiles once.
	 * @type {{ doc: string, promise: Promise<any>, resolve: (change: any) => void, reject: (err: Error) => void } | undefined}
	 */
	#held;

	/**
	 * @param {Connection} connection
	 * @param {number} session
	 * @param {Snapshot} snapshot
	 */
	constructor(connection, session, snapshot) {
		this.#connection = connection;
		this.#session = session;
		this.#snapshot = snapshot;
		connection?.watch(this, session);
	}

	/** @param {object} message */
	#call(message) {
		if (this.#freed) return Promise.reject(freed());
		return this.#connection.call({ ...message, session: this.#session });
	}

	/** @param {object} message */
	async #compile(message) {
		const { change, snapshot } = await this.#call(message);
		this.#snapshot = snapshot;
		return change;
	}

	/** @param {string} method @param {any[]} args */
	#read(method, ...args) {
		return this.#call({ op: 'read', method, args });
	}

	/** @param {string} doc */
	#post(doc) {
		this.#compiling++;
		const change = this.#compile({ op: 'update', doc });
		const answered = () => {
			this.#compiling--;
			if (!this.#compiling) this.#release();
		};
		change.then(answered, answered);
		return change;
	}

	/** Send the held update. */
	#release() {
		const held = this.#held;
		this.#held = undefined;
		if (held) this.#post(held.doc).then(held.resolve, held.reject);
	}

	/** @param {any} doc */
	async update(doc) {
		requireLocalDoc(doc, 'session.update(doc)');
		const stored = doc.toStored();
		if (!this.#compiling) return this.#post(stored);
		if (this.#held) this.#held.doc = stored;
		else {
			/** @type {any} */
			const held = { doc: stored };
			held.promise = new Promise((resolve, reject) => Object.assign(held, { resolve, reject }));
			this.#held = held;
		}
		return this.#held.promise;
	}

	/** @param {string} key @param {Uint8Array} bytes */
	async attach(key, bytes) {
		this.#release();
		return this.#compile({ op: 'attach', key, bytes });
	}

	/** @param {object} [options] */
	async render(options) {
		const posted = postedOptions(options);
		this.#release();
		return this.#call({ op: 'renderSession', options: posted });
	}

	get pageCount() {
		return this.#snapshot.pages.length;
	}
	get warnings() {
		return this.#snapshot.warnings.slice();
	}
	regions() {
		return this.#snapshot.regions.slice();
	}
	links() {
		return this.#snapshot.links.slice();
	}
	widgets() {
		return this.#snapshot.widgets.slice();
	}
	/** @param {string} field */
	fieldBoxes(field) {
		return this.#snapshot.boxes.get(field)?.slice() ?? [];
	}
	/** @param {number} page */
	pageSize(page) {
		const size = this.#snapshot.pages[page];
		if (!size) {
			const message = `pageSize: page index ${page} out of range (pageCount=${this.pageCount})`;
			throw refused(message);
		}
		return { ...size };
	}

	async coverage() {
		return this.#read('coverage');
	}
	/** @param {number} index @param {string} text */
	async fit(index, text) {
		return this.#read('fit', index, text);
	}
	/** @param {number} page @param {number} x @param {number} y @param {number} [tolPt] */
	async fieldAt(page, x, y, tolPt) {
		return this.#read('fieldAt', page, x, y, tolPt);
	}
	/** @param {number} page @param {number} x @param {number} y @param {number} [tolPt] */
	async positionAt(page, x, y, tolPt) {
		return this.#read('positionAt', page, x, y, tolPt);
	}
	/** @param {string} field @param {number} pos */
	async locate(field, pos) {
		return this.#read('locate', field, pos);
	}

	/**
	 * @param {CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D} ctx
	 * @param {number} page
	 * @param {number} scale
	 */
	async paint(ctx, page, scale) {
		/** @type {ImageBitmap} */
		const raster = await this.#call({ op: 'paint', page, scale });
		// Sizing the canvas clears it, so it is sized in the task that draws it.
		ctx.canvas.width = raster.width;
		ctx.canvas.height = raster.height;
		ctx.drawImage(raster, 0, 0);
		raster.close();
	}

	free() {
		if (this.#freed) return;
		this.#held?.reject(freed());
		this.#held = undefined;
		this.#connection.free(this, this.#session);
		this.#freed = true;
	}
}

const freed = () =>
	quillmarkError(
		'runtime::session_freed',
		'WorkerSession: the session was freed.',
		'Drop the session where it is freed, or open another.'
	);
