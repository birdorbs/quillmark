// Runs the converter off the page's thread. A message is a project to convert; the answer
// is the Conversion, after any @preview package it names is fetched from Typst Universe.
// A face of the site's font library is fetched the first time a conversion asks for it, from
// public/fonts/library/, which scripts/fonts.mjs lays out with the catalog fonts.json.

import catalog from './fonts.json';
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
const LIBRARY = '/fonts/library/';

const ready = init({ module_or_path: wasm }).then(() => new Converter(catalog, load));
const fonts = new Set<string>();
const fetched = new Set<string>();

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

/** A library file's bytes, which the compiler asks for in the middle of a conversion and so
 *  waits on: a synchronous request, which a worker may make. */
function load(file: string): Uint8Array | undefined {
	post({ kind: 'progress', message: 'Fetching fonts…' });
	const request = new XMLHttpRequest();
	request.open('GET', LIBRARY + file, false);
	request.responseType = 'arraybuffer';
	try {
		request.send();
	} catch {
		return undefined;
	}
	if (request.status !== 200) return undefined;
	post({ kind: 'progress', message: 'Converting…' });
	return new Uint8Array(request.response);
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
		if (!fresh.length) {
			post({ kind: 'done', docx: result.docx, diagnostics: result.diagnostics, notices: result.notices });
			return;
		}
		for (const spec of fresh) {
			fetched.add(spec);
			await fetchPackage(converter, spec);
		}
	}
}

self.onmessage = (event: MessageEvent<Request>) => {
	convert(event.data).catch((err) => post({ kind: 'failed', message: err instanceof Error ? err.message : String(err) }));
};
