// The app, and the engine's files as a host would serve them: Tectonic's module
// and the TeX bundle, named as the native tests name them.
import { createReadStream, statSync } from 'node:fs'
import { join, normalize } from 'node:path'

const { QUILLMARK_TECTONIC: tectonic, QUILLMARK_TEX_BUNDLE: bundle } = process.env
if (!tectonic || !bundle) throw new Error('set QUILLMARK_TECTONIC and QUILLMARK_TEX_BUNDLE')

function files(request, response, next) {
	const path = normalize(decodeURIComponent(new URL(request.url, 'http://localhost').pathname))
	const file = path === '/tectonic.wasm' ? tectonic : path.startsWith('/bundle/') ? join(bundle, path.slice(8)) : undefined
	if (!file) return next()
	const stat = statSync(file, { throwIfNoEntry: false })
	if (!stat?.isFile()) return response.writeHead(404).end()
	response.writeHead(200, {
		'content-type': path.endsWith('.wasm') ? 'application/wasm' : 'application/octet-stream',
		'content-length': stat.size,
		'cache-control': 'max-age=3600',
	})
	createReadStream(file).pipe(response)
}

const serve = ({ middlewares }) => void middlewares.use(files)

export default {
	build: { target: 'esnext' },
	optimizeDeps: { exclude: ['@quillmark/wasm', 'quillmark-latex'] },
	server: { fs: { allow: ['../../../..'] } },
	plugins: [{ name: 'tex-files', configureServer: serve, configurePreviewServer: serve }],
}
