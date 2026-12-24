<script lang="ts">
	import { onDestroy, tick, type Snippet } from 'svelte';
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
	const texts = $state<Record<TextView, string>>({ Markdown: markdown, JSON: '' });
	const tabs: Partial<Record<View, HTMLButtonElement>> = $state({});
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
		show(views[(views.indexOf(view) + step + views.length) % views.length]);
		await tick();
		tabs[view]?.focus();
	}

	onDestroy(() => {
		gone = true;
		clearTimeout(timer);
		session?.free();
		doc?.free();
		quill?.free();
	});
</script>

<div class="app not-content">
	<header>
		<div class="track" role="tablist" aria-label="Ways to write the {name.toLowerCase()}">
			<span class="thumb" style:translate="{views.indexOf(view) * 100}% 0"></span>
			{#each views as way (way)}
				<button
					bind:this={tabs[way]}
					type="button"
					role="tab"
					id="way-{way}"
					aria-selected={view === way}
					aria-controls="way"
					tabindex={view === way ? 0 : -1}
					onclick={() => show(way)}
					onkeydown={stepped}>{way}</button
				>
			{/each}
		</div>
		<div class="picker">{@render picker()}</div>
		<div class="downloads">
			<button type="button" disabled={!session || refusal !== ''} onclick={() => download('docx')} aria-label="Download Word">Word</button>
			<button class="primary" type="button" disabled={!session || refusal !== ''} onclick={() => download('pdf')} aria-label="Download PDF"
				><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"
					><path d="M8 2.5v7.5m-3.25-3L8 10.25 11.25 7M3 13.5h10" /></svg
				>PDF</button
			>
		</div>
	</header>
	<div class="panes">
		<div class="way" id="way" role="tabpanel" aria-labelledby="way-{view}">
			<div class="surface" bind:this={surface}>
				{#if view === 'Editor'}
					{#if quill && doc}
						<VisualEditor bind:this={editor} class="qm-pane" {doc} {quill} onChange={edited} />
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
		<section class="sheet" class:stale={refusal !== ''} aria-label="The rendered page">
			{#if session}
				<Preview bind:this={preview} {session} onPick={(at) => editor?.setCaret(at)} />
			{:else if !refusal}
				<p class="loading">Loading…</p>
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
		grid-template-columns: repeat(3, minmax(max-content, 1fr));
		padding: 2px;
		border-radius: 8px;
		background: var(--app-track);
	}
	.thumb {
		position: absolute;
		inset-block: 2px;
		inset-inline-start: 2px;
		width: calc((100% - 4px) / 3);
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
	.downloads {
		display: flex;
		justify-self: end;
		gap: 0.25rem;
	}
	.downloads button {
		min-height: 2.25rem;
		padding-inline: 0.75rem;
		border-radius: 8px;
		background: none;
		color: var(--qd-ink);
	}
	.downloads button:hover:not(:disabled) {
		background: var(--app-track);
	}
	.downloads .primary {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		background: var(--qd-ink);
		color: var(--qd-panel);
	}
	.downloads .primary:hover:not(:disabled) {
		background: color-mix(in oklab, var(--qd-ink), var(--qd-panel) 15%);
	}
	.downloads button:disabled {
		opacity: 0.45;
		cursor: default;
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
		padding: 1rem;
		color: var(--qd-quiet);
	}
	@media (prefers-reduced-motion: reduce) {
		.thumb {
			transition: none;
		}
	}
	@media (max-width: 50rem) {
		.track button {
			min-height: 2.5rem;
			padding-inline: 0.375rem;
		}
		header {
			grid-template-columns: auto auto;
			gap: 0.5rem;
			padding: 0.5rem 0.75rem;
			font-size: 0.8125rem;
		}
		.picker {
			grid-column: 1 / -1;
			grid-row: 1;
			justify-self: center;
		}
		.downloads button {
			min-height: 2.5rem;
			padding-inline: 0.5rem;
		}
		.panes {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: 24rem calc((100cqi - 4rem) * 11 / 8.5 + 2rem);
		}
		.sheet {
			border-inline-start: 0;
			border-top: 1px solid var(--qd-rule);
		}
	}
	@media (max-width: 22rem) {
		.downloads svg {
			display: none;
		}
	}
</style>
