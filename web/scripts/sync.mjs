// Lays the site's pages in src/content/docs, where Starlight reads them: the pages under
// ../docs, less the migration guides, then the pages under ./pages. A page's relative link
// to another file under docs/ is written as the path the site serves it at, so one link
// works on GitHub and on the site; nothing else in a page changes. The logos, the
// Quill.yaml schema and @quillmark/fonts' TeX Gyre faces, which the Typst to Word converter
// fetches when a document names them, go to public/. What this lays is never committed.

import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, posix, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..');
const DOCS = join(WEB, '..', 'docs');
const OUT = join(WEB, 'src/content/docs');
const STATIC = ['assets', 'schemas'];
const TEXGYRE = join(WEB, 'public/fonts/texgyre');
/** The directory of docs/ the site leaves on GitHub, where links into it go. */
const OFF_SITE = 'migrations';
const GITHUB = 'https://github.com/birdorbs/quillmark/blob/main/docs/';

function walk(dir, out = []) {
	for (const name of readdirSync(dir).sort()) {
		const at = join(dir, name);
		if (statSync(at).isDirectory()) walk(at, out);
		else out.push(at);
	}
	return out;
}

function links(src, rel) {
	const here = posix.dirname(rel);
	return src.replace(/\]\((?![a-z][a-z0-9+.-]*:|[#/])([^)\s#]+)(#[^)\s]*)?\)/gi, (whole, target, hash = '') => {
		const at = posix.normalize(posix.join(here, target));
		if (at.startsWith('..')) return whole;
		if (at.startsWith(OFF_SITE + '/')) return `](${GITHUB}${at}${hash})`;
		if (!/\.mdx?$/.test(at)) return `](/${at}${hash})`;
		return `](/${at.replace(/(^|\/)index\.mdx?$/, '$1').replace(/\.mdx?$/, '/')}${hash})`;
	});
}

rmSync(OUT, { recursive: true, force: true });
for (const file of walk(DOCS)) {
	const rel = relative(DOCS, file).split('\\').join('/');
	if (!/\.mdx?$/.test(rel) || [...STATIC, OFF_SITE].includes(rel.split('/')[0])) continue;
	const out = join(OUT, rel);
	mkdirSync(dirname(out), { recursive: true });
	writeFileSync(out, links(readFileSync(file, 'utf8'), rel));
}
cpSync(join(WEB, 'pages'), OUT, { recursive: true });

for (const dir of STATIC) {
	rmSync(join(WEB, 'public', dir), { recursive: true, force: true });
	cpSync(join(DOCS, dir), join(WEB, 'public', dir), { recursive: true, filter: (at) => !at.endsWith('.md') });
}

rmSync(TEXGYRE, { recursive: true, force: true });
cpSync(fileURLToPath(new URL('texgyre/', import.meta.resolve('@quillmark/fonts/manifest.json'))), TEXGYRE, { recursive: true });
