// Runs the converter off the page's thread. A message is a project to convert; the answer
// is the Conversion, after any @preview package it names is fetched from Typst Universe and
// any TeX Gyre family it names from this site, which scripts/sync.mjs copies there.

import { texgyre } from '@quillmark/fonts/manifest.json';
import init, { Converter } from './pkg/docx.js';
import wasm from './pkg/docx_bg.wasm?url';

export interface Request {
	files: Map<string, Uint8Array>;
	main: string;
	fonts: Uint8Array[];
}

export interface Diagnostic {
	error: boolean;
	message: string;
	hints: string[];
	file?: string;
	line?: number;
	column?: number;
}

export interface Notice {
	code: string;
	message: string;
	hint?: string;
	count: number;
	pages: number[];
}

export type Answer =
	| { kind: 'progress'; message: string }
	| { kind: 'done'; docx?: Uint8Array; diagnostics: Diagnostic[]; notices: Notice[] }
	| { kind: 'failed'; message: string };

interface Conversion {
	docx?: Uint8Array;
	missing: string[];
	diagnostics: Diagnostic[];
	notices: Notice[];
}

const UNIVERSE = 'https://packages.typst.org/preview/';

/** Each TeX Gyre family's files, under the lower-case name Typst's warning gives it. */
const TEX_GYRE = new Map(texgyre.families.map((f) => [f.name.toLowerCase(), f.faces.map((face) => face.file)]));
const UNKNOWN_FAMILY = /^unknown font family: (.+)$/;

const ready = init({ module_or_path: wasm }).then(() => new Converter());
const fonts = new Set<string>();
const fetched = new Set<string>();
const families = new Set<string>();

function post(answer: Answer) {
	self.postMessage(answer);
}

async function fetchPackage(converter: Converter, spec: string) {
	const [, name, version] = spec.match(/^@preview\/([^:]+):(.+)$/) ?? [];
	if (!name) throw new Error(`${spec} is not a @preview package. Use the form @preview/name:version.`);
	post({ kind: 'progress', message: `Fetching ${spec}…` });
	const response = await fetch(`${UNIVERSE}${name}-${version}.tar.gz`).catch(() => {
		throw new Error(`Could not download ${spec} from Typst Universe. Check the connection and try again.`);
	});
	if (response.status === 404) throw new Error(`${spec} was not found on Typst Universe. Check the name and version.`);
	if (!response.ok) throw new Error(`Typst Universe returned HTTP ${response.status} for ${spec}. Try again later.`);
	converter.addPackage(spec, new Uint8Array(await response.arrayBuffer()));
}

/** Adds a TeX Gyre family; a face that fails to load leaves Typst's fallback and its warning. */
async function fetchFamily(converter: Converter, family: string) {
	post({ kind: 'progress', message: 'Fetching fonts…' });
	const faces = await Promise.all(
		TEX_GYRE.get(family)!.map((file) =>
			fetch(`/fonts/texgyre/${file}`)
				.then((r) => (r.ok ? r.arrayBuffer() : null))
				.catch(() => null)
		)
	);
	for (const face of faces) if (face) converter.addFont(new Uint8Array(face));
}

async function convert({ files, main, fonts: faces }: Request) {
	const converter = await ready;
	for (const face of faces) {
		const key = `${face.length}:${face.slice(0, 64).join()}`;
		if (fonts.has(key)) continue;
		converter.addFont(face);
		fonts.add(key);
	}
	for (;;) {
		post({ kind: 'progress', message: 'Converting…' });
		const result = converter.convert(files, main) as Conversion;
		const fresh = result.missing.filter((spec) => !fetched.has(spec));
		const unknown = result.diagnostics
			.map((d) => d.message.match(UNKNOWN_FAMILY)?.[1])
			.filter((f): f is string => !!f && TEX_GYRE.has(f) && !families.has(f));
		if (!fresh.length && !unknown.length) {
			post({ kind: 'done', docx: result.docx, diagnostics: result.diagnostics, notices: result.notices });
			return;
		}
		for (const spec of fresh) {
			fetched.add(spec);
			await fetchPackage(converter, spec);
		}
		for (const family of new Set(unknown)) {
			families.add(family);
			await fetchFamily(converter, family);
		}
	}
}

self.onmessage = (event: MessageEvent<Request>) => {
	convert(event.data).catch((err) => post({ kind: 'failed', message: err instanceof Error ? err.message : String(err) }));
};
