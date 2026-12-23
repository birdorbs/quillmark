// The Worker's half of `WorkerEngine`, and what a backend outside this package
// runs in a Worker of its own: it holds one build, its engine, the
// quill clones and the live sessions, and answers `worker-engine.js`'s messages
// in the order they were posted.
import { backendLoad, backendTrap, requireUntrapped, withDocClone } from './shared.js';

/**
 * What a `WorkerSession` answers with no round trip: each read the page makes of
 * a compile without a point or a string to ask about.
 * @param {any} session
 * @returns {import('./worker-engine.js').Snapshot}
 */
function snapshotOf(session) {
	const regions = session.regions();
	const tracked = new Set();
	for (const { field, span } of regions) if (span) tracked.add(field);
	return {
		pages: Array.from({ length: session.pageCount }, (_, page) => session.pageSize(page)),
		warnings: session.warnings,
		regions,
		boxes: new Map([...tracked].map((field) => [field, session.fieldBoxes(field)])),
		links: session.links(),
		widgets: session.widgets()
	};
}

/** The buffers of `arrays` a message can move: each a whole buffer of its own. */
const movable = (/** @type {Uint8Array[]} */ arrays) => [
	...new Set(arrays.filter((a) => a.byteLength === a.buffer.byteLength).map((a) => a.buffer))
];

/**
 * @param {{ onmessage: ((event: { data: any }) => void) | null, postMessage(message: any, transfer: any[]): void }} port
 * @param {any} build the build's module, not yet instantiated. Its `default` instantiates it,
 *   taking a backend's `assets` beside `module_or_path`
 */
export function serve(port, build) {
	/** @type {() => Promise<any>} */
	let load;
	/** @type {Uint8Array[]} */
	let fonts = [];
	/** @type {{ engine: any } | { refused: unknown } | undefined} */
	let built;
	/** Page's quill number → its file tree until a call needs the clone. @type {Map<number, { tree?: any, clone?: any }>} */
	const quills = new Map();
	/** @type {Map<number, any>} */
	const sessions = new Map();
	/** @type {OffscreenCanvas | undefined} */
	let canvas;

	/** @param {any} mod */
	function engineOf(mod) {
		if (!built) {
			try {
				built = { engine: new mod.Engine(fonts) };
				fonts = [];
			} catch (refused) {
				if (backendTrap(refused, mod) !== refused) throw refused;
				built = { refused };
			}
		}
		if ('refused' in built) throw built.refused;
		return built.engine;
	}

	/** @param {any} mod @param {number} id */
	function quillOf(mod, id) {
		const held = quills.get(id);
		if (!held) throw new Error(`no quill ${id}`);
		held.clone ??= mod.Quill.fromTree(held.tree);
		held.tree = undefined;
		return held.clone;
	}

	/** @type {Record<string, (mod: any, message: any) => { value?: any, transfer?: any[] }>} */
	const calls = {
		load: (mod) => {
			engineOf(mod);
			return {};
		},
		render: (mod, { quill, doc, options, today, attachments }) => {
			const q = quillOf(mod, quill);
			const value = withDocClone(mod, doc, (d) =>
				engineOf(mod).render(q, d, options, today, attachments)
			);
			return { value, transfer: movable(value.artifacts.map((/** @type {any} */ a) => a.bytes)) };
		},
		fontFaces: (mod, { quill }) => {
			const value = engineOf(mod).fontFaces(quillOf(mod, quill));
			return { value, transfer: movable(value.map((/** @type {any} */ f) => f.data)) };
		},
		check: (mod, { quill, today }) => ({ value: engineOf(mod).check(quillOf(mod, quill), today) }),
		open: (mod, { session, quill, doc, today, attachments }) => {
			const q = quillOf(mod, quill);
			const opened = withDocClone(mod, doc, (d) => engineOf(mod).open(q, d, today, attachments));
			sessions.set(session, opened);
			return { value: snapshotOf(opened) };
		},
		update: (mod, { session, doc }) => {
			const live = sessions.get(session);
			const change = withDocClone(mod, doc, (d) => live.update(d));
			return { value: { change, snapshot: snapshotOf(live) } };
		},
		attach: (_, { session, key, bytes }) => {
			const live = sessions.get(session);
			const change = live.attach(key, bytes);
			return { value: { change, snapshot: snapshotOf(live) } };
		},
		renderSession: (_, { session, options }) => {
			const value = sessions.get(session).render(options);
			return { value, transfer: movable(value.artifacts.map((/** @type {any} */ a) => a.bytes)) };
		},
		read: (_, { session, method, args }) => ({ value: sessions.get(session)[method](...args) }),
		paint: (_, { session, page, scale }) => {
			canvas ??= new OffscreenCanvas(1, 1);
			// Read back at once, so it stays in memory rather than crossing to the GPU.
			const ctx = canvas.getContext('2d', { willReadFrequently: true });
			sessions.get(session).paint(ctx, page, scale);
			const value = canvas.transferToImageBitmap();
			return { value, transfer: [value] };
		}
	};

	/** @type {Record<string, (message: any) => void>} */
	const notes = {
		start: (message) => {
			fonts = message.fonts;
			load = backendLoad(
				message.name,
				async () => build,
				() => new URL(message.wasm),
				message.assets
			);
		},
		quill: ({ quill, tree }) => void quills.set(quill, { tree }),
		dropQuill: ({ quill }) => {
			quills.get(quill)?.clone?.free();
			quills.delete(quill);
		},
		free: ({ session }) => {
			sessions.get(session)?.free();
			sessions.delete(session);
		}
	};

	/** @param {any} message */
	async function answer(message) {
		const note = notes[message.op];
		if (note) return note(message);
		const { id } = message;
		/** @type {any} */
		let mod;
		try {
			mod = await load();
			requireUntrapped(mod);
			const { value, transfer = [] } = calls[message.op](mod, message);
			port.postMessage({ id, value }, transfer);
		} catch (thrown) {
			const err = /** @type {any} */ (mod ? backendTrap(thrown, mod) : thrown);
			port.postMessage(
				{ id, error: { message: err?.message ?? String(err), diagnostics: err?.diagnostics } },
				[]
			);
		}
	}

	// One at a time: the first call waits on the build, and the ones behind it on
	// that call.
	let last = Promise.resolve();
	port.onmessage = ({ data }) => {
		last = last.then(() => answer(data)).catch(() => {});
	};
}
