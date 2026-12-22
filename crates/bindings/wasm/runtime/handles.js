import { Quill, Document } from '../core/wasm.js';
import { quillmarkError } from './shared.js';

// These checks deliver the ERROR, not the rejection, at the seams that cross
// into backend memory as DATA — `Engine` and `LiveSession.update` — where a
// foreign handle would otherwise work silently at the price of a whole-document
// round trip and a per-copy split of the quill clone cache, and at the four
// writer/reader binds, whose constructors hold both handles. A method declaring
// a reference parameter needs none of this: wasm-bindgen's own `_assertClass`
// refuses a foreign class there.

/** Per class: the diagnostic for a value that is not one of THIS copy's handles. */
const HANDLE_KINDS = {
	Quill: {
		code: 'runtime::not_a_quill',
		hint: 'Pass a Quill built by Quill.fromTree. A Quill from another copy of @quillmark/wasm is refused too — each copy is its own WASM linear memory and its own class — so run `npm ls @quillmark/wasm` and dedupe to one.'
	},
	Document: {
		code: 'runtime::not_a_document',
		hint: 'Pass a Document built by Document.parse / fromStored or quill.seedDocument / emptyDocument / fromAuthoring. A Document from another copy of @quillmark/wasm is refused too — each copy is its own WASM linear memory and its own class — so run `npm ls @quillmark/wasm` and dedupe to one.'
	}
};

/**
 * The rejection for a value that is not one of this copy's handles.
 * @param {unknown} value
 * @param {string} method
 * @param {'Quill' | 'Document'} className
 * @returns {Error & { diagnostics: import('../core/wasm.js').Diagnostic[] }}
 */
function notLocal(value, method, className) {
	const { code, hint } = HANDLE_KINDS[className];
	return quillmarkError(
		code,
		`${method}: expected a ${className}, got ${value === null ? 'null' : typeof value}.`,
		hint
	);
}

/**
 * Throw unless `doc` is THIS copy's `Document`.
 * @param {unknown} doc
 * @param {string} method
 * @returns {void}
 */
export function requireLocalDoc(doc, method) {
	if (doc instanceof Document) return;
	throw notLocal(doc, method, 'Document');
}

/**
 * Throw unless `quill` is THIS copy's `Quill`.
 * @param {unknown} quill
 * @param {string} method
 * @returns {void}
 */
export function requireLocalQuill(quill, method) {
	if (quill instanceof Quill) return;
	throw notLocal(quill, method, 'Quill');
}

/**
 * Throw unless `quill` and `doc` are both THIS copy's.
 * @param {unknown} quill
 * @param {unknown} doc
 * @param {string} method
 * @returns {void}
 */
export function requireLocalBind(quill, doc, method) {
	requireLocalQuill(quill, method);
	requireLocalDoc(doc, method);
}
