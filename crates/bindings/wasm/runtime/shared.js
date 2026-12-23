// What the page's `Engine` and the render worker both run: neither the core
// build nor the render build is imported here, so each side pulls in only its own.

import { toModuleSource } from '#quillmark-env';

/**
 * What each backend in the render build emits. Each list mirrors that backend's
 * Rust `SUPPORTED_FORMATS`, pinned by a `runtime.test.js` drift guard that
 * renders once and compares.
 * @type {Record<string, import('./runtime.d.ts').OutputFormat[]>}
 */
export const BUILT_IN_FORMATS = {
	typst: ['pdf', 'svg', 'png', 'docx'], // crates/backends/typst/src/lib.rs
	acroform: ['pdf'] // crates/backends/acroform/src/lib.rs
};

/**
 * Build a `QuillmarkError` JS-side: a real `Error` carrying `diagnostics`, the
 * shape `isQuillmarkError` narrows and the shape Rust's `WasmError::to_js_value`
 * produces. Errors raised by this hand-written layer belong to the same contract
 * as the ones raised across the WASM boundary.
 * @param {string} code
 * @param {string} message
 * @param {string} hint
 * @returns {Error & { diagnostics: import('../core/wasm.js').Diagnostic[] }}
 */
export function quillmarkError(code, message, hint) {
	const err = /** @type {any} */ (new Error(message));
	err.diagnostics = [{ severity: 'error', code, message, hint }];
	return err;
}

/**
 * Throw unless `value` is a string. Both builds' glue calls it on each string
 * argument before copying it into WASM memory (`scripts/build-wasm.sh`).
 * @param {unknown} value
 * @returns {void}
 */
export function requireString(value) {
	if (typeof value === 'string') return;
	const got = value === null || value === undefined ? String(value) : value.constructor?.name;
	throw quillmarkError(
		'runtime::not_a_string',
		`Expected a string, got ${got ?? typeof value}.`,
		value instanceof Date
			? 'A date is passed as `YYYY-MM-DD`.'
			: 'The stack names the call that took it.'
	);
}

/**
 * The throw core raises for a backend id nothing registers.
 * @param {string} backendId
 * @param {string[]} known
 */
export function backendNotFound(backendId, known) {
	return quillmarkError(
		'engine::backend_not_found',
		`Engine: backend '${backendId}' not registered or not enabled.`,
		`Available backends: ${known.join(', ') || '(none)'}`
	);
}

/**
 * build module → the trap it raised. A build is one instance per realm and its
 * state is undefined after a trap, so every later call into it rethrows the
 * trap instead of running, whichever `Engine` or session makes it.
 * @type {WeakMap<object, Error>}
 */
const trappedBuilds = new WeakMap();

/**
 * Throw the trap `mod` raised, if it has.
 * @param {object} mod
 */
export function requireUntrapped(mod) {
	const trap = trappedBuilds.get(mod);
	if (trap) throw trap;
}

/**
 * `err` as `runtime::backend_trapped` when it is a `WebAssembly.RuntimeError`,
 * or a `RangeError` (V8, JavaScriptCore) or `InternalError` (SpiderMonkey) for
 * stack or memory exhaustion, which those engines raise for native stack
 * overflow inside wasm, latching `mod` as trapped; else unchanged.
 * @param {unknown} err
 * @param {object} mod the build the call ran in
 * @returns {unknown}
 */
export function backendTrap(err, mod) {
	const exhausted =
		(err instanceof RangeError || (err instanceof Error && err.name === 'InternalError')) &&
		/Maximum call stack|stack overflow|too much recursion|out of memory/i.test(err.message);
	if (!(err instanceof WebAssembly.RuntimeError) && !exhausted) return err;
	const trap = Object.assign(
		quillmarkError(
			'runtime::backend_trapped',
			`The backend build trapped (${err.message}); its state is now undefined.`,
			'A render ran out of memory or stack, or panicked. Discard the realm before rendering again: terminate the Worker or restart the process. For untrusted input, cap the document size.'
		),
		{ cause: err }
	);
	trappedBuilds.set(mod, trap);
	return trap;
}

