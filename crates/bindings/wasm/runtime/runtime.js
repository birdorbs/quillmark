/* @ts-self-types="./runtime.d.ts" */
//
// The canonical consumer API, and the package's sole export. Its contract is
// `runtime.d.ts`, which a consumer's TypeScript reads through the package's
// `exports.types` map. Why one gated entry and one copy per process:
// `prose/INVARIANTS.md` § "The bindings".
//
// A `Quill` instance's contents never change after construction — mutate by
// replacing the instance — which is what makes the cached backend clone below
// safe to hand out for the instance's whole life.

// Local bindings, so this module can augment them: `quill.writer(doc)` is
// patched onto the prototype below, and `instanceof` reads them directly. The
// default import is the core build's generated instantiation entry; `init` is
// the only thing that calls it.
import initCore, { Quill, Document, QuillExclude } from '../core/wasm.js';
// The wasm byte source, resolved per environment by package.json's `imports`
// map: a pass-through in a browser (the glue fetches and streams the URL
// itself), a `node:fs` read under Node, whose `fetch` rejects `file:` URLs.
// Resolution-time, so `node:fs` never enters a browser graph.
import { toModuleSource } from '#quillmark-env';
import { importMarkdown, exportMarkdown, normalize, invert, diff, diffRange } from '../core/wasm.js';
import { inheritedMarks, mapPos, repair } from '../core/wasm.js';
import { isInline, isLines, isPlain, isAttachmentKey } from '../core/wasm.js';
import { parseDocPath, formatDocPath, formatDiagnostic } from '../core/wasm.js';
import {
	BUILT_IN_FORMATS,
	backendNotFound,
	backendTrap,
	quillmarkError,
	rejectUnknownKeys,
	requireUntrapped,
	withDocClone
} from './shared.js';
import { renderBuild } from './render-build.js';
import { requireLocalBind, requireLocalDoc, requireLocalQuill } from './handles.js';

export { WorkerEngine, WorkerSession } from './worker-engine.js';

// A `--target web` build exports its classes synchronously but carries no wasm
// instance until something instantiates it. This module owns that for core,
// behind one awaited gate; `Engine` owns it for the backends, inside their lazy
// load. The gate holds every value that needs an instance; a class whose
// arguments already require an awaited handle stays a static export, so it
// tree-shakes.

/**
 * The gated surface: the core build's values, which are exactly the ones its
 * instance stands behind. Frozen and built at module scope, because the classes
 * and functions themselves resolve synchronously (only the instance behind them
 * is late), so there is nothing to defer and no per-call allocation.
 *
 * Membership is derived, not chosen: it is the core build's exports minus its
 * instantiation machinery (`default`, `initSync`, and the start-section
 * `start`), which `init` owns and no consumer calls. `init.test.js` § "the
 * gated surface" computes that set and pins it, so a new core export that never
 * reaches here fails there rather than going missing.
 * @type {import('./runtime.js').CoreSurface}
 */
const CORE_SURFACE = Object.freeze({
	Quill,
	Document,
	QuillExclude,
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
	isAttachmentKey,
	parseDocPath,
	formatDocPath,
	formatDiagnostic
});

/** The in-flight or settled core instantiation, resolving to `CORE_SURFACE`.
 * The memo is the PROMISE, not a boolean, so concurrent callers share one
 * instantiation instead of racing.
 * @type {Promise<import('./runtime.js').CoreSurface> | undefined} */
let coreInit;
/** The source `init` was first called with; the conflict check reads it. */
let coreInitSource;

/**
 * @param {import('../core/wasm.js').InitInput} [source]
 * @returns {Promise<import('./runtime.js').CoreSurface>}
 */
export function init(source) {
	if (coreInit) {
		if (source !== undefined && source !== coreInitSource) {
			// A rejection, not a throw: this is the one failure on the
			// promise-returning surface that could land on the caller's stack, where
			// `init(BYTES).catch(…)` would not see it.
			return Promise.reject(
				quillmarkError(
					'runtime::init_conflict',
					'init(source): core is already initializing or initialized from a different source.',
					'Pass a source on the first call only, or pass the same value every time.'
				)
			);
		}
		return coreInit;
	}
	coreInitSource = source;
	// Assign before the first await so a synchronous second call sees the memo.
	coreInit = instantiateCore(source).then(
		() => CORE_SURFACE,
		(err) => {
			// Self-heal, as `backendLoad` does: one transient failure (a 404, an
			// offline fetch) must not poison every later attempt.
			coreInit = undefined;
			coreInitSource = undefined;
			throw err;
		}
	);
	return coreInit;
}

