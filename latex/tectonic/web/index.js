/**
 * The `latex` backend, for `new WorkerEngine({ backends: [latex(..)] })`.
 *
 * @param {object} at addresses the host serves, absolute or relative to the page
 * @param {string | URL} at.tectonic Tectonic's WASI module
 * @param {string | URL} at.bundle the directory of TeX files, ending in `/`
 * @returns {import('@quillmark/wasm').WorkerBackend}
 */
export function latex({ tectonic, bundle }) {
	const from = (address) => new URL(address, document.baseURI).href
	return {
		id: 'latex',
		formats: ['pdf', 'png'],
		worker: () => new Worker(new URL('./worker.js', import.meta.url), { type: 'module' }),
		wasm: new URL('./pkg/quillmark_latex_tectonic_bg.wasm', import.meta.url).href,
		assets: { tectonic: from(tectonic), bundle: from(bundle) },
	}
}
