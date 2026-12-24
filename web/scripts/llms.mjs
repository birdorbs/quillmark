// Writes the agent entry points into dist/: llms.txt, an index of every page with its
// description and size, one llms-<topic>.txt per topic, and llms-full.txt with every page. It reads the pages scripts/sync.mjs laid in
// src/content/docs and flattens their MDX into plain Markdown: imports, images and layout tags go,
// a tab becomes a bold label, an aside a bold lead, a link card a list item, a `<Code>` of
// a demo file that file's fenced text, and a site path an absolute URL. A page no topic
// lists, or a topic file past LIMIT characters, fails the build.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = 'https://quillmark.dev';
const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const pages = fileURLToPath(new URL('../src/content/docs/', import.meta.url));
const demo = new URL('../../crates/fixtures/resources/quills/invoice/0.1.0/', import.meta.url);
const demoFiles = { quillYaml: 'Quill.yaml', plate: 'plate.typ' };
const LIMIT = 60_000;

const topics = [
	{
		name: 'start',
		title: 'Start',
		pages: ['', 'getting-started/quickstart', 'getting-started/why', 'getting-started/concepts', 'typst-to-word']
	},
	{
		name: 'quills',
		title: 'Build a quill',
		pages: ['quills/creating-quills', 'quills/claude-code', 'quills/wrapping-typst-templates', 'quills/acroform-backend', 'quills/versioning']
	},
	{
		name: 'reference',
		title: 'Quill and document reference',
		pages: ['quills/quill-yaml-reference', 'quills/typst-backend', 'authoring/markdown-syntax']
	},
	{ name: 'app', title: 'Quillmark App', pages: ['app', 'app/deploy', 'app/api', 'app/config'] },
	{
		name: 'code',
		title: 'Use it from code',
		pages: ['integration', 'integration/llm', 'embed/editor', 'integration/operations']
	}
];

const absolute = (href) => (href.startsWith('/') ? site + href : href);
const attr = (tag, name) => tag.match(new RegExp(`${name}="([^"]*)"`))?.[1];
const kilo = (n) => `${Math.round(n / 100) / 10}k`;

