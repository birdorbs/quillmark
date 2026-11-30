// Lays the site's content: every page under ../docs, rewritten from the MkDocs dialect it
// is authored in to what Starlight reads, then the pages under ./pages, copied as they are.
// The output, src/content/docs and the copied public files, is build input and never
// committed.

import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, posix, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..');
const REPO = join(WEB, '..');
const DOCS = join(REPO, 'docs');
const OUT = join(WEB, 'src/content/docs');

/** Pages the site writes itself, under ./pages, in place of the MkDocs one. */
const REPLACED = new Set(['index.md']);
/** Heading ids python-markdown mints that the site's slugger spells another way. */
const ANCHORS = {
	'#a-column-zero-always-opens-a-card-yaml-block': '#a-column-zero--always-opens-a-card-yaml-block',
	'#title_1': '#title-1'
};
const ADMONITION = { note: 'note', info: 'note', example: 'note', tip: 'tip', warning: 'caution', danger: 'danger' };

function walk(dir, out = []) {
	for (const name of readdirSync(dir).sort()) {
		const at = join(dir, name);
		if (statSync(at).isDirectory()) walk(at, out);
		else out.push(at);
	}
	return out;
}

/** `--8<-- "path"` and `--8<-- "path:section"`, resolved from the repository root. */
function include(src) {
	return src.replace(/^([ \t]*)--8<-- "([^":]+)(?::([\w-]+))?"[ \t]*$/gm, (_, indent, path, section) => {
		let text = readFileSync(join(REPO, path), 'utf8');
		if (section) {
			const m = new RegExp(`\\[start:${section}\\][^\\n]*\\n([\\s\\S]*?)\\n[^\\n]*\\[end:${section}\\]`).exec(text);
			if (!m) throw new Error(`${path}: no section "${section}"`);
			text = m[1];
		}
		return text
			.replace(/\n$/, '')
			.split('\n')
			.map((line) => (line ? indent + line : line))
			.join('\n');
	});
}

/** The lines indented under an opener at `indent`, dedented by four, and the index after them. */
function block(lines, from, indent) {
	const body = [];
	let i = from;
	for (; i < lines.length; i++) {
		const line = lines[i];
		if (line.trim() === '') body.push('');
		else if (line.startsWith(indent + '    ')) body.push(line.slice(indent.length + 4));
		else break;
	}
	while (body.at(-1) === '') body.pop();
	while (body[0] === '') body.shift();
	return { body, next: i };
}

