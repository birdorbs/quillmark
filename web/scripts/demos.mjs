// Opens every document of the site's demos as the page does, over the installed `@quillmark/wasm`,
// and fails on an error or a warning. The build does not run the demos, which mount in the browser.

import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { Engine, init } from '@quillmark/wasm';
import { createServer } from 'vite';

const { Quill } = await init();
const server = await createServer({
	root: fileURLToPath(new URL('..', import.meta.url)),
	configFile: false,
	logLevel: 'error',
	optimizeDeps: { noDiscovery: true },
	server: { middlewareMode: true, ws: false }
});
// `tree` fetches an asset by the URL Vite serves it at, which for a file outside the root is its path under `/@fs`.
globalThis.fetch = async (url) => new Response(await readFile(String(url).replace(/^\/@fs/, '')));

let failed = false;
try {
	const { documents } = await server.ssrLoadModule('/src/demo/documents.ts');
	const { tree } = await server.ssrLoadModule('/src/demo/tree.ts');
	const engine = new Engine();
	for (const { name, files, assets, markdown } of documents) {
		try {
			const quill = Quill.fromTree(await tree(files, assets));
			const doc = quill.parse(markdown);
			const session = await engine.open(quill, doc);
			const [pdf] = session.render({ format: 'pdf' }).artifacts;
			const warnings = [...doc.warnings, ...quill.validate(doc), ...session.warnings];
			if (!pdf.bytes.length) throw new Error('no PDF');
			if (warnings.length) throw new Error(warnings.map((w) => `${w.code}: ${w.message}`).join('\n'));
			console.log(`ok ${name}`);
		} catch (err) {
			failed = true;
			console.error(`FAILED ${name}: ${err.message}`);
		}
	}
	if (!documents.length) throw new Error('no demo documents');
} finally {
	await server.close();
}
process.exit(failed ? 1 : 0);
