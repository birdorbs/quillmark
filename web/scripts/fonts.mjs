// Lays the Typst to Word converter's font library: each face fonts/library.json names goes to
// public/fonts/library/ under a name its bytes fix, with each family's licence beside it, and
// converter/fonts.json is written as the catalog the converter's font book is built from. A
// source is fetched once into .cache/fonts/, and a face is checked against its sha256 and against
// the family Typst reads from it. `--pin` writes each face's sha256 into library.json instead of
// failing on it, for a family just added.
//
// The catalog's font infos come from the converter's own WASM, so converter/build.sh runs first.

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const WEB = join(dirname(fileURLToPath(import.meta.url)), '..');
const LIBRARY = join(WEB, 'fonts/library.json');
const OUT = join(WEB, 'public/fonts/library');
const CACHE = join(WEB, '.cache/fonts');
const CATALOG = join(WEB, 'converter/fonts.json');
const PKG = join(WEB, 'converter/pkg');

const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

/** The bytes a reference names: `google:<path>`, `npm:<package>/<path>`, or a URL, with
 *  `#<member>` for a file inside a .zip or .tar.xz. */
async function read(ref, sources) {
	const [where, member] = ref.split('#');
	let path;
	if (where.startsWith('npm:')) {
		path = join(WEB, 'node_modules', where.slice(4));
	} else {
		const url = where.startsWith('google:') ? sources.google + where.slice(7) : where;
		path = join(CACHE, `${sha256(url).slice(0, 16)}-${basename(new URL(url).pathname)}`);
		if (!existsSync(path)) {
			const response = await fetch(url);
			if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
			mkdirSync(CACHE, { recursive: true });
			writeFileSync(path, new Uint8Array(await response.arrayBuffer()));
		}
	}
	if (!member) return readFileSync(path);
	const zip = path.endsWith('.zip');
	try {
		return execFileSync(zip ? 'unzip' : 'tar', zip ? ['-p', path, member] : ['-xOJf', path, member], {
			maxBuffer: 1 << 30,
			stdio: ['ignore', 'pipe', 'ignore']
		});
	} catch {
		const list = execFileSync(zip ? 'unzip' : 'tar', zip ? ['-Z1', path] : ['-tJf', path], { maxBuffer: 1 << 30 });
		const near = String(list)
			.split('\n')
			.filter((m) => /\.(otf|ttf|txt|md)$/i.test(m) || /readme|licen/i.test(m));
		throw new Error(`${ref}: no such member. The archive holds:\n${near.join('\n')}`);
	}
}

/** The name a face is served under: its source's stem, then the start of its sha256. */
function served(ref, hash) {
	const file = basename(ref.split('#').pop());
	const stem = basename(file, extname(file)).replace(/[^A-Za-z0-9-]+/g, '-').replace(/-+$/, '');
	return `${stem}.${hash.slice(0, 16)}${extname(file).toLowerCase()}`;
}

async function infos() {
	const wasm = join(PKG, 'docx_bg.wasm');
	if (!existsSync(wasm)) throw new Error('converter/pkg/ is missing: run `npm run converter` first.');
	const { initSync, fontInfos } = await import(join(PKG, 'docx.js'));
	initSync({ module: readFileSync(wasm) });
	return fontInfos;
}

const pin = process.argv.includes('--pin');
const library = JSON.parse(readFileSync(LIBRARY, 'utf8'));
const fontInfos = await infos();
const problems = [];
const catalog = { files: [], faces: [], aliases: Object.entries(library.aliases) };
const kept = new Set();
mkdirSync(OUT, { recursive: true });

for (const family of library.families) {
	try {
		const licence = `${family.name.replace(/[^A-Za-z0-9]+/g, '')}-LICENSE.txt`;
		writeFileSync(join(OUT, licence), await read(family.license, library.sources));
		kept.add(licence);
	} catch (err) {
		problems.push(err.message);
	}
	for (const face of family.files) {
		let bytes;
		try {
			bytes = await read(face.from, library.sources);
		} catch (err) {
			problems.push(err.message);
			continue;
		}
		const hash = sha256(bytes);
		if (hash !== face.sha256) {
			if (pin) face.sha256 = hash;
			else problems.push(`${face.from}: sha256 is ${hash}, not ${face.sha256 || 'pinned'}`);
		}
		const infos = fontInfos(bytes);
		for (const info of infos) {
			if (info.family !== family.name) problems.push(`${face.from}: Typst reads the family ${info.family}, not ${family.name}`);
		}
		const name = served(face.from, hash);
		if (!existsSync(join(OUT, name))) writeFileSync(join(OUT, name), bytes);
		kept.add(name);
		const file = catalog.files.push(name) - 1;
		infos.forEach((info, index) => catalog.faces.push({ file, index, info }));
	}
}
for (const [alias, family] of catalog.aliases) {
	if (!library.families.some((f) => f.name === family)) problems.push(`The alias ${alias} names ${family}, which the library lacks.`);
}
if (pin) writeFileSync(LIBRARY, JSON.stringify(library, null, '\t') + '\n');
if (problems.length) throw new Error(`fonts/library.json:\n${problems.join('\n')}`);

for (const name of readdirSync(OUT)) if (!kept.has(name)) rmSync(join(OUT, name));
writeFileSync(CATALOG, JSON.stringify(catalog));
