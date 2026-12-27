/** A quill's file tree, as `Quill.fromTree` reads it: `files` by their text, `assets` by the URLs that serve them. */
export async function tree(files: Record<string, string>, assets: Record<string, string>): Promise<Map<string, Uint8Array>> {
	const enc = new TextEncoder();
	// The published package this site runs is 0.156, where a bibliography is a field. The upgrade to 0.157 drops `asField` and writes `paper.md`'s as `$bibliography`.
	const quill = Object.fromEntries(Object.entries(files).map(([path, text]) => [path, asField(path, text)]));
	const fetched = Object.entries(assets).map(async ([path, url]): Promise<[string, Uint8Array]> => {
		const response = await fetch(url);
		if (!response.ok) throw new Error(`${path}: ${response.status}`);
		return [path, new Uint8Array(await response.arrayBuffer())];
	});
	return new Map([
		...Object.entries(quill).map(([path, text]): [string, Uint8Array] => [path, enc.encode(text)]),
		...(await Promise.all(fetched))
	]);
}

function asField(path: string, text: string): string {
	if (path === 'plate.typ') return text.replaceAll('d.at("$bibliography")', 'd.bibliography');
	if (path !== 'Quill.yaml') return text;
	return text.replace(/^ {4}bibliography:\n((?: {6}.*\n)+) {4}fields:\n/m, (_, slot: string) => `    fields:\n      bibliography:\n        type: bibliography\n${slot.replace(/^/gm, '  ').trimEnd()}\n`);
}
