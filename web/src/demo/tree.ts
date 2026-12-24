/** A quill's file tree, as `Quill.fromTree` reads it: `files` by their text, `assets` by the URLs that serve them. */
export async function tree(files: Record<string, string>, assets: Record<string, string>): Promise<Map<string, Uint8Array>> {
	const enc = new TextEncoder();
	const fetched = Object.entries(assets).map(async ([path, url]): Promise<[string, Uint8Array]> => {
		const response = await fetch(url);
		if (!response.ok) throw new Error(`${path}: ${response.status}`);
		return [path, new Uint8Array(await response.arrayBuffer())];
	});
	return new Map([
		...Object.entries(files).map(([path, text]): [string, Uint8Array] => [path, enc.encode(text)]),
		...(await Promise.all(fetched))
	]);
}
