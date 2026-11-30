// Lays the site's content: every page under ../docs, rewritten from the python-markdown
// dialect it is authored in (snippet includes, `!!!` admonitions, `===` tabs, relative `.md`
// links) to what Starlight reads, then the pages under ./pages, copied as they are.
// The output, src/content/docs and the copied public files, is build input and never
// committed.

import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, posix, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..');
const REPO = join(WEB, '..');
const DOCS = join(REPO, 'docs');
const OUT = join(WEB, 'src/content/docs');

/** Heading ids python-markdown mints that the site's slugger spells another way. */
const ANCHORS = {
	'#a-column-zero-always-opens-a-card-yaml-block': '#a-column-zero--always-opens-a-card-yaml-block',
	'#title_1': '#title-1'
};
/** A directory of docs/ the site leaves on GitHub, where links into it go. */
const OFF_SITE = 'migrations/';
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
		if (at.startsWith(OFF_SITE)) return `](https://github.com/birdorbs/quillmark/blob/main/docs/${at}${hash})`;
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

rmSync(OUT, { recursive: true, force: true });
for (const file of walk(DOCS)) {
	const rel = relative(DOCS, file);
	if (!rel.endsWith('.md') || rel.startsWith('assets') || rel.startsWith(OFF_SITE)) continue;
	page(file);
}
cpSync(join(WEB, 'pages'), OUT, { recursive: true });

for (const dir of ['assets', 'schemas']) {
	rmSync(join(WEB, 'public', dir), { recursive: true, force: true });
	cpSync(join(DOCS, dir), join(WEB, 'public', dir), { recursive: true, filter: (at) => !at.endsWith('.md') });
}
