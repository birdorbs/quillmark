<script lang="ts">
	import { onDestroy, tick, type Snippet } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import type { AuthoringDocument, Document, LiveSession, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { init, Preview, VisualEditor } from '@quillmark/svelte';
	import { tree } from '../demo/tree';

	interface Props {
		/** The quill's text files, by path. */
		files: Record<string, string>;
		/** The URLs of its other files, by path. */
		assets: Record<string, string>;
		/** The document the left side opens on. */
		markdown: string;
		/** What the document is, which names its downloads. */
		name: string;
		/** Opens the editor scrolled to the document's text, past its fields. */
		atText?: boolean;
		/** The control in the middle of the header, which picks the document. */
		picker: Snippet;
	}

	const { files, assets, markdown, name, atText = false, picker }: Props = $props();

	const views = ['Editor', 'Markdown', 'JSON'] as const;
	type View = (typeof views)[number];
	type TextView = Exclude<View, 'Editor'>;

	let view = $state<View>('Editor');
	/** A narrow screen shows one pane at a time, and Preview is the option that shows the page. */
	const narrow = new MediaQuery('max-width: 50rem');
	const options = $derived(narrow.current ? ([...views, 'Preview'] as const) : views);
	let paged = $state(false);
	const shown = $derived(narrow.current && paged ? 'Preview' : view);
	const texts = $state<Record<TextView, string>>({ Markdown: markdown, JSON: '' });
	const tabs: Partial<Record<View | 'Preview', HTMLButtonElement>> = $state({});
	let surface: HTMLElement;
	let edits = 0;
	const written: Record<TextView, number> = { Markdown: 0, JSON: -1 };
	let editor = $state.raw<ReturnType<typeof VisualEditor>>();
	let preview = $state.raw<ReturnType<typeof Preview>>();
	let session = $state.raw<LiveSession>();
	let refusal = $state('');
	let warning = $state('');
	let quill = $state.raw<Quill>();
	let doc = $state.raw<Document>();
	let timer: ReturnType<typeof setTimeout> | undefined;
	let gone = false;

	const said = (err: unknown): string => {
		const first = (err as { diagnostics?: { message: string }[] }).diagnostics?.[0];
		return first?.message ?? (err instanceof Error ? err.message : String(err));
	};

	const flagged = (q: Quill, d: Document): string => {
		const first = [...d.warnings, ...q.validate(d)][0];
		return first ? [first.message, first.hint].filter(Boolean).join(' ') : '';
	};

	Promise.all([init(), tree(files, assets)])
		.then(async ([{ Quill }, loaded]) => {
			if (gone) return;
			const q = (quill = Quill.fromTree(loaded));
			const d = (doc = q.parse(markdown));
			warning = flagged(q, d);
			if (atText) {
				await tick();
				toText();
			}
			const opened = await new Engine().open(q, d);
			if (!gone) {
				session = opened;
				return;
			}
			opened.free();
			d.free();
			q.free();
		})
		.catch((err) => (refusal = said(err)));

	function toText(): void {
		const pane = surface.querySelector('.qm-editor');
		const text = pane?.querySelector('.ProseMirror :is(h1, h2)');
		if (pane && text) pane.scrollTop += text.getBoundingClientRect().top - pane.getBoundingClientRect().top - 16;
	}

	function edited(): void {
		clearTimeout(timer);
		timer = setTimeout(recompile, 150);
	}

	function recompile(): void {
		clearTimeout(timer);
		timer = undefined;
		if (!quill || !session || !doc) return;
		let next: Document | undefined;
		try {
			next = view === 'Editor' ? doc : read(quill, view);
			preview?.refresh(session.update(next));
			if (next !== doc) doc.free();
			doc = next;
			edits += 1;
			if (view !== 'Editor') written[view] = edits;
			refusal = '';
			warning = flagged(quill, next);
		} catch (err) {
			if (next && next !== doc) next.free();
			refusal = said(err);
		}
	}

	function read(q: Quill, from: TextView): Document {
		return from === 'JSON' ? q.fromAuthoring(JSON.parse(texts.JSON) as AuthoringDocument) : q.parse(texts.Markdown);
	}

	function download(format: 'pdf' | 'docx'): void {
		if (timer !== undefined) recompile();
		if (!session || refusal) return;
		try {
			const [file] = session.render({ format }).artifacts;
			const link = document.createElement('a');
			link.href = URL.createObjectURL(new Blob([new Uint8Array(file.bytes)], { type: file.mimeType }));
			link.download = `${name.toLowerCase()}.${format}`;
			link.click();
			URL.revokeObjectURL(link.href);
		} catch (err) {
			refusal = said(err);
		}
	}

	function choose(next: View | 'Preview'): void {
		if (next === 'Preview' && timer !== undefined) recompile();
		paged = next === 'Preview';
		if (next !== 'Preview') show(next);
	}

	async function picked(at: Parameters<NonNullable<typeof editor>['setCaret']>[0]): Promise<void> {
		if (!editor) return;
		paged = false;
		await tick();
		editor?.setCaret(at);
	}

	function show(next: View): void {
		if (next === view || !quill || !doc) return;
		if (timer !== undefined) recompile();
		if (next !== 'Editor' && written[next] !== edits) {
			texts[next] = next === 'JSON' ? JSON.stringify(quill.toAuthoring(doc), null, 2) : doc.toMarkdown().replace(/^\$(id: .*|kind: main)\n/gm, '');
			written[next] = edits;
		}
		view = next;
		refusal = '';
		if (next !== 'Editor') {
			try {
				read(quill, next).free();
			} catch (err) {
				refusal = said(err);
			}
		}
	}

	async function stepped(event: KeyboardEvent): Promise<void> {
		const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
		if (!step) return;
		event.preventDefault();
		const all: readonly (View | 'Preview')[] = options;
		choose(all[(all.indexOf(shown) + step + all.length) % all.length]);
		await tick();
		tabs[shown]?.focus();
	}

	onDestroy(() => {
		gone = true;
		clearTimeout(timer);
		session?.free();
		doc?.free();
		quill?.free();
	});
</script>

{#snippet spinner(label: string)}
	<div class="loading" role="status" aria-label={label}><span></span></div>
{/snippet}

<div class="app not-content">
	<header>
		<div class="track" role="tablist" aria-label="Ways to write the {name.toLowerCase()}" style:--options={options.length}>
			<span class="thumb" style:translate="{[...views, 'Preview'].indexOf(shown) * 100}% 0"></span>
			{#each options as way (way)}
				<button
					bind:this={tabs[way]}
					class:page={way === 'Preview'}
					type="button"
					role="tab"
					id="way-{way}"
					aria-selected={shown === way}
					aria-controls={way === 'Preview' ? 'page' : 'way'}
					tabindex={shown === way ? 0 : -1}
					onclick={() => choose(way)}
					onkeydown={stepped}
					aria-label={way}
				>
					{#if !narrow.current}
						{way}
					{:else if way === 'Editor' || way === 'Preview'}
						<svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
							{#if way === 'Editor'}
								<path d="m10.5 3 2.5 2.5L5.5 13 2.5 13.5 3 10.5ZM9 4.5 11.5 7" />
							{:else}
								<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8Z" />
								<circle cx="8" cy="8" r="2" />
							{/if}
						</svg>
					{:else}
						{way === 'Markdown' ? 'MD' : way}
					{/if}
				</button>
			{/each}
		</div>
		<div class="picker">{@render picker()}</div>
		<div class="downloads" class:off={!session || refusal !== ''} role="group" aria-label="Download">
			<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"
				><path d="M8 2.5v7.5m-3.25-3L8 10.25 11.25 7M3 13.5h10" /></svg
			>
			<div class="formats">
				<button type="button" disabled={!session || refusal !== ''} onclick={() => download('pdf')} aria-label="Download PDF">PDF</button>
				<button type="button" disabled={!session || refusal !== ''} onclick={() => download('docx')} aria-label="Download Word">Word</button>
			</div>
		</div>
	</header>
	<div class="panes" class:paged={shown === 'Preview'}>
		<div class="way" id="way" role="tabpanel" aria-labelledby="way-{view}">
			<div class="surface" bind:this={surface}>
				{#if view === 'Editor'}
					{#if quill && doc}
						<VisualEditor bind:this={editor} class="qm-pane" {doc} {quill} onChange={edited} />
					{:else if !refusal}
						{@render spinner('Loading the editor')}
					{/if}
				{:else}
					{#key view}
						<textarea
							bind:value={texts[view]}
							oninput={edited}
							spellcheck="false"
							autocapitalize="off"
							autocomplete="off"
							aria-label="The {name.toLowerCase()}'s data, as {view}"
						></textarea>
					{/key}
				{/if}
			</div>
			<p class="said" class:refused={refusal !== ''} role="status">{refusal || warning}</p>
		</div>
		<section class="sheet" id="page" class:stale={refusal !== ''} aria-label="The rendered page">
			{#if session}
				<Preview bind:this={preview} {session} onPick={picked} />
			{:else if !refusal}
				{@render spinner('Loading the page')}
			{/if}
		</section>
	</div>
</div>

<style>
	.app {
		--qm-bg: var(--qd-panel);
		--qm-fg: var(--qd-ink);
		--qm-font: var(--sl-font);
		--qm-tail: 1rem;
		--app-track: color-mix(in oklab, var(--qd-panel), var(--qd-ink) 7%);
		--app-thumb: var(--qd-panel);
		--app-danger: #9e1518;
		container-type: inline-size;
		overflow: hidden;
		border: 1px solid var(--qd-rule);
		border-radius: 12px;
		background: var(--qd-panel);
		box-shadow: 0 30px 60px -40px rgb(0 0 0 / 0.35);
		color: var(--qd-ink);
		font: 400 0.875rem/1.25 var(--sl-font);
	}
	:global([data-theme='dark']) .app {
		--app-thumb: color-mix(in oklab, var(--qd-panel), var(--qd-ink) 20%);
		--app-danger: #f9786c;
	}
	header {
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		gap: 0.75rem;
		min-height: 3.5rem;
		padding-inline: 1rem;
		border-bottom: 1px solid var(--qd-rule);
	}
	button {
		margin: 0;
		border: 0;
		font: inherit;
		font-weight: 500;
		cursor: pointer;
	}
	button:focus-visible,
	textarea:focus-visible {
		outline: 1.5px solid var(--qd-ink);
		outline-offset: 2px;
	}
	.track {
		justify-self: start;
		position: relative;
		display: grid;
		grid-template-columns: repeat(var(--options), minmax(max-content, 1fr));
		padding: 2px;
		border-radius: 8px;
		background: var(--app-track);
	}
	.thumb {
		position: absolute;
		inset-block: 2px;
		inset-inline-start: 2px;
		width: calc((100% - 4px) / var(--options));
		border-radius: 6px;
		background: var(--app-thumb);
		box-shadow:
			0 1px 2px color-mix(in oklab, var(--qd-ink) 14%, transparent),
			0 0 0 0.5px color-mix(in oklab, var(--qd-ink) 8%, transparent);
		transition: translate 220ms cubic-bezier(0.2, 0.8, 0.3, 1);
	}
	.track button {
		position: relative;
		min-height: 2rem;
		padding-inline: 0.875rem;
		border-radius: 6px;
		background: none;
		color: var(--qd-quiet);
	}
	.track button:hover,
	.track button[aria-selected='true'] {
		color: var(--qd-ink);
	}
	.track svg {
		display: block;
		margin-inline: auto;
	}
	.track .page,
	.track .page:hover,
	.track .page[aria-selected='true'] {
		color: var(--qd-accent);
	}
	/* Sets the page apart from the ways to write it. */
	.track .page::before {
		content: '';
		position: absolute;
		inset-block: 0.625rem;
		inset-inline-start: -1px;
		border-inline-start: 1px solid color-mix(in oklab, var(--qd-ink) 25%, transparent);
	}
	.track .page[aria-selected='true']::before {
		opacity: 0;
	}
	.downloads {
		display: flex;
		align-items: center;
		justify-self: end;
		gap: 0.625rem;
		color: var(--qd-quiet);
	}
	.formats {
		display: grid;
		grid-template-columns: repeat(2, minmax(max-content, 1fr));
		overflow: hidden;
		border: 1px solid color-mix(in oklab, var(--qd-ink) 22%, transparent);
		border-radius: 8px;
	}
	.formats button {
		min-height: 2.125rem;
		padding-inline: 0.75rem;
		background: none;
		color: var(--qd-ink);
	}
	.formats button + button {
		border-inline-start: 1px solid color-mix(in oklab, var(--qd-ink) 22%, transparent);
	}
	.formats button:hover:not(:disabled) {
		background: var(--app-track);
	}
	.formats button:focus-visible {
		outline-offset: -3px;
	}
	.formats button:disabled {
		cursor: default;
	}
	.off {
		opacity: 0.45;
	}
	.panes {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		/* A letter page at the preview's width, with the preview's margins. */
		grid-template-rows: calc((50cqi - 4rem) * 11 / 8.5 + 2rem);
	}
	.way {
		display: flex;
		flex-direction: column;
		min-height: 0;
		background: var(--qd-paper);
	}
	.surface {
		position: relative;
		flex: 1;
		min-height: 0;
	}
	.surface > :global(*) {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}
	.surface > :global(.qm-editor) {
		background: var(--qd-paper);
	}
	textarea {
		resize: none;
		border: 0;
		padding: 1rem;
		background: transparent;
		color: var(--qd-ink);
		font: 400 0.8125rem/1.6 var(--qd-mono);
		tab-size: 2;
	}
	textarea:focus-visible {
		outline-offset: -2px;
	}
	.said {
		margin: 0;
		max-height: 8rem;
		overflow: auto;
		padding: 0.75rem 1rem;
		border-top: 1px solid var(--qd-rule);
		line-height: 1.45;
		white-space: pre-wrap;
	}
	.said:empty {
		padding: 0;
		border: 0;
	}
	.refused {
		color: var(--app-danger);
	}
	.sheet {
		min-width: 0;
		border-inline-start: 1px solid var(--qd-rule);
		background: var(--qd-desk);
	}
	.sheet > :global(.qm-preview) {
		height: 100%;
		background: var(--qd-desk);
	}
	.stale > :global(.qm-preview) {
		opacity: 0.45;
	}
	.loading {
		display: grid;
		place-items: center;
		height: 100%;
	}
	.loading span {
		width: 1.75rem;
		height: 1.75rem;
		border: 2.5px solid color-mix(in oklab, var(--qd-ink) 15%, transparent);
		border-top-color: var(--qd-quiet);
		border-radius: 50%;
		animation: spin 800ms linear infinite;
	}
	@keyframes spin {
		to {
			rotate: 1turn;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.loading span {
			animation-duration: 4s;
		}
		.thumb {
			transition: none;
		}
	}
	@media (max-width: 50rem) {
		.track button {
			min-height: 2.5rem;
			padding-inline: 0;
		}
		header {
			grid-template-columns: auto auto;
			gap: 0.5rem;
			padding: 0.5rem 0.75rem;
			font-size: 0.8125rem;
		}
		.track {
			grid-column: 1 / -1;
			grid-row: 2;
			grid-template-columns: repeat(var(--options), minmax(0, 1fr));
			justify-self: stretch;
		}
		.formats button {
			min-height: 2.375rem;
			padding-inline: 0.625rem;
		}
		.panes {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: calc((100cqi - 4rem) * 11 / 8.5 + 2rem);
		}
		.way,
		.sheet {
			grid-area: 1 / 1;
		}
		.sheet {
			border-inline-start: 0;
		}
		.paged .way,
		.panes:not(.paged) .sheet {
			visibility: hidden;
		}
		/* What is wrong with the text shows over the page too. */
		.said {
			position: relative;
			z-index: 1;
			background: var(--qd-panel);
			visibility: visible;
		}
	}
</style>