/**
 * @param {import('../core/wasm.js').InitInput | undefined} source
 * @returns {Promise<void>}
 */
async function instantiateCore(source) {
	// The literal `new URL(..., import.meta.url)` form: every bundler rewrites it
	// into an emitted asset, and unbundled browsers and Node resolve it against
	// the shipped package layout.
	const resolved = await toModuleSource(
		source ?? new URL('../core/wasm_bg.wasm', import.meta.url)
	);
	try {
		await initCore({ module_or_path: resolved });
	} catch (cause) {
		throw Object.assign(
			quillmarkError(
				'runtime::init_failed',
				`init(): could not load or instantiate the core WASM binary: ${
					/** @type {any} */ (cause)?.message ?? cause
				}`,
				"The binary ships beside the package files; check the network tab for a 404 or an HTML response. Under Vite's dev server, dependency pre-bundling moves the package away from it: add optimizeDeps: { exclude: ['@quillmark/wasm'] }."
			),
			{ cause }
		);
	}
}

/**
 * @type {import('../core/wasm.js').CardAddr}
 */
export const DOCUMENT_CARD_ADDR = Object.freeze({});

/**
 * @type {'value'}
 */
export const VARIANT_DISCRIMINANT_KEY = 'value';

/**
 * @type {'~'}
 */
export const TRANSIENT_ANCHOR_PREFIX = '~';

/**
 * @param {unknown} e
 * @returns {e is Error & { diagnostics: import('../core/wasm.js').Diagnostic[] }}
 */
export function isQuillmarkError(e) {
	return e instanceof Error && Array.isArray(/** @type {any} */ (e).diagnostics);
}

/**
 * `copy` of an argument a build reads after it loads, which its caller may
 * have changed by then. What is no object, or throws when read, passes as
 * given, for the build to refuse.
 * @param {any} given
 * @param {(given: any) => any} copy
 * @returns {any}
 */
function copied(given, copy) {
	if (given === null || typeof given !== 'object') return given ?? undefined;
	try {
		return copy(given);
	} catch {
		return given;
	}
}

/**
 * Render options as they read now, with the prototype and every own key, whose
 * refusal is the build's.
 * @param {any} options
 */
const optionsNow = (options) =>
	copied(options, () => {
		const own = Object.getOwnPropertyDescriptors(options);
		if (Array.isArray(own.pages?.value)) own.pages.value = own.pages.value.slice();
		return Object.create(Object.getPrototypeOf(options), own);
	});

/**
 * Attachments and their bytes as they read now.
 * @param {any} attachments
 */
const attachmentsNow = (attachments) =>
	copied(attachments, () => {
		const entries = attachments instanceof Map ? [...attachments] : Object.entries(attachments);
		return new Map(
			entries.map(([key, bytes]) => [
				key,
				bytes instanceof Uint8Array ? new Uint8Array(bytes) : bytes
			])
		);
	});

/** `typstWorkspace`'s body, set by `Engine`'s static block, which alone reaches its clones. */
let workspaceOf;

export class Engine {
	/** Resolves to the instantiated render build, memoized for every `Engine`. */
	#load = renderBuild.load;
	/**
	 * `{ engine }`, the build's engine instance (the WASM backend registry), or
	 * `{ refused }`, the error its construction threw. A refusal is the font
	 * library's, which every retry would parse and refuse again.
	 * @type {{ engine: any } | { refused: unknown } | undefined}
	 */
	#built;
	/**
	 * The host's font library, copied at construction and handed to the
	 * build's engine as it loads; `null` from then on.
	 * @type {Uint8Array[] | null}
	 */
	#fonts;
	/**
	 * Canonical `Quill` → its build-memory clone, caching the expensive
	 * materialization. WeakMap so dropping the canonical quill makes its clone
	 * collectable, and wasm-bindgen weak-refs then free the handle.
	 * @type {WeakMap<object, any>}
	 */
	#quillClones = new WeakMap();

