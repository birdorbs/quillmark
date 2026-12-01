// Turns the MDX that `starlight-llms-txt` copies in raw (its renderer cannot mount a
// Svelte component) into plain Markdown in dist/llms-*.txt: imports and layout tags
// go, a tab becomes a bold label, an aside a bold lead, a link card a list item, a
// `<Code>` of a demo file that file's fenced text, and a site path an absolute URL.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';

const site = 'https://quillmark.dev';
const dist = new URL('../dist/', import.meta.url);
const demo = new URL('../src/demo/invoice/', import.meta.url);
const demoFiles = { quillYaml: 'Quill.yaml', plate: 'plate.typ' };

const absolute = (href) => (href.startsWith('/') ? site + href : href);
const attr = (tag, name) => tag.match(new RegExp(`${name}="([^"]*)"`))?.[1];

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

for (const name of readdirSync(dist).filter((f) => /^llms-.*\.txt$/.test(f))) {
	const path = new URL(name, dist);
	writeFileSync(path, clean(readFileSync(path, 'utf8')));
}
