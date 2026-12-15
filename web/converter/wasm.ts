// The converter's WASM ships brotli-compressed, since GitHub Pages compresses with gzip at
// best. A browser with a native brotli DecompressionStream inflates it as it arrives; another
// fetches a small WASM decoder first. Either way the module compiles while it streams. A server
// that labels the file Content-Encoding: br has the browser inflate it already, which the
// module's magic number shows.

import compressed from './pkg/docx_bg.wasm.br?url';

async function inflate(): Promise<TransformStream<Uint8Array, Uint8Array>> {
	try {
		return new DecompressionStream('brotli' as CompressionFormat) as TransformStream<Uint8Array, Uint8Array>;
	} catch {
		const [{ default: init, DecompressStream, BrotliStreamResultCode }, { default: decoder }] = await Promise.all([
			import('brotli-dec-wasm/web'),
			import('brotli-dec-wasm/web/bg.wasm?url')
		]);
		await init({ module_or_path: decoder });
		const stream = new DecompressStream();
		return new TransformStream({
			transform(chunk, controller) {
				let offset = 0;
				for (;;) {
					const result = stream.decompress(chunk.subarray(offset), 1 << 20);
					const { buf, code, input_offset } = result;
					result.free();
					if (buf.length) controller.enqueue(buf);
					offset += input_offset;
					if (code !== BrotliStreamResultCode.NeedsMoreOutput) break;
				}
			},
			flush() {
				stream.free();
			}
		});
	}
}

const MAGIC = [0x00, 0x61, 0x73, 0x6d];

/** The converter's WASM as a Response that `init` compiles while it streams. */
export async function wasm(): Promise<Response> {
	const response = await fetch(compressed);
	if (!response.ok || !response.body) throw new Error(`Could not load the converter: HTTP ${response.status}.`);
	const [peek, body] = response.body.tee();
	const reader = peek.getReader();
	const { value } = await reader.read();
	reader.cancel();
	const inflated = value && MAGIC.every((byte, i) => value[i] === byte);
	const stream = inflated ? body : body.pipeThrough(await inflate());
	return new Response(stream, { headers: { 'Content-Type': 'application/wasm' } });
}
