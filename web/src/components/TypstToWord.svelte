<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import { unzip } from '../../converter/unzip';
	import type { Answer, Diagnostic, Notice, Request } from '../../converter/worker';

	const SAMPLE = `#set page(paper: "us-letter", numbering: "1")
#set heading(numbering: "1.")

= Quarterly report

Revenue grew in every region this quarter.#footnote[Figures are unaudited.] The growth rate, an editable equation in Word, is

$ g = (R_4 - R_3) / R_3 $

== Highlights

+ Two new offices opened.
+ Support response time fell by a third.

#table(
  columns: 3,
  table.header[Region][Q3][Q4],
  [North], [1.2M], [1.5M],
  [South], [0.9M], [1.1M],
)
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
		if (all.length && all.every((f) => FONT.test(f.name))) {
			const added = new Map(files);
			for (const file of all) added.set(file.name, new Uint8Array(await file.arrayBuffer()));
			files = added;
			clear();
			return;
		}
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

	function sentence(text: string) {
		return text.charAt(0).toUpperCase() + text.slice(1).replace(/([^.])$/, '$1.');
	}

	/** The font notice as one quiet line, since a sample in Typst's own fonts always raises it. */
	function swapped(message: string) {
		const font = message.match(/names the font (.+?) without embedding/)?.[1];
		return font ? `${font} isn't embedded, so Word uses a substitute where it isn't installed.` : sentence(message);
	}

	function save(url: string, name: string) {
		const a = document.createElement('a');
		a.href = url;
		a.download = name;
		a.click();
	}

	/** Downloads the Word file, converting first unless the project is unchanged since the last conversion. */
	function convert() {
		if (busy) return;
		if (result?.url) return save(result.url, result.name);
		clear();
		failure = '';
		busy = true;
		progress = loaded ? 'Converting…' : 'Loading…';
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
			if (url) save(url, name);
			else {
				firstError?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
				firstError?.focus();
			}
		};
		w.onerror = () => {
			busy = false;
			failure = 'Conversion failed. Reload the page and try again.';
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

	onMount(() => {
		if ((navigator as Navigator & { connection?: { saveData?: boolean } }).connection?.saveData) return;
		if ('requestIdleCallback' in window) requestIdleCallback(() => warm(), { timeout: 2000 });
		else setTimeout(warm, 0);
	});

	onDestroy(() => {
		worker?.terminate();
		clear();
	});
</script>

<div
	class="converter not-content"
	class:dragging
	role="region"
	aria-label="Typst to Word demo"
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
	<header>
		<div class="where">
			{#if typs.length > 1}
				<label>
					<span class="sr-only">Main file</span>
					<select value={main} onchange={(e) => pick(e.currentTarget.value)}>
						{#each typs as path (path)}<option value={path}>{path}</option>{/each}
					</select>
				</label>
			{:else}
				<span class="file">{main}</span>
			{/if}
			{#if opened}
				<span class="quiet">{opened}</span>
			{/if}
			{#if fonts.length}
				<span class="quiet">{fonts.length === 1 ? '1 font' : `${fonts.length} fonts`}</span>
			{/if}
		</div>
		<div class="actions">
			<label class="button">
				Open files
				<input
					type="file"
					multiple
					accept=".typ,.zip,.ttf,.otf,.ttc,.otc"
					aria-label="Open .typ, .zip or font files"
					onchange={(e) => e.currentTarget.files?.length && open(e.currentTarget.files)}
				/>
			</label>
			<label class="button icon" title="Open a folder">
				<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"
					><path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.6l2 2.2h8.4A1.5 1.5 0 0 1 21 8.7v9.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z" /></svg
				>
				<input type="file" webkitdirectory aria-label="Open a folder" onchange={(e) => e.currentTarget.files?.length && open(e.currentTarget.files)} />
			</label>
			<button type="button" class="primary" aria-disabled={busy} onclick={convert}
				><span class:hidden={busy}>Download .docx</span><span class:hidden={!busy}>{progress}</span></button
			>
		</div>
	</header>

	<textarea
		aria-label="Typst source of {main}"
		spellcheck="false"
		value={source}
		oninput={(e) => edit(e.currentTarget.value)}
	></textarea>

	<p class="sr-only" role="status">{busy ? progress : result?.url ? `${result.name} downloaded.` : ''}</p>

	{#if failure || (result && (!result.url || result.diagnostics.length || result.notices.length || result.unembedded.length))}
		<section class="report">
			{#if failure}
				<p class="failure" role="alert">{failure}</p>
			{/if}
			{#if result}
				{#if !result.url}
					<p class="failure" role="alert" tabindex="-1" bind:this={firstError}>Could not compile {main}. See the errors below.</p>
				{/if}
				{#if result.diagnostics.length}
					<ul class="messages">
						{#each result.diagnostics as d, i (i)}
							<li class:error={d.error}>
								<strong>{d.error ? 'error' : 'warning'}</strong>
								{where(d)}{d.message}
								{#each d.hints as hint, j (j)}<br /><span class="quiet">hint: {hint}</span>{/each}
							</li>
						{/each}
					</ul>
				{/if}
				{#if result.notices.length}
					<ul class="messages">
						{#each result.notices as n, i (i)}
							<li>
								{sentence(n.message)}{n.pages.length ? ` Page ${n.pages.join(', ')}.` : ''}
								<a href="https://github.com/birdorbs/quillmark/blob/main/prose/references/diagnostic-codes.md#docx"><code>{n.code}</code></a>
								{#if n.hint}<br /><span class="quiet">{n.hint}</span>{/if}
							</li>
						{/each}
					</ul>
				{/if}
				{#each result.unembedded as n, i (i)}
					<p class="quiet">{swapped(n.message)}</p>
				{/each}
			{/if}
		</section>
	{/if}

	{#if dragging}<div class="drop" aria-hidden="true">Drop a .typ file, a folder, a .zip or fonts</div>{/if}
</div>

<style>
	.converter {
		position: relative;
		margin-top: 2rem;
		border: 1px solid var(--qd-rule);
		border-radius: 10px;
		overflow: hidden;
		background: var(--qd-panel);
		box-shadow: 0 30px 60px -40px rgb(0 0 0 / 0.35);
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.6rem 1rem;
		padding: 0.6rem 0.75rem 0.6rem 1rem;
		border-bottom: 1px solid var(--qd-rule);
		background: var(--qd-desk);
		font: 500 0.75rem/1.2 var(--qd-mono);
	}
	.where,
	.actions {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		min-width: 0;
	}
	.file,
	select {
		color: var(--qd-ink);
		font: inherit;
	}
	select {
		max-width: 16rem;
		padding: 0.25rem 0.4rem;
		border: 1px solid var(--qd-rule);
		border-radius: 4px;
		background: var(--qd-panel);
	}
	.quiet {
		color: var(--qd-quiet);
	}
	@media not (hover: hover) {
		.button.icon {
			display: none;
		}
	}
	textarea {
		display: block;
		width: 100%;
		min-height: 20rem;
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
	.button,
	.primary {
		display: inline-block;
		padding: 0.5rem 0.9rem;
		border-radius: 6px;
		font: 600 0.875rem/1.2 var(--sl-font);
		text-align: center;
		text-decoration: none;
		white-space: nowrap;
		cursor: pointer;
	}
	.button {
		position: relative;
		display: inline-flex;
		align-items: center;
		border: 1px solid var(--qd-rule);
		background: var(--qd-panel);
		color: var(--qd-ink);
	}
	.button.icon {
		padding-inline: 0.6rem;
	}
	.button:focus-within {
		outline: 2px solid var(--qd-ink);
		outline-offset: 2px;
	}
	.button input {
		position: absolute;
		inset: 0;
		width: 100%;
		opacity: 0;
		cursor: pointer;
	}
	.primary {
		display: inline-grid;
		border: 1px solid var(--qd-ink);
		background: var(--qd-ink);
		color: var(--qd-paper);
	}
	.primary > span {
		grid-area: 1 / 1;
	}
	.primary > .hidden {
		visibility: hidden;
	}
	.primary:focus-visible {
		outline: 2px solid var(--qd-accent);
		outline-offset: 2px;
	}
	[aria-disabled='true'] {
		cursor: progress;
		opacity: 0.7;
	}
	.report {
		display: grid;
		gap: 0.75rem;
		padding: 0.9rem 1rem;
		border-top: 1px solid var(--qd-rule);
		background: var(--qd-desk);
		font: 400 0.75rem/1.5 var(--qd-mono);
	}
	.report p {
		margin: 0;
	}
	.failure {
		font: 500 0.875rem/1.4 var(--sl-font);
		color: #b42318;
	}
	:global([data-theme='dark']) .failure,
	:global([data-theme='dark']) .messages .error strong {
		color: #f97066;
	}
	.messages {
		margin: 0;
		padding: 0;
		list-style: none;
		max-height: 14rem;
		overflow: auto;
		color: var(--qd-ink);
	}
	.messages li + li {
		margin-top: 0.5rem;
	}
	.messages .error strong {
		color: #b42318;
	}
	.messages a {
		color: var(--qd-accent);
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
	@media (max-width: 40rem) {
		.actions {
			width: 100%;
		}
		.actions .primary {
			flex: 1;
		}
		textarea {
			min-height: 14rem;
		}
	}
</style>