function clean(text) {
	const out = [];
	let fence = null;
	let indent = '';
	for (const line of text.split('\n')) {
		const [, lead = '', marker] = line.match(/^(\s*)(`{3,}|~{3,})/) ?? [];
		if (fence) {
			out.push(line.startsWith(indent) ? line.slice(indent.length) : line);
			if (marker && marker[0] === fence[0] && marker.length >= fence.length) fence = null;
			continue;
		}
		if (marker) {
			fence = marker;
			indent = lead;
			out.push(line.slice(lead.length));
			continue;
		}
		const t = line.trim();
		if (/^import .* from '[^']*';?$/.test(t)) continue;
		if (/^<\/?(Tabs|CardGrid|div|img)\b[^>]*>$/.test(t) || t === '</TabItem>') continue;
		if (/^<InvoiceDemo\b.*\/>$/.test(t)) {
			out.push('(A live demo runs here: the invoice in the live editor, beside its page.)');
			continue;
		}
		if (t.startsWith('<TabItem ')) {
			out.push('', `**${attr(t, 'label')}**`, '');
			continue;
		}
		if (t.startsWith('<LinkCard ')) {
			const description = attr(t, 'description');
			out.push(`- [${attr(t, 'title')}](${absolute(attr(t, 'href'))})${description ? `: ${description}` : ''}`);
			continue;
		}
		if (t.startsWith('<Code ')) {
			const name = demoFiles[t.match(/code=\{(\w+)\}/)?.[1]];
			if (!name) throw new Error(`llms: no demo file for ${t}`);
			const body = readFileSync(new URL(name, demo), 'utf8').trimEnd();
			out.push(`${name}:`, '', '```' + (attr(t, 'lang') ?? ''), body, '```', '');
			continue;
		}
		const aside = t.match(/^:::(note|tip|caution|danger)(?:\[(.*)\])?$/);
		if (aside) {
			out.push(`**${aside[2] ?? aside[1][0].toUpperCase() + aside[1].slice(1)}:**`);
			continue;
		}
		if (t === ':::') continue;
		out.push(line.replace(/\]\((\/[^)]*)\)/g, `](${site}$1)`));
	}
	return out.join('\n').replace(/\n{3,}/g, '\n\n');
}

function walk(dir, out = []) {
	for (const name of readdirSync(dir).sort()) {
		const at = join(dir, name);
		if (statSync(at).isDirectory()) walk(at, out);
		else if (/\.mdx?$/.test(name)) out.push(at);
	}
	return out;
}

function unquote(value) {
	const v = value.trim();
	if (v.startsWith("'")) return v.slice(1, -1).replaceAll("''", "'");
	if (v.startsWith('"')) return JSON.parse(v);
	return v;
}

function read(file) {
	const id = relative(pages, file)
		.split('\\')
		.join('/')
		.replace(/\.mdx?$/, '')
		.replace(/(^|\/)index$/, '');
	const [, front, body] = readFileSync(file, 'utf8').match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
	const meta = Object.fromEntries(
		[...front.matchAll(/^(title|description): (.*)$/gm)].map(([, key, value]) => [key, unquote(value)])
	);
	const url = `${site}/${id ? id + '/' : ''}`;
	const text = `# ${meta.title}\n\n${url}\n\n> ${meta.description}\n\n${clean(body).trim()}\n`;
	return { id, url, ...meta, text };
}

const byId = new Map(walk(pages).map((file) => read(file)).map((d) => [d.id, d]));
const listed = new Set(topics.flatMap((t) => t.pages));
for (const id of byId.keys()) if (!listed.has(id)) throw new Error(`llms: no topic lists the page "${id}"`);
for (const id of listed) if (!byId.has(id)) throw new Error(`llms: a topic lists "${id}", which is no page`);

const home = byId.get('');
const out = (name, body) => writeFileSync(join(dist, name), body);
const index = [
	`# Quillmark`,
	'',
	`> ${home.description}`,
	'',
	`A quill is a document template: a directory with \`Quill.yaml\`, which declares typed fields, and a layout in Typst or over an existing PDF form. A document fills those fields in. Quillmark is Apache-2.0 and pre-1.0, and you run it yourself: there is no hosted service and no API key.`,
	'',
	`- To make a quill or run the web form and HTTP API: \`npx quillmark\`, on Node 22 or later. \`npx quillmark docs\` lists the quill and app guides, and \`npx quillmark docs <page>\` prints one offline, matched to the installed version.`,
	`- To render from code: \`pip install quillmark\`, \`npm install @quillmark/wasm\` or \`cargo add quillmark\`. The packages carry their API reference as types and docstrings.`,
	`- To convert Typst to Word: \`qmdocx paper.typ\`.`,
	`- Source: https://github.com/birdorbs/quillmark (engine, Python, WASM) and https://github.com/birdorbs/quillmark-js (\`npx quillmark\`, Svelte).`,
	'',
	`Each topic file below holds the pages listed under it as Markdown. Sizes are in characters.`
];
const full = [];
for (const topic of topics) {
	const docs = topic.pages.map((id) => byId.get(id));
	const body = docs.map((d) => d.text).join('\n');
	if (body.length > LIMIT) throw new Error(`llms: llms-${topic.name}.txt is ${body.length} characters, past ${LIMIT}`);
	out(`llms-${topic.name}.txt`, body);
	index.push('', `## ${topic.title}`, '', `[llms-${topic.name}.txt](${site}/llms-${topic.name}.txt), ${kilo(body.length)}`, '');
	for (const d of docs) index.push(`- [${d.title}](${d.url}): ${d.description} (${kilo(d.text.length)})`);
	full.push(body);
}
index.push('', '## All', '', `- [llms-full.txt](${site}/llms-full.txt): every page (${kilo(full.join('\n').length)})`);
out('llms.txt', index.join('\n') + '\n');
out('llms-full.txt', full.join('\n'));
