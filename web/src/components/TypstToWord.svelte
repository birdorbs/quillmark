<script lang="ts">
	import { onDestroy } from 'svelte';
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
	let opened = $state('');
	let busy = $state(false);
	let progress = $state('');
	let failure = $state('');
	let dragging = $state(false);
	let result = $state.raw<{ url: string; name: string; diagnostics: Diagnostic[]; notices: Notice[] } | null>(null);

	const typs = $derived([...files.keys()].filter((p) => p.endsWith('.typ')).sort());
	const fonts = $derived([...files.keys()].filter((p) => FONT.test(p)));
	const output = $derived(`${main.split('/').pop()!.replace(/\.typ$/, '')}.docx`);

	let worker: Worker | undefined;
	function warm() {
		worker ??= new Worker(new URL('../../converter/worker.ts', import.meta.url), { type: 'module' });
		return worker;
	}

	/** The files under the one folder they all share, if they share one. */
	function rooted(found: Map<string, Uint8Array>) {
		const paths = [...found.keys()].filter((p) => !p.startsWith('__MACOSX/') && !p.split('/').some((s) => s === '.DS_Store'));
		const top = paths[0]?.split('/')[0];
		const shared = paths.every((p) => p.includes('/') && p.split('/')[0] === top);
		return new Map(paths.map((p) => [shared ? p.slice(top.length + 1) : p, found.get(p)!]));
	}

	async function open(list: Iterable<File>, label: string) {
		failure = '';
		const found = new Map<string, Uint8Array>();
		for (const file of list) {
			const bytes = new Uint8Array(await file.arrayBuffer());
			const path = (file as File & { relativePath?: string }).relativePath || file.webkitRelativePath || file.name;
			if (/\.zip$/i.test(file.name)) {
				try {
					for (const [p, b] of await unzip(bytes)) found.set(p, b);
				} catch (err) {
					failure = err instanceof Error ? err.message : String(err);
					return;
				}
			} else found.set(path, bytes);
		}
		const project = rooted(found);
		const candidates = [...project.keys()].filter((p) => p.endsWith('.typ'));
		if (!candidates.length) {
			failure = 'No .typ file was found. Open a Typst file, a folder, or a .zip of the project.';
			return;
		}
		files = project;
		main = guessMain(project, candidates);
		source = dec.decode(project.get(main));
		opened = label;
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

	function convert() {
		clear();
		failure = '';
		busy = true;
		progress = 'Loading the converter';
		const name = output;
		const request: Request = {
			files: new Map([...files].filter(([p]) => !FONT.test(p))),
			main,
			fonts: fonts.map((p) => files.get(p)!)
		};
		const w = warm();
		w.onmessage = (event: MessageEvent<Answer>) => {
			const answer = event.data;
			if (answer.kind === 'progress') {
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
			result = { url, name, diagnostics: answer.diagnostics, notices: answer.notices };
		};
		w.onerror = () => {
			busy = false;
			failure = 'The converter stopped. Reload the page and try again.';
			worker?.terminate();
			worker = undefined;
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
		if (out.length) await open(out, out.length === 1 ? out[0].name : `${out.length} files`);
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
	onpointerenter={warm}
	onfocusin={warm}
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
					<span class="sr-only">Main file</span>
					<select value={main} onchange={(e) => pick(e.currentTarget.value)}>
						{#each typs as path (path)}<option value={path}>{path}</option>{/each}
					</select>
				</label>
			{:else}
				<span class="file">{main}</span>
			{/if}
			<span class="opened">{opened ? `${opened} · ${files.size} files` : 'Example: edit it, paste yours, or drop files'}</span>
		</header>
		<textarea
			aria-label="Typst source of {main}"
			spellcheck="false"
			value={source}
			oninput={(e) => edit(e.currentTarget.value)}
		></textarea>
		<footer>
			<label class="button">
				Open files
				<input
					type="file"
					multiple
					accept=".typ,.zip,.bib,.yml,.yaml,.toml,.csv,.json,.xml,.txt,.png,.jpg,.jpeg,.gif,.svg,.webp,.pdf,.ttf,.otf,.ttc,.otc"
					onchange={(e) => e.currentTarget.files?.length && open(e.currentTarget.files, e.currentTarget.files.length === 1 ? e.currentTarget.files[0].name : `${e.currentTarget.files.length} files`)}
				/>
			</label>
			<label class="button">
				Open folder
				<input type="file" webkitdirectory onchange={(e) => e.currentTarget.files?.length && open(e.currentTarget.files, e.currentTarget.files[0].webkitRelativePath.split('/')[0])} />
			</label>
			{#if opened}<button type="button" class="link" onclick={reset}>Back to the example</button>{/if}
		</footer>
	</section>

	<section class="side out" aria-live="polite">
		<button type="button" class="primary" disabled={busy} onclick={convert}>{busy ? progress : 'Convert to Word'}</button>
		<p class="private">Your files stay in this browser. Only <code>@preview</code> packages your document imports are downloaded, from Typst Universe.</p>

		{#if failure}
			<p class="failure" role="alert">{failure}</p>
		{/if}

		{#if result}
			{#if result.url}
				<a class="primary download" href={result.url} download={result.name}>Download {result.name}</a>
			{:else}
				<p class="failure" role="alert">Typst could not compile {main}.</p>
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
				<p class="label">What Word carries differently</p>
				<ul class="messages">
					{#each result.notices as n, i (i)}
						<li>
							{n.message}{n.pages.length ? ` (page ${n.pages.join(', ')})` : ''}
							<a href="/reference/diagnostic-codes/#docx"><code>{n.code}</code></a>
							{#if n.hint}<br /><span class="hint">{n.hint}</span>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		{:else if !busy && !failure}
			<p class="idle">Headings, lists, tables, footnotes, equations and page numbers come out as Word's own, so the .docx stays editable.</p>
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
	header,
	footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 1rem;
		padding: 0.6rem 1rem;
		font: 500 0.75rem/1.2 var(--qd-mono);
		color: var(--qd-quiet);
	}
	header {
		justify-content: space-between;
		border-bottom: 1px solid var(--qd-rule);
	}
	footer {
		border-top: 1px solid var(--qd-rule);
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
		min-height: 24rem;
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
	.primary:disabled {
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
	p {
		margin: 0;
	}
	.private,
	.idle,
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
			min-height: 16rem;
		}
	}
</style>
