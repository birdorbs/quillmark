// Writes the agent entry points into dist/: llms.txt, an index of every page with its
// description and size, one llms-<topic>.txt per topic, llms-full.txt with every page and
// llms-small.txt without the lookup topic. It reads the pages scripts/sync.mjs laid in
// src/content/docs and flattens their MDX into plain Markdown: imports and layout tags go,
// a tab becomes a bold label, an aside a bold lead, a link card a list item, a `<Code>` of
// a demo file that file's fenced text, and a site path an absolute URL. A page no topic
// lists, or a topic file past LIMIT characters, fails the build.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = 'https://quillmark.dev';
const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const pages = fileURLToPath(new URL('../src/content/docs/', import.meta.url));
const demo = new URL('../src/demo/invoice/', import.meta.url);
const demoFiles = { quillYaml: 'Quill.yaml', plate: 'plate.typ' };
const LIMIT = 60_000;

const topics = [
	{
		name: 'start',
		title: 'Start',
		pages: ['', 'getting-started/quickstart', 'getting-started/why', 'getting-started/concepts', 'app', 'app/deploy', 'app/api', 'app/config', 'typst-to-word']
	},
	{
		name: 'quills',
		title: 'Build a quill',
		pages: ['quills/creating-quills', 'quills/claude-code', 'quills/wrapping-typst-templates', 'quills/versioning', 'quills/editor-regions']
	},
	{ name: 'backends', title: 'Backends', pages: ['quills/typst-backend', 'quills/acroform-backend'] },
	{
		name: 'integrate',
		title: 'Build it into your app',
		pages: ['embed/editor', 'integration', 'integration/llm', 'integration/persistence', 'integration/operations']
	},
	{ name: 'reference', title: 'Reference', pages: ['quills/quill-yaml-reference', 'authoring/markdown-syntax', 'authoring/card-yaml'] },
	{ name: 'packages', title: 'Package references', pages: ['integration/python', 'integration/javascript'] },
	{ name: 'diagnostics', title: 'Diagnostic codes', pages: ['reference/diagnostic-codes'], lookup: true }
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
		if (/^<\/?(Tabs|CardGrid|div)\b[^>]*>$/.test(t) || t === '</TabItem>') continue;
		if (/^<LiveQuill\b.*\/>$/.test(t)) continue;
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
	`Every page as Markdown, by topic: each topic file holds the pages listed under it, and llms-full.txt holds them all. Sizes are in characters. \`npx quillmark docs\` lists the pages the CLI carries offline.`
];
const full = [];
const small = [];
for (const topic of topics) {
	const docs = topic.pages.map((id) => byId.get(id));
	const body = docs.map((d) => d.text).join('\n');
	if (body.length > LIMIT) throw new Error(`llms: llms-${topic.name}.txt is ${body.length} characters, past ${LIMIT}`);
	out(`llms-${topic.name}.txt`, body);
	index.push('', `## ${topic.title}`, '', `[llms-${topic.name}.txt](${site}/llms-${topic.name}.txt), ${kilo(body.length)}`, '');
	for (const d of docs) index.push(`- [${d.title}](${d.url}): ${d.description} (${kilo(d.text.length)})`);
	full.push(body);
	if (!topic.lookup) small.push(body);
}
index.push('', '## All', '', `- [llms-full.txt](${site}/llms-full.txt): every page (${kilo(full.join('\n').length)})`, `- [llms-small.txt](${site}/llms-small.txt): every page but the diagnostic codes (${kilo(small.join('\n').length)})`);
out('llms.txt', index.join('\n') + '\n');
out('llms-full.txt', full.join('\n'));
out('llms-small.txt', small.join('\n'));
