<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import { unzip } from '../../converter/unzip';
	import type { Answer, Diagnostic, Notice, Request } from '../../converter/worker';

	const SAMPLE = `#set page(paper: "us-letter", numbering: "1")
#set heading(numbering: "1.")

= Quarterly report

Revenue grew in every region this quarter.#footnote[Figures are unaudited.]

== Highlights

+ Two new offices opened.
+ Support response time fell by a third.

#table(
  columns: 3,
  table.header[Region][Q3][Q4],
  [North], [1.2M], [1.5M],
  [South], [0.9M], [1.1M],
)

The growth rate $g = (R_4 - R_3) / R_3$ stays editable in Word.
`;

	const FONT = /\.(ttf|otf|ttc|otc)$/i;
	const enc = new TextEncoder();
	const dec = new TextDecoder();

	let files = $state.raw(new Map<string, Uint8Array>([['main.typ', enc.encode(SAMPLE)]]));
	let main = $state('main.typ');
	let source = $state(SAMPLE);
	/** The project's own name when it came as a .zip or a folder, else the opened file's. */
	let opened = $state('');
	let busy = $state(false);
	let progress = $state('');
	let failure = $state('');
	let dragging = $state(false);
	let result = $state.raw<{ url: string; name: string; diagnostics: Diagnostic[]; notices: Notice[]; unembedded: Notice[] } | null>(null);
	let download = $state<HTMLAnchorElement>();
	let firstError = $state<HTMLElement>();

	const typs = $derived([...files.keys()].filter((p) => p.endsWith('.typ')).sort());
	const fonts = $derived([...files.keys()].filter((p) => FONT.test(p)));
	const output = $derived(`${(opened && !opened.endsWith('.typ') ? opened : main.split('/').pop()!).replace(/\.(typ|zip)$/i, '')}.docx`);

	let worker: Worker | undefined;
	let loaded = false;
	function warm() {
		worker ??= new Worker(new URL('../../converter/worker.ts', import.meta.url), { type: 'module' });
		return worker;
	}

	/** The files under the one folder they all share, if they share one. */
	function rooted(found: Map<string, Uint8Array>) {
		const paths = [...found.keys()].filter((p) => !p.startsWith('__MACOSX/') && !p.split('/').some((s) => s === '.DS_Store'));
		const top = paths[0]?.split('/')[0];
		const shared = paths.every((p) => p.includes('/') && p.split('/')[0] === top);
		return { files: new Map(paths.map((p) => [shared ? p.slice(top.length + 1) : p, found.get(p)!])), folder: shared ? top : '' };
	}

	async function open(list: Iterable<File>) {
		failure = '';
		const found = new Map<string, Uint8Array>();
		const all = [...list];
		let zip = '';
		for (const file of all) {
			const bytes = new Uint8Array(await file.arrayBuffer());
			const path = (file as File & { relativePath?: string }).relativePath || file.webkitRelativePath || file.name;
			if (/\.zip$/i.test(file.name)) {
				zip = file.name;
				try {
					for (const [p, b] of await unzip(bytes)) found.set(p, b);
				} catch (err) {
					failure = err instanceof Error ? err.message : String(err);
					return;
				}
			} else found.set(path, bytes);
		}
		const project = rooted(found);
		const candidates = [...project.files.keys()].filter((p) => p.endsWith('.typ'));
		if (!candidates.length) {
			failure = 'No .typ file found. Open a .typ file, a project folder or a .zip.';
			return;
		}
		files = project.files;
		main = guessMain(project.files, candidates);
		source = dec.decode(project.files.get(main));
		opened = zip || project.folder || (all.length === 1 ? all[0].name : main.split('/').pop()!);
		clear();
	}

	/** main.typ if there is one, else the first .typ file no other one names. */
	function guessMain(project: Map<string, Uint8Array>, candidates: string[]) {
		if (project.has('main.typ')) return 'main.typ';
		const texts = candidates.map((p) => dec.decode(project.get(p)));
		const named = (p: string) => texts.some((t, i) => candidates[i] !== p && t.includes(p.split('/').pop()!));
		return candidates.sort().find((p) => !named(p)) ?? candidates[0];
	}

	function pick(path: string) {
		main = path;
		source = dec.decode(files.get(path));
		clear();
	}

	function edit(text: string) {
		source = text;
		files = new Map(files).set(main, enc.encode(text));
		clear();
	}

	function clear() {
		if (result) URL.revokeObjectURL(result.url);
		result = null;
	}

	function reset() {
		files = new Map([['main.typ', enc.encode(SAMPLE)]]);
		main = 'main.typ';
		source = SAMPLE;
		opened = '';
		failure = '';
		clear();
	}

	function sentence(text: string) {
		return text.charAt(0).toUpperCase() + text.slice(1).replace(/([^.])$/, '$1.');
	}

	/** The font notice as one quiet line, since a sample in Typst's own fonts always raises it. */
	function swapped(message: string) {
		const font = message.match(/names the font (.+?) without embedding/)?.[1];
		return font ? `Uses ${font}, which Word swaps for an installed font where it is missing.` : sentence(message);
	}

	function convert() {
		if (busy) return;
		clear();
		failure = '';
		busy = true;
		progress = loaded ? 'Converting…' : 'Loading the converter (15 MB, first time only)…';
		const name = output;
		const request: Request = {
			files: new Map([...files].filter(([p]) => !FONT.test(p))),
			main,
			fonts: fonts.map((p) => files.get(p)!)
		};
		const w = warm();
		w.onmessage = async (event: MessageEvent<Answer>) => {
			const answer = event.data;
			if (answer.kind === 'progress') {
				loaded = true;
				progress = answer.message;
				return;
			}
			busy = false;
			if (answer.kind === 'failed') {
				failure = answer.message;
				return;
			}
			const url = answer.docx
				? URL.createObjectURL(new Blob([answer.docx as BlobPart], { type: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document' }))
				: '';
			const unembedded = answer.notices.filter((n) => n.code === 'docx::font_not_embedded');
			const notices = answer.notices.filter((n) => n.code !== 'docx::font_not_embedded');
			result = { url, name, diagnostics: answer.diagnostics, notices, unembedded };
			await tick();
			const target = url ? download : firstError;
			target?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
			target?.focus();
		};
		w.onerror = () => {
			busy = false;
			failure = 'The converter stopped. Try again, or reload the page.';
			worker?.terminate();
			worker = undefined;
			loaded = false;
		};
		w.postMessage(request);
	}

	async function dropped(event: DragEvent) {
		event.preventDefault();
		dragging = false;
		const items = [...(event.dataTransfer?.items ?? [])].map((i) => i.webkitGetAsEntry()).filter((e) => e !== null);
		const out: File[] = [];
		async function walk(entry: FileSystemEntry, prefix: string): Promise<void> {
			if (entry.isFile) {
				const file = await new Promise<File>((res, rej) => (entry as FileSystemFileEntry).file(res, rej));
				out.push(Object.assign(file, { relativePath: prefix + file.name }));
			} else if (entry.isDirectory) {
				const reader = (entry as FileSystemDirectoryEntry).createReader();
				for (;;) {
					const batch = await new Promise<FileSystemEntry[]>((res, rej) => reader.readEntries(res, rej));
					if (!batch.length) break;
					for (const child of batch) await walk(child, `${prefix}${entry.name}/`);
				}
			}
		}
		for (const entry of items) await walk(entry, '');
		if (out.length) await open(out);
	}

	function where(d: Diagnostic) {
		return d.file ? `${d.file}${d.line ? `:${d.line}:${d.column}` : ''}: ` : '';
	}

	onDestroy(() => {
		worker?.terminate();
		clear();
	});
</script>

<div
	class="converter not-content"
	class:dragging
	role="region"
	aria-label="Typst to Word converter"
	onpointerenter={(e) => e.pointerType === 'mouse' && warm()}
	ondragover={(e) => {
		e.preventDefault();
		dragging = true;
	}}
	ondragleave={(e) => {
		if (!e.currentTarget.contains(e.relatedTarget as Node)) dragging = false;
	}}
	ondrop={dropped}
>
	<section class="side">
		<header>
			{#if typs.length > 1}
				<label>
					Main file
					<select value={main} onchange={(e) => pick(e.currentTarget.value)}>
						{#each typs as path (path)}<option value={path}>{path}</option>{/each}
					</select>
				</label>
			{:else}
				<span class="file">{main}</span>
			{/if}
			{#if opened}
				<span class="opened">{opened} · {files.size} {files.size === 1 ? 'file' : 'files'} · <button type="button" class="link" onclick={reset}>Back to the example</button></span>
			{:else}
				<span class="opened">Example · paste yours or drop files</span>
			{/if}
		</header>
		<textarea
			aria-label="Typst source of {main}"
			spellcheck="false"
			value={source}
			oninput={(e) => edit(e.currentTarget.value)}
		></textarea>
	</section>

	<section class="side out">
		<div class="open">
			<label class="button">
				Open files
				<input
					type="file"
					multiple
					accept=".typ,.zip,.bib,.yml,.yaml,.toml,.csv,.json,.xml,.txt,.png,.jpg,.jpeg,.gif,.svg,.webp,.pdf,.ttf,.otf,.ttc,.otc"
					onchange={(e) => e.currentTarget.files?.length && open(e.currentTarget.files)}
				/>
			</label>
			<label class="button">
				Open folder
				<input type="file" webkitdirectory onchange={(e) => e.currentTarget.files?.length && open(e.currentTarget.files)} />
			</label>
		</div>

		{#if result?.url}
			<a class="primary download" href={result.url} download={result.name} bind:this={download}>Download {result.name}</a>
		{/if}
		<button type="button" class={result ? 'button again' : 'primary'} aria-disabled={busy} onclick={convert}>
			{busy ? progress : result ? 'Convert again' : 'Convert to Word'}
		</button>
		<p class="private">Nothing is uploaded. Only <code>@preview</code> packages your document imports are downloaded, from Typst Universe.</p>
		<p class="sr-only" role="status">{busy ? progress : result?.url ? `${result.name} is ready.` : ''}</p>

		{#if failure}
			<p class="failure" role="alert">{failure}</p>
		{/if}

		{#if result}
			{#if !result.url}
				<p class="failure" role="alert" tabindex="-1" bind:this={firstError}>Typst could not compile {main}. Fix the errors below, then convert again.</p>
			{/if}
			{#if result.diagnostics.length}
				<ul class="messages">
					{#each result.diagnostics as d, i (i)}
						<li class:error={d.error}>
							<strong>{d.error ? 'error' : 'warning'}</strong>
							{where(d)}{d.message}
							{#each d.hints as hint, j (j)}<br /><span class="hint">hint: {hint}</span>{/each}
						</li>
					{/each}
				</ul>
			{/if}
			{#if result.notices.length}
				<p class="label">Check these in Word</p>
				<ul class="messages">
					{#each result.notices as n, i (i)}
						<li>
							{sentence(n.message)}{n.pages.length ? ` Page ${n.pages.join(', ')}.` : ''}
							<a href="/reference/diagnostic-codes/#docx"><code>{n.code}</code></a>
							{#if n.hint}<br /><span class="hint">{n.hint}</span>{/if}
						</li>
					{/each}
				</ul>
			{/if}
			{#each result.unembedded as n, i (i)}
				<p class="quiet">{swapped(n.message)}</p>
			{/each}
		{/if}
	</section>

	{#if dragging}<div class="drop" aria-hidden="true">Drop a .typ file, a folder, or a .zip</div>{/if}
</div>

<style>
	.converter {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 6fr) minmax(0, 5fr);
		margin-top: 2rem;
		border: 1px solid var(--qd-rule);
		border-radius: 10px;
		overflow: hidden;
		background: var(--qd-panel);
		box-shadow: 0 30px 60px -40px rgb(0 0 0 / 0.35);
	}
	.side {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.out {
		gap: 1rem;
		padding: 1.25rem;
		border-inline-start: 1px solid var(--qd-rule);
		background: var(--qd-desk);
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 1rem;
		padding: 0.6rem 1rem;
		font: 500 0.75rem/1.2 var(--qd-mono);
		color: var(--qd-quiet);
		justify-content: space-between;
		border-bottom: 1px solid var(--qd-rule);
	}
	header label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.file,
	select {
		color: var(--qd-ink);
		font: inherit;
	}
	select {
		max-width: 16rem;
		padding: 0.2rem 0.4rem;
		border: 1px solid var(--qd-rule);
		border-radius: 4px;
		background: var(--qd-panel);
	}
	textarea {
		flex: 1;
		min-height: 18rem;
		resize: vertical;
		border: 0;
		padding: 1rem;
		background: transparent;
		color: var(--qd-ink);
		font: 400 0.8125rem/1.6 var(--qd-mono);
		tab-size: 2;
	}
	textarea:focus-visible {
		outline: 2px solid var(--qd-ink);
		outline-offset: -2px;
	}
	.button {
		position: relative;
		padding: 0.4rem 0.75rem;
		border: 1px solid var(--qd-rule);
		border-radius: 6px;
		color: var(--qd-ink);
		cursor: pointer;
	}
	.button:focus-within {
		outline: 2px solid var(--qd-ink);
		outline-offset: 2px;
	}
	.button input {
		position: absolute;
		inset: 0;
		opacity: 0;
		cursor: pointer;
		width: 100%;
	}
	.link {
		border: 0;
		background: none;
		padding: 0;
		color: var(--qd-quiet);
		font: inherit;
		text-decoration: underline;
		cursor: pointer;
	}
	.primary {
		display: block;
		width: 100%;
		padding: 0.8rem 1rem;
		border: 0;
		border-radius: 8px;
		background: var(--qd-ink);
		color: var(--qd-paper);
		font: 600 1rem/1.2 var(--sl-font);
		text-align: center;
		text-decoration: none;
		cursor: pointer;
	}
	[aria-disabled='true'] {
		cursor: progress;
		opacity: 0.7;
	}
	.primary:focus-visible {
		outline: 2px solid var(--qd-accent);
		outline-offset: 2px;
	}
	.download {
		background: var(--qd-accent);
		color: #fff;
	}
	:global([data-theme='dark']) .download {
		color: var(--qd-paper);
	}
	.open {
		display: flex;
		gap: 0.5rem;
		font: 500 0.75rem/1.2 var(--qd-mono);
	}
	.open .button {
		flex: 1;
		text-align: center;
	}
	.again {
		padding: 0.6rem 1rem;
		background: none;
		font: 600 0.9375rem/1.2 var(--sl-font);
	}
	.again:focus-visible {
		outline: 2px solid var(--qd-ink);
		outline-offset: 2px;
	}
	p {
		margin: 0;
	}
	.private,
	.quiet,
	.label {
		font-size: 0.875rem;
		line-height: 1.5;
		color: var(--qd-quiet);
	}
	.label {
		font: 500 0.75rem/1.2 var(--qd-mono);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.failure {
		font-size: 0.875rem;
		color: #b42318;
	}
	:global([data-theme='dark']) .failure {
		color: #f97066;
	}
	.messages {
		margin: 0;
		padding: 0;
		list-style: none;
		max-height: 18rem;
		overflow: auto;
		font: 400 0.75rem/1.5 var(--qd-mono);
		color: var(--qd-ink);
	}
	.messages li + li {
		margin-top: 0.6rem;
	}
	.messages .error strong {
		color: #b42318;
	}
	.messages a {
		color: var(--qd-accent);
	}
	.hint {
		color: var(--qd-quiet);
	}
	.drop {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		border: 2px dashed var(--qd-accent);
		border-radius: 10px;
		background: color-mix(in srgb, var(--qd-panel) 92%, transparent);
		font: 600 1.125rem/1.2 var(--sl-font);
		color: var(--qd-ink);
		pointer-events: none;
	}
	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
	@media (max-width: 50rem) {
		.converter {
			grid-template-columns: minmax(0, 1fr);
		}
		.out {
			border-inline-start: 0;
			border-top: 1px solid var(--qd-rule);
		}
		textarea {
			min-height: 12rem;
		}
	}
</style>