/**
 * Run `fn` on a transient clone of `docJson` in `mod`'s memory, then free it. A
 * call that throws can leave the clone borrowed, so its `free()` throws too, and
 * the error in flight is the one that propagates.
 * @param {any} mod
 * @param {string} docJson
 * @param {(doc: any) => any} fn
 * @returns {any}
 */
export function withDocClone(mod, docJson, fn) {
	const backendDoc = mod.Document.fromStored(docJson);
	let result;
	try {
		result = fn(backendDoc);
	} catch (err) {
		try {
			backendDoc.free();
		} catch {}
		throw err;
	}
	backendDoc.free();
	return result;
}

/**
 * Throw on options that are not a plain object, or on a key of them, or of a
 * null-prototype object they inherit from, outside `known`. The JS twin of the
 * binding's `reject_unknown_keys`, in the uncoded shape it throws: a misspelled
 * optional key would otherwise read as absent, and a read reaches a key up the
 * prototype chain that no own-key walk sees.
 * @param {unknown} options
 * @param {string[]} known
 * @param {string} what the options' name, for the message
 * @returns {void}
 */
export function rejectUnknownKeys(options, known, what) {
	if (options == null) return;
	let message;
	try {
		message = unknownKeyRefusal(options, known, what);
	} catch (e) {
		const cause = e instanceof Error ? e.message : String(e);
		message = `${what} must be a plain object, not one whose read throws: ${cause}`;
	}
	if (message === undefined) return;
	const err = /** @type {any} */ (new Error(message));
	err.diagnostics = [{ severity: 'error', message }];
	throw err;
}

/**
 * The refusal `rejectUnknownKeys` throws, if any. A `Proxy` trap may throw.
 * @param {unknown} options
 * @param {string[]} known
 * @param {string} what
 * @returns {string | undefined}
 */
function unknownKeyRefusal(options, known, what) {
	const proto = Object.getPrototypeOf(options);
	if (proto !== null && Object.getPrototypeOf(proto) !== null) {
		const passed =
			options instanceof Map
				? 'a `Map`'
				: typeof options === 'object'
					? 'one inheriting from another object'
					: `a ${typeof options}`;
		return `${what} must be a plain object, not ${passed}`;
	}
	const keys = Object.getOwnPropertyNames(options);
	if (proto !== null) {
		const builtin = Object.getOwnPropertyNames(Object.prototype);
		keys.push(...Object.getOwnPropertyNames(proto).filter((k) => !builtin.includes(k)));
	}
	const key = keys.find((k) => !known.includes(k));
	if (key === undefined) return undefined;
	return `${what} have unknown key \`${key}\`; ${what} take only \`${known.join('`, `')}\``;
}

/**
 * Build a `load` thunk: dynamic-import a backend build, then instantiate it.
 *
 * Under `--target web` a freshly imported build is inert, so instantiation is
 * part of loading. Memoized at MODULE scope, not per `Engine`: two engines
 * issuing their first render concurrently must share one instantiation, and the
 * generated entry's own `wasm !== undefined` guard only catches a call arriving
 * after one finished, not one already in flight.
 *
 * @param {string} id the build's name, for the failure message
 * @param {() => Promise<any>} importThunk the dynamic `import()`
 * @param {() => URL} wasmUrl the build's binary, resolved at call time
 * @param {Record<string, string>} [assets] the addresses of what else the build reads
 * @returns {() => Promise<any>} resolves to a ready-to-use module
 */
export function backendLoad(id, importThunk, wasmUrl, assets) {
	/** @type {Promise<any> | undefined} */
	let loaded;
	return () =>
		(loaded ??= (async () => {
			const mod = await importThunk();
			await mod.default({ module_or_path: await toModuleSource(wasmUrl()), ...(assets && { assets }) });
			return mod;
		})().catch((cause) => {
			// Self-heal, as core's `init` does.
			loaded = undefined;
			throw Object.assign(
				quillmarkError(
					'runtime::backend_load_failed',
					`Engine: could not load the '${id}' build: ${
						/** @type {any} */ (cause)?.message ?? cause
					}`,
					'The build ships beside the package files; check the network tab for a 404 or an HTML response.'
				),
				{ cause }
			);
		}));
}
