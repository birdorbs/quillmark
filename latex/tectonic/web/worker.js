// The Worker a LaTeX quill compiles in: the backend's build behind
// `@quillmark/wasm`'s own protocol.
import * as build from './pkg/quillmark_latex_tectonic.js'
import { serve } from '@quillmark/wasm/worker-host'
import { Bundle, engine } from './tectonic.js'

let typeset

serve(self, {
	...build,
	async default({ module_or_path, assets }) {
		const [module, bundle] = await Promise.all([
			WebAssembly.compileStreaming(fetch(assets.tectonic)),
			Bundle.open(assets.bundle),
			build.default({ module_or_path }),
		])
		typeset = engine(module, bundle)
	},
	Engine: function () {
		return build.latexEngine(typeset)
	},
})