	/** @param {{ fonts?: Uint8Array[] }} [options] */
	constructor(options) {
		rejectUnknownKeys(options, ['fonts'], 'Engine options');
		const fonts = options?.fonts ?? [];
		if (!Array.isArray(fonts) || !fonts.every((font) => font instanceof Uint8Array)) {
			throw new Error('Engine: `fonts` must be an array of Uint8Array.');
		}
		this.#fonts = fonts.map((font) => new Uint8Array(font));
	}

	/**
	 * The formats of `quill`'s backend, after checking the handle, or the
	 * `engine::backend_not_found` throw core raises for an id the build does not
	 * hold. Touches no binary. The ONE way an `Engine` verb reaches `backendId`,
	 * so "no verb touches a foreign quill" is structural rather than remembered
	 * calls.
	 * @param {Quill} quill
	 * @param {string} method the caller's name, for the rejection message
	 */
	#formatsOf(quill, method) {
		requireLocalQuill(quill, method);
		const { backendId } = quill;
		if (!Object.hasOwn(BUILT_IN_FORMATS, backendId)) {
			throw backendNotFound(backendId, Object.keys(BUILT_IN_FORMATS));
		}
		return BUILT_IN_FORMATS[backendId];
	}

	/**
	 * Load the render build and construct its engine, once.
	 * @returns {Promise<{ mod: any, engine: any }>}
	 */
	async #resolveBuild() {
		const mod = await this.#load();
		requireUntrapped(mod);
		if (!this.#built) {
			try {
				this.#built = { engine: new mod.Engine(this.#fonts) };
			} catch (refused) {
				const trap = backendTrap(refused, mod);
				if (trap !== refused) throw trap;
				this.#built = { refused };
			}
			this.#fonts = null;
		}
		if ('refused' in this.#built) throw this.#built.refused;
		return { mod, engine: this.#built.engine };
	}

	/**
	 * Get (or materialize-and-cache) the build-memory clone of `quill`. On a miss
	 * the clone is built from `tree`, the caller's pre-await snapshot, since the
	 * canonical handle may be freed by now.
	 * @param {any} mod the build module
	 * @param {object} quill the canonical instance (cache key only)
	 * @param {Map<string, Uint8Array> | null} tree pre-await snapshot; `null` on a cache hit
	 * @returns {any} the build-memory quill clone
	 */
	#cachedQuillClone(mod, quill, tree) {
		let clone = this.#quillClones.get(quill);
		if (!clone) {
			clone = mod.Quill.fromTree(tree);
			this.#quillClones.set(quill, clone);
		}
		return clone;
	}

	/**
	 * Materialize the backend-memory clones for `quill` + `doc` and run `fn`
	 * against the backend. Every verb that takes a document calls this.
	 *
	 * OWNERSHIP WINDOW: both caller handles are snapshotted (`doc._toCrossing()`,
	 * and `quill.toTree()` on a clone-cache miss) BEFORE the first await. The backend load below is a real suspension point, so reading the
	 * handles after it would race a caller that `free()`s them as soon as this
	 * call returns its promise ("null pointer passed to rust"). Each verb
	 * snapshots the options and attachments `fn` passes for the same reason.
	 *
	 * Clone lifetimes differ by design: the `doc` clone is TRANSIENT, freed in
	 * the `finally` of every call, while the `quill` clone is CACHED and is not
	 * freed here — a `Quill` instance's contents never change after
	 * construction, so it is dropped with the canonical quill when the consumer
	 * replaces the instance.
	 * @param {string} method the caller's name, for the rejection message
	 * @param {Quill} quill
	 * @param {Document} doc
	 * @param {(ctx: { mod: any, engine: any, quill: any, doc: any }) => any} fn
	 */
	async #withClones(method, quill, doc, fn) {
		this.#formatsOf(quill, method);
		requireLocalDoc(doc, method);
		const docJson = doc._toCrossing();
		const quillTree = this.#quillClones.has(quill) ? null : quill.toTree();
		const { mod, engine } = await this.#resolveBuild();
		// The cached quill clone is intentionally not freed. `fn` MUST be
		// synchronous: an async one would run against a freed doc clone.
		try {
			const backendQuill = this.#cachedQuillClone(mod, quill, quillTree);
			return withDocClone(mod, docJson, (backendDoc) =>
				fn({ mod, engine, quill: backendQuill, doc: backendDoc })
			);
		} catch (err) {
			throw backendTrap(err, mod);
		}
	}

	/**
	 * @param {Quill} quill
	 * @param {Document} doc
	 * @param {object} [options] render options (`{ format, ppi, pages, regions, title }`)
	 * @param {string} [today] the render date, `YYYY-MM-DD`
	 * @param {Map<string, Uint8Array> | Record<string, Uint8Array>} [attachments] the bytes under each key `quill.references(doc)` names
	 * @returns {Promise<import('./runtime.js').RenderResult>}
	 */
	async render(quill, doc, options, today, attachments) {
		const [given, bytes] = [optionsNow(options), attachmentsNow(attachments)];
		return this.#withClones(
			'engine.render(quill, doc)',
			quill,
			doc,
			({ engine, quill: q, doc: d }) =>
				engine.render(q, d, given, today, bytes)
		);
	}

	/**
	 * @param {Quill} quill
	 * @param {Document} doc
	 * @param {string} [today] the render date, `YYYY-MM-DD`
	 * @param {Map<string, Uint8Array> | Record<string, Uint8Array>} [attachments] the bytes under each key `quill.references(doc)` names
	 * @returns {Promise<LiveSession>}
	 */
	async open(quill, doc, today, attachments) {
		const bytes = attachmentsNow(attachments);
		return this.#withClones(
			'engine.open(quill, doc)',
			quill,
			doc,
			({ mod, engine, quill: q, doc: d }) =>
				new LiveSession(engine.open(q, d, today, bytes), mod)
		);
	}

	/**
	 * Run `fn` against `quill`'s build-memory clone, `quill` snapshotted before
	 * the first await as `#withClones` snapshots it.
	 * @param {string} method the caller's name, for the rejection message
	 * @param {Quill} quill
	 * @param {(ctx: { engine: any, quill: any }) => any} fn
	 */
	async #withQuill(method, quill, fn) {
		this.#formatsOf(quill, method);
		const quillTree = this.#quillClones.has(quill) ? null : quill.toTree();
		const { mod, engine } = await this.#resolveBuild();
		try {
			return fn({ engine, quill: this.#cachedQuillClone(mod, quill, quillTree) });
		} catch (err) {
			throw backendTrap(err, mod);
		}
	}

	/**
	 * @param {Quill} quill
	 * @returns {Promise<import('./runtime.d.ts').FontFace[]>}
	 */
	async fontFaces(quill) {
		return this.#withQuill('engine.fontFaces(quill)', quill, ({ engine, quill: q }) =>
			engine.fontFaces(q)
		);
	}

	/**
	 * @param {Quill} quill
	 * @param {string} [today] the render date, `YYYY-MM-DD`
	 * @returns {Promise<import('./runtime.d.ts').QuillCheck>}
	 */
	async check(quill, today) {
		return this.#withQuill('engine.check(quill)', quill, ({ engine, quill: q }) =>
			engine.check(q, today)
		);
	}

	static {
		workspaceOf = (engine, quill, doc, options, today) => {
			const standalone = options?.standalone ?? undefined;
			const bytes = attachmentsNow(options?.attachments);
			return engine.#withClones(
				'typstWorkspace(engine, quill, doc)',
				quill,
				doc,
				({ mod, engine: e, quill: q, doc: d }) =>
					mod.typstWorkspace(e, q, d, standalone, today, bytes)
			);
		};
	}

	/**
	 * @param {Quill} quill
	 * @returns {Promise<void>}
	 */
	async load(quill) {
		this.#formatsOf(quill, 'engine.load(quill)');
		await this.#resolveBuild();
	}

	/**
	 * @param {Quill} quill
	 * @returns {Promise<import('./runtime.js').OutputFormat[]>}
	 */
	async supportedFormats(quill) {
		// Defensive copy so callers can't mutate the shared manifest.
		return this.#formatsOf(quill, 'engine.supportedFormats(quill)').slice();
	}
}