/** Admonitions, collapsibles and content tabs. Answers the text and whether it now needs MDX. */
function directives(src) {
	const lines = src.split('\n');
	const out = [];
	let mdx = false;
	let fence = null;
	for (let i = 0; i < lines.length; ) {
		const line = lines[i];
		const fenced = /^\s*(`{3,}|~{3,})/.exec(line);
		if (fenced && !fence) fence = fenced[1][0];
		else if (fenced && fence === fenced[1][0]) fence = null;
		const m = fence ? null : /^(\s*)(!!!|\?\?\?\+?|===) (?:(\w+) )?"([^"]*)"\s*$/.exec(line);
		if (!m) {
			out.push(line);
			i++;
			continue;
		}
		const [, indent, kind, type, title] = m;
		if (kind === '===') {
			out.push(`${indent}<Tabs syncKey="surface">`);
			while (i < lines.length) {
				const tab = /^(\s*)=== "([^"]*)"\s*$/.exec(lines[i]);
				if (!tab || tab[1] !== indent) break;
				const { body, next } = block(lines, i + 1, indent);
				out.push(`${indent}<TabItem label="${tab[2]}">`, '', ...directives(body.join('\n')).text.split('\n').map((l) => (l ? indent + l : l)), '', `${indent}</TabItem>`);
				i = next;
			}
			out.push(`${indent}</Tabs>`, '');
			mdx = true;
			continue;
		}
		const { body, next } = block(lines, i + 1, indent);
		const inner = directives(body.join('\n'));
		mdx ||= inner.mdx;
		const text = inner.text.split('\n').map((l) => (l ? indent + l : l));
		if (kind === '!!!') out.push(`${indent}:::${ADMONITION[type] ?? 'note'}[${title}]`, ...text, `${indent}:::`, '');
		else out.push(`${indent}<details>`, `${indent}<summary>${title}</summary>`, '', ...text, '', `${indent}</details>`, '');
		i = next;
	}
	return { text: out.join('\n'), mdx };
}

/** A relative link to a page or a file under docs/, as the site path it is served at. */
function links(src, rel) {
	const here = posix.dirname(rel);
	src = src.replace(/\]\(([^)\s#]*)(#[^)\s]+)\)/g, (whole, target, hash) => (ANCHORS[hash] ? `](${target}${ANCHORS[hash]})` : whole));
	return src.replace(/\]\((?!https?:|mailto:|#|\/)([^)\s#]+)(#[^)\s]*)?\)/g, (whole, target, hash = '') => {
		const at = posix.normalize(posix.join(here, target));
		if (at.startsWith('..')) return whole;
		if (!at.endsWith('.md')) return `](/${at}${hash})`;
		const page = at.replace(/(^|\/)index\.md$/, '$1').replace(/\.md$/, '/');
		return `](/${page}${hash})`;
	});
}

function page(file) {
	const rel = relative(DOCS, file).split('\\').join('/');
	let src = include(readFileSync(file, 'utf8'));
	let front = '';
	const fm = /^---\n([\s\S]*?)\n---\n/.exec(src);
	if (fm) {
		front = fm[1] + '\n';
		src = src.slice(fm[0].length);
	}
	const h1 = /^# (.+)\n/m.exec(src);
	if (!h1) throw new Error(`docs/${rel}: no title`);
	src = src.slice(0, h1.index) + src.slice(h1.index + h1[0].length);
	const slug = rel.replace(/(^|\/)index\.md$/, '$1').replace(/\.md$/, '').replace(/\/$/, '');
	front = `title: ${JSON.stringify(h1[1].replaceAll('`', ''))}\nslug: ${JSON.stringify(slug)}\neditUrl: ${JSON.stringify(`https://github.com/birdorbs/quillmark/edit/main/docs/${rel}`)}\n${front}`;
	const { text, mdx } = directives(links(src, rel));
	const body = mdx ? `import { Tabs, TabItem } from '@astrojs/starlight/components';\n\n${text.replace(/<!--([\s\S]*?)-->/g, '{/*$1*/}')}` : text;
	const out = join(OUT, mdx ? rel.replace(/\.md$/, '.mdx') : rel);
	mkdirSync(dirname(out), { recursive: true });
	writeFileSync(out, `---\n${front}---\n\n${body.replace(/^\n+/, '')}`);
}

/**
 * Pages taken from a README: the published npm packages under node_modules, at the version
 * the site installs, and the two bindings in this repository. `file` is the page's source,
 * `source` the directory it sits in on GitHub, where every link this table does not place
 * goes.
 */
const JS = 'https://github.com/birdorbs/quillmark-js';
const ENGINE = 'https://github.com/birdorbs/quillmark';
const READMES = [
	{ slug: 'embed/svelte', title: '@quillmark/svelte', pkg: '@quillmark/svelte', file: 'README.md', source: `${JS}/blob/main/packages/svelte`, description: 'The quillmark form editor and live page preview as Svelte components: sessions, the workspace, review, fonts and the caret bridge.' },
	{ slug: 'embed/theming', title: 'Theming', pkg: '@quillmark/svelte', file: 'THEMING.md', source: `${JS}/blob/main/packages/svelte`, description: 'Style the quillmark editor and preview: the preset stylesheet, the --qm-* dials, colour schemes and what a stylesheet may aim at.' },
	{ slug: 'embed/customizing', title: 'Customizing', pkg: '@quillmark/svelte', file: 'CUSTOMIZING.md', source: `${JS}/blob/main/packages/svelte`, description: 'What an app can change about the quillmark editor and preview without forking them, and what is closed on purpose.' },
	{ slug: 'embed/quivers', title: '@quillmark/quiver', pkg: '@quillmark/quiver', file: 'README.md', source: `${JS}/blob/main/packages/quiver`, description: 'Load and build collections of quills in Node and the browser with @quillmark/quiver.' },
	{ slug: 'embed/fonts', title: '@quillmark/fonts', pkg: '@quillmark/fonts', file: 'README.md', source: `${JS}/blob/main/packages/fonts`, description: 'The font suite every quillmark client hands its engine, so a family a document names sets the same way everywhere.' },
	{ slug: 'embed/collab', title: '@quillmark/collab', pkg: '@quillmark/collab', file: 'README.md', source: `${JS}/blob/main/packages/collab`, description: 'Live collaborative editing of quillmark documents over Yjs with @quillmark/collab.' },
	{ slug: 'quills/quillkit-reference', title: 'quillkit Reference', pkg: 'quillkit', file: 'README.md', source: `${JS}/blob/main/packages/quillkit`, description: 'Every quillkit verb and flag: starting a quiver, the gate, studio, building and deploying.' },
	{ slug: 'integration/javascript', title: 'JavaScript API', repo: 'crates/bindings/wasm/README.md', source: `${ENGINE}/blob/main/crates/bindings/wasm`, description: 'The @quillmark/wasm API for browsers and Node: Engine, Quill, Document, typed writers, sessions, canvas preview and errors.' },
	{ slug: 'integration/python', title: 'Python API', repo: 'crates/bindings/python/README.md', source: `${ENGINE}/blob/main/crates/bindings/python`, description: 'The quillmark Python package: Engine, Quill, Document, the typed writer and reader, and the error contract.' }
];

/** Sections a README carries for its repository, which the site leaves out. */
const DROPPED = new Set(['Development', 'Build', 'Test', 'License', 'Changelog']);

function readme(entry) {
	const at = entry.pkg ? join(WEB, 'node_modules', entry.pkg, entry.file) : join(REPO, entry.repo);
	const version = entry.pkg ? JSON.parse(readFileSync(join(WEB, 'node_modules', entry.pkg, 'package.json'), 'utf8')).version : null;
	let src = readFileSync(at, 'utf8');
	const h1 = /^# .+\n/m.exec(src);
	if (!h1) throw new Error(`${at}: no title`);
	src = src.slice(h1.index + h1[0].length);

	const kept = [];
	let dropping = false;
	let fence = null;
	for (const line of src.split('\n')) {
		const fenced = /^\s*(`{3,}|~{3,})/.exec(line);
		if (fenced && !fence) fence = fenced[1][0];
		else if (fenced && fence === fenced[1][0]) fence = null;
		const h2 = fence ? null : /^## (.+)$/.exec(line);
		if (h2) dropping = DROPPED.has(h2[1].trim());
		if (!dropping) kept.push(line);
	}
	src = kept.join('\n');

	const dir = entry.source.replace(/^.*\/blob\/main\//, '');
	const placed = (path) => READMES.find((e) => `${e.source.replace(/^.*\/blob\/main\//, '')}/${e.file ?? 'README.md'}` === path && e.source.startsWith(entry.source.split('/blob/')[0]));
	src = src.replace(/\]\((?!https?:|mailto:|#)([^)\s#]*)(#[^)\s]*)?\)/g, (_, target, hash = '') => {
		const path = posix.normalize(posix.join(dir, target));
		const page = placed(path) ?? placed(`${path}/README.md`);
		if (page) return `](/${page.slug}/${hash === '#readme' ? '' : hash})`;
		const repo = entry.source.split('/blob/')[0];
		return path === '.' ? `](${repo}${hash})` : `](${repo}/blob/main/${path}${hash})`;
	});

	const from = entry.pkg ? `This page is the README of \`${entry.pkg}\` ${version}, the release this site runs.` : '';
	const front = `title: ${JSON.stringify(entry.title)}\nslug: ${JSON.stringify(entry.slug)}\neditUrl: ${JSON.stringify(`${entry.source.replace('/blob/', '/edit/')}/${entry.file ?? 'README.md'}`)}\ndescription: ${JSON.stringify(entry.description)}\n`;
	const out = join(OUT, `${entry.slug}.md`);
	mkdirSync(dirname(out), { recursive: true });
	writeFileSync(out, `---\n${front}---\n\n${from ? from + '\n\n' : ''}${src.replace(/^\n+/, '')}`);
}

rmSync(OUT, { recursive: true, force: true });
for (const file of walk(DOCS)) {
	const rel = relative(DOCS, file);
	if (!rel.endsWith('.md') || rel.startsWith('assets') || REPLACED.has(rel)) continue;
	page(file);
}
for (const entry of READMES) readme(entry);
cpSync(join(WEB, 'pages'), OUT, { recursive: true });

for (const dir of ['assets', 'schemas']) {
	rmSync(join(WEB, 'public', dir), { recursive: true, force: true });
	cpSync(join(DOCS, dir), join(WEB, 'public', dir), { recursive: true, filter: (at) => !at.endsWith('.md') });
}
