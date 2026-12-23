// The page over a local module and bundle, named as the native tests name them.
import { createReadStream, statSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join, normalize } from 'node:path'

const { QUILLMARK_TECTONIC: module, QUILLMARK_TEX_BUNDLE: bundle, PORT = '8912' } = process.env
if (!module || !bundle) throw new Error('set QUILLMARK_TECTONIC and QUILLMARK_TEX_BUNDLE')
const here = import.meta.dirname
const quills = join(here, '../quills')
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json' }

function locate(path) {
	if (path === '/') return join(here, 'index.html')
	if (path === '/tectonic.wasm') return module
	if (path === '/quill.md') return join(quills, 'status_report.md')
	if (path.startsWith('/quill/')) return join(quills, 'status_report', path.slice(7))
	if (path.startsWith('/bundle/')) return join(bundle, path.slice(8))
	return join(here, path)
}

createServer((request, response) => {
	const file = locate(normalize(decodeURIComponent(new URL(request.url, 'http://localhost').pathname)))
	const stat = statSync(file, { throwIfNoEntry: false })
	if (!stat?.isFile()) return response.writeHead(404).end()
	response.writeHead(200, {
		'content-type': types[extname(file)] ?? 'application/octet-stream',
		'content-length': stat.size,
	})
	createReadStream(file).pipe(response)
}).listen(Number(PORT), '127.0.0.1', () => console.log(`http://127.0.0.1:${PORT}`))