/**
 * Thin wrapper over a backend's live render session. The document clone it was
 * opened from has already been freed: the session retains what `update` needs.
 */
/**
 * @param {Engine} engine
 * @param {Quill} quill
 * @param {Document} doc
 * @param {{ standalone?: boolean, attachments?: import('./runtime.d.ts').Attachments }} [options]
 * @param {string} [today] the render date, `YYYY-MM-DD`
 * @returns {Promise<import('./runtime.d.ts').TypstWorkspace>}
 */
export async function typstWorkspace(engine, quill, doc, options, today) {
	if (!(engine instanceof Engine)) {
		throw new TypeError('typstWorkspace(engine, quill, doc): engine is not an Engine');
	}
	rejectUnknownKeys(options, ['standalone', 'attachments'], 'typstWorkspace options');
	return workspaceOf(engine, quill, doc, options, today);
}

export class LiveSession {
	/**
	 * @param {object} inner the render build's LiveSession, whose members the delegations below name
	 * @param {{ Document: { _fromCrossing(json: string): any } }} mod the session's backend build, used to materialize `update` documents in its linear memory
	 */
	constructor(inner, mod) {
		this.#inner = inner;
		this.#mod = mod;
	}
	#inner;
	#mod;

	/**
	 * Run `fn` against the build unless it has trapped, latching a trap `fn` raises.
	 * @template T
	 * @param {() => T} fn
	 * @returns {T}
	 */
	#guarded(fn) {
		requireUntrapped(this.#mod);
		try {
			return fn();
		} catch (err) {
			throw backendTrap(err, this.#mod);
		}
	}

	/**
	 * @param {Document} doc
	 * @returns {import('./runtime.d.ts').ChangeSet}
	 */
	update(doc) {
		requireLocalDoc(doc, 'session.update(doc)');
		const docJson = doc._toCrossing();
		return this.#guarded(() =>
			withDocClone(this.#mod, docJson, (backendDoc) => this.#inner.update(backendDoc))
		);
	}

	/**
	 * @param {string} key
	 * @param {Uint8Array} bytes
	 * @returns {import('./runtime.d.ts').ChangeSet}
	 */
	attach(key, bytes) {
		return this.#guarded(() => this.#inner.attach(key, bytes));
	}

	get pageCount() {
		return this.#guarded(() => this.#inner.pageCount);
	}
	get warnings() {
		return this.#guarded(() => this.#inner.warnings);
	}

	/** @param {object} [options] */
	render(options) {
		return this.#guarded(() => this.#inner.render(options ?? undefined));
	}

	/**
	 * @returns {import('./runtime.d.ts').FieldRegion[]}
	 */
	regions() {
		return this.#guarded(() => this.#inner.regions());
	}

	/**
	 * @returns {import('./runtime.d.ts').PageLink[]}
	 */
	links() {
		return this.#guarded(() => this.#inner.links());
	}

	/**
	 * @returns {import('./runtime.d.ts').Widget[]}
	 */
	widgets() {
		return this.#guarded(() => this.#inner.widgets());
	}

	/**
	 * @param {number} index
	 * @param {string} text
	 * @returns {import('./runtime.d.ts').TextFit | undefined}
	 */
	fit(index, text) {
		return this.#guarded(() => this.#inner.fit(index, text));
	}

	/**
	 * @param {string} field
	 * @returns {import('./runtime.d.ts').FieldRegion[]}
	 */
	fieldBoxes(field) {
		return this.#guarded(() => this.#inner.fieldBoxes(field));
	}

	/**
	 * @returns {import('./runtime.d.ts').FieldCoverage[]}
	 */
	coverage() {
		return this.#guarded(() => this.#inner.coverage());
	}

	/**
	 * @param {number} page
	 * @param {number} x
	 * @param {number} y
	 * @param {number} [tolPt]
	 * @returns {string | undefined}
	 */
	fieldAt(page, x, y, tolPt) {
		return this.#guarded(() => this.#inner.fieldAt(page, x, y, tolPt));
	}

	/**
	 * @param {number} page
	 * @param {number} x
	 * @param {number} y
	 * @param {number} [tolPt]
	 * @returns {import('./runtime.d.ts').ContentHit | undefined}
	 */
	positionAt(page, x, y, tolPt) {
		return this.#guarded(() => this.#inner.positionAt(page, x, y, tolPt));
	}

	/**
	 * @param {string} field
	 * @param {number} pos
	 * @returns {import('./runtime.d.ts').FieldRegion | undefined}
	 */
	locate(field, pos) {
		return this.#guarded(() => this.#inner.locate(field, pos));
	}

	/** @param {number} page */
	pageSize(page) {
		return this.#guarded(() => this.#inner.pageSize(page));
	}

	/**
	 * @param {CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D} ctx
	 * @param {number} page
	 * @param {number} scale
	 */
	paint(ctx, page, scale) {
		this.#guarded(() => this.#inner.paint(ctx, page, scale));
	}

	free() {
		this.#inner.free();
	}
}

// `doc.unchecked`: the writes no quill schema checks, delegating to the
// `_unchecked*` verbs. A getter on the re-exported `Document` prototype, so
// `Document === CoreDocument` stays true.
class DocumentUnchecked {
	#doc;
	/** @param {Document} doc */
	constructor(doc) {
		this.#doc = doc;
	}
	/**
	 * @param {import('../core/wasm.js').Addr | string} addr
	 * @param {unknown} value
	 * @returns {void}
	 */
	storeField(addr, value) {
		return this.#doc._uncheckedStoreField(addr, value);
	}
	/**
	 * @param {import('../core/wasm.js').CardInput} card
	 * @param {number} [at] insertion index; appends when omitted
	 * @returns {string}
	 */
	insertCard(card, at) {
		return this.#doc._uncheckedInsertCard(card, at);
	}
}

Object.defineProperty(Document.prototype, 'unchecked', {
	configurable: true,
	get() {
		return new DocumentUnchecked(this);
	}
});

// These pure-JS classes bind a `quill` + `doc` pair once and delegate to the
// `_commit*` / `_reader*` verbs, which take the quill per call. They hold JS
// references to the caller's existing handles, so there is no WASM object of
// their own, no `free()` burden, and no second owner of either handle.

export class DocumentWriter {
	#quill;
	#doc;
	/**
	 * @param {Quill} quill the schema source for typed commits
	 * @param {Document} doc the document to mutate, held by reference (not owned)
	 */
	constructor(quill, doc) {
		requireLocalBind(quill, doc, 'quill.writer(doc)');
		this.#quill = quill;
		this.#doc = doc;
	}
	/**
	 * @returns {string}
	 */
	hash() {
		return this.#doc._hash(this.#quill);
	}
	/**
	 * @param {import('../core/wasm.js').Addr | string} addr
	 * @returns {string}
	 */
	hashAt(addr) {
		return this.#doc._hashAt(this.#quill, addr);
	}
	/**
	 * @param {string} name
	 * @param {unknown} value
	 * @returns {import('../core/wasm.js').FieldsSet}
	 */
	set(name, value) {
		return this.#doc._commitField(this.#quill, name, value);
	}
	/**
	 * @param {Record<string, unknown>} fields
	 * @returns {import('../core/wasm.js').FieldsSet}
	 */
	setAll(fields) {
		return this.#doc._commitFields(this.#quill, DOCUMENT_CARD_ADDR, fields);
	}
	/**
	 * @param {import('../core/wasm.js').Addr | string} addr
	 * @param {string} text
	 * @param {import('../core/wasm.js').BaseOptions} [opts]
	 * @returns {import('../core/wasm.js').Receipt}
	 */
	revise(addr, text, opts) {
		return this.#doc._revise(this.#quill, addr, text, opts);
	}
	/**
	 * @param {string} markdown
	 * @param {import('../core/wasm.js').DocumentBaseOptions} [opts]
	 * @returns {import('../core/wasm.js').DocumentRevised}
	 */
	reviseDocument(markdown, opts) {
		return this.#doc._reviseDocument(this.#quill, markdown, opts);
	}
	/**
	 * @param {string} kind
	 * @param {Record<string, unknown>} [fields]
	 * @param {string} [body]
	 * @param {number} [at] insertion index; appends when omitted
	 * @returns {import('../core/wasm.js').Diagnostic[]}
	 */
	addCard(kind, fields, body, at) {
		return this.#doc._addCard(this.#quill, kind, fields, body, at);
	}
	/**
	 * @param {number | string} card the composable card's index or `$id`
	 * @returns {import('../core/wasm.js').Card | undefined}
	 */
	removeCard(card) {
		return this.#doc.removeCard(card);
	}
	/**
	 * @param {number | string} card the composable card's index or `$id`
	 * @returns {CardWriter}
	 */
	card(card) {
		return new CardWriter(this.#quill, this.#doc, card);
	}
}

/**
 * The field a card-relative address names, `undefined` the body.
 * @param {{ field?: string } | string | undefined} addr
 * @returns {string | undefined}
 */
function cardField(addr) {
	if (typeof addr === 'string') return addr;
	rejectUnknownKeys(addr, ['field'], 'card-relative addresses');
	return addr?.field;
}

export class CardWriter {
	#quill;
	#doc;
	#card;
	/**
	 * @param {Quill} quill the schema source
	 * @param {Document} doc the document to mutate, held by reference (not owned)
	 * @param {number | string} card the composable card's index or `$id`
	 */
	constructor(quill, doc, card) {
		requireLocalBind(quill, doc, 'writer.card(card)');
		// An address with no card is the document card's.
		if (card === undefined || card === null) {
			throw quillmarkError(
				'runtime::not_an_index',
				`writer.card(card): expected a card's index or \`$id\`, got ${card}.`,
				'`writer.set` writes the document card.'
			);
		}
		if (typeof card !== 'string' && !(Number.isInteger(card) && card >= 0 && card <= 0xffffffff)) {
			throw quillmarkError(
				'runtime::not_an_index',
				`writer.card(card): expected a card's index or \`$id\`, got ${typeof card === 'number' ? card : typeof card}.`
			);
		}
		this.#quill = quill;
		this.#doc = doc;
		this.#card = card;
	}
	/**
	 * @param {{ field?: string } | string} [addr]
	 * @returns {string}
	 */
	hashAt(addr) {
		return this.#doc._hashAt(this.#quill, { card: this.#card, field: cardField(addr) });
	}
	/**
	 * @param {string} name
	 * @param {unknown} value
	 * @returns {import('../core/wasm.js').FieldsSet}
	 */
	set(name, value) {
		return this.#doc._commitField(this.#quill, { card: this.#card, field: name }, value);
	}
	/**
	 * @param {Record<string, unknown>} fields
	 * @returns {import('../core/wasm.js').FieldsSet}
	 */
	setAll(fields) {
		return this.#doc._commitFields(this.#quill, { card: this.#card }, fields);
	}
	/**
	 * @param {{ field?: string } | string} addr
	 * @param {string} text
	 * @param {import('../core/wasm.js').BaseOptions} [opts]
	 * @returns {import('../core/wasm.js').Receipt}
	 */
	revise(addr, text, opts) {
		return this.#doc._revise(this.#quill, { card: this.#card, field: cardField(addr) }, text, opts);
	}
}

// Patched onto the re-exported `Quill` prototype rather than wrapped, so
// `Quill === CoreQuill` stays true: this only adds a method constructing the
// pure-JS writer, which owns no WASM handle.
/**
 * @this {Quill}
 * @param {Document} doc the document to mutate, held by reference (not owned)
 * @returns {DocumentWriter}
 */
Quill.prototype.writer = function writer(doc) {
	return new DocumentWriter(this, doc);
};

// The transport `Document.getStored` is schema-free, so an unknown field name
// reads back `undefined` rather than as the typo it is. Binding the quill's
// schema lets one `get` interpret by declared type and throw `UnknownField`.

export class DocumentReader {
	#quill;
	#doc;
	/**
	 * @param {Quill} quill the schema source for interpreted reads
	 * @param {Document} doc the document to read, held by reference (not owned)
	 */
	constructor(quill, doc) {
		requireLocalBind(quill, doc, 'quill.reader(doc)');
		this.#quill = quill;
		this.#doc = doc;
	}
	/**
	 * @param {import('../core/wasm.js').Addr | string} addr
	 * @returns {unknown}
	 */
	get(addr) {
		return this.#doc._readerGet(this.#quill, addr);
	}
	/**
	 * @param {import('../core/wasm.js').Addr | string} addr
	 * @returns {import('../core/wasm.js').Content | undefined}
	 */
	getContent(addr) {
		return this.#doc._readerGetContent(this.#quill, addr);
	}
	/**
	 * @param {import('../core/wasm.js').Addr | string} addr
	 * @param {import('../core/wasm.js').PathStep[]} path
	 * @returns {import('../core/wasm.js').Content | undefined}
	 */
	getContentAt(addr, path) {
		return this.#doc._readerGetContentAt(this.#quill, addr, path);
	}
	/**
	 * @param {string} [today] the render date, `YYYY-MM-DD`
	 * @returns {Resolved}
	 */
	resolve(today) {
		return this.#quill._resolve(this.#doc, today);
	}
}

// Patched onto the same re-exported `Quill` prototype as `writer`.
/**
 * @this {Quill}
 * @param {Document} doc the document to read, held by reference (not owned)
 * @returns {DocumentReader}
 */
Quill.prototype.reader = function reader(doc) {
	return new DocumentReader(this, doc);
};
