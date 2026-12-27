<script lang="ts">
	import { tick, type Snippet } from 'svelte';
	import type { AuthoringDocument, Document, LiveSession, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { init, Preview, VisualEditor, type DocPath } from '@quillmark/svelte';
	import '@quillmark/svelte/preset';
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
		/** The control in the header which picks the document. */
		picker: Snippet;
	}

	const { files, assets, markdown, name, atText = false, picker }: Props = $props();

	const views = ['Editor', 'Markdown', 'JSON'] as const;
	type View = (typeof views)[number];
	type TextView = Exclude<View, 'Editor'>;

	let view = $state<View>('Editor');
	/** The Preview tab's width, which is none while both panes show. */
	let previewTab = $state(0);
	const options = $derived(previewTab > 0 ? ([...views, 'Preview'] as const) : views);
	/** A narrow screen shows one pane at a time and opens on the editor. */
	let paged = $state(false);
	const shown = $derived(previewTab > 0 && paged ? 'Preview' : view);
	const texts = $state<Record<TextView, string>>({ Markdown: '', JSON: '' });
	const tabs: Partial<Record<View | 'Preview', HTMLButtonElement>> = $state({});
	let surface: HTMLElement;
	let edits = 0;
	const written: Record<TextView, number> = { Markdown: 0, JSON: -1 };
	let editor = $state.raw<ReturnType<typeof VisualEditor>>();
	let preview = $state.raw<ReturnType<typeof Preview>>();
	let session = $state.raw<LiveSession>();
	let refusal = $state('');
	let warning = $state('');
	/** The fields drawing an error, whose text never reaches the document. */
	let marked = $state.raw<DocPath[]>([]);
	let formats = $state<HTMLElement>();
	let placed = false;
	let quill = $state.raw<Quill>();
	let doc = $state.raw<Document>();
	/** Whether the editor and the preview are mounted over the handles. */
	let drawn = $state(false);
	let closing: Promise<void> | undefined;
	let timer: ReturnType<typeof setTimeout> | undefined;

	const said = (err: unknown): string => {
		const first = (err as { diagnostics?: { message: string }[] }).diagnostics?.[0];
		return first?.message ?? (err instanceof Error ? err.message : String(err));
	};

	const flagged = (q: Quill, d: Document): string => {
		const first = [...d.warnings, ...q.validate(d)][0];
		return first ? [first.message, first.hint].filter(Boolean).join(' ') : '';
	};

	$effect(() => load(files, assets, markdown));

	/** Opens a document over the last one. */
	function load(files: Record<string, string>, assets: Record<string, string>, markdown: string): () => void {
		const before = closing;
		let gone = false;
		view = 'Editor';
		texts.Markdown = markdown;
		texts.JSON = '';
		edits = 0;
		written.Markdown = 0;
		written.JSON = -1;
		refusal = '';
		warning = '';
		marked = [];
		placed = false;

		const opening = (async () => {
			try {
				const [{ Quill }, loaded] = await Promise.all([init(), tree(files, assets), before]);
				if (gone) return;
				const q = (quill = Quill.fromTree(loaded));
				const d = (doc = q.parse(markdown));
				drawn = true;
				warning = flagged(q, d);
				await tick();
				if (gone) return;
				toText();
				const opened = await new Engine().open(q, d);
				if (gone) opened.free();
				else session = opened;
			} catch (err) {
				if (!gone) refusal = said(err);
			}
		})();

		return () => {
			gone = true;
			clearTimeout(timer);
			timer = undefined;
			drawn = false;
			// The editor and the preview read their handles as they unmount, so the handles go after them.
			closing = tick().then(() => {
				const held = [session, doc, quill];
				session = undefined;
				doc = undefined;
				quill = undefined;
				void opening.then(() => held.forEach((handle) => handle?.free()));
			});
		};
	}

	/** Once, when the editor first has a box to scroll. */
	function toText(): void {
		if (!atText || placed || !surface.offsetWidth) return;
		const pane = surface.querySelector('.qm-editor');
		const text = pane?.querySelector('.qm-card:not(.qm-document)');
		if (!pane || !text) return;
		placed = true;
		pane.scrollTop += text.getBoundingClientRect().top - pane.getBoundingClientRect().top - 16;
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

	/** Under the button the caret opens it from, on the page and not the screen, so it scrolls with it. */
	function place(event: ToggleEvent): void {
		const at = formats?.previousElementSibling?.getBoundingClientRect();
		if (event.newState !== 'open' || !formats || !at) return;
		formats.style.insetBlockStart = `${at.bottom + window.scrollY}px`;
		formats.style.insetInlineEnd = `${document.documentElement.clientWidth - at.right}px`;
	}

	async function mend(): Promise<void> {
		paged = false;
		await tick();
		void editor?.focusField(marked[0]);
	}

	function download(format: 'pdf' | 'docx'): void {
		if (formats?.matches(':popover-open')) formats.hidePopover();
		if (marked.length) return void mend();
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

	async function choose(next: View | 'Preview'): Promise<void> {
		if (next === 'Preview' && timer !== undefined) recompile();
		paged = next === 'Preview';
		if (next !== 'Preview') show(next);
		await tick();
		toText();
	}

	async function picked(at: Parameters<NonNullable<typeof editor>['setCaret']>[0]): Promise<void> {
		if (!editor) return;
		paged = false;
		placed = true;
		await tick();
		editor?.setCaret(at);
	}

	function show(next: View): void {
		if (next === view || !quill || !doc) return;
		if (timer !== undefined) recompile();
		if (next !== 'Editor' && written[next] !== edits) {
			texts[next] = next === 'JSON' ? JSON.stringify(quill.toAuthoring(doc), null, 2) : doc.toMarkdown().replace(/^~~~yaml\n\$id: .*\n~~~\n\n?|^\$id: .*\n/gm, '');
			written[next] = edits;
		}
		view = next;
		marked = [];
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
		await choose(all[(all.indexOf(shown) + step + all.length) % all.length]);
		tabs[shown]?.focus();
	}
</script>

{#snippet spinner(label: string)}
	<div class="loading" role="status" aria-label={label}><span></span></div>
{/snippet}

{#snippet tab(way: View | 'Preview')}
	<button
		bind:this={tabs[way]}
		bind:offsetWidth={null, (width) => way === 'Preview' && (previewTab = width)}
		class={{ 'qm-switch': way === 'Preview' }}
		type="button"
		role="tab"
		id="way-{way}"
		aria-selected={shown === way}
		aria-controls={way === 'Preview' ? 'page' : 'way'}
		tabindex={shown === way ? 0 : -1}
		onclick={() => choose(way)}
		onkeydown={stepped}
	>
		{way}
	</button>
{/snippet}

<div class="qm-embed not-content">
	<header class="qm-bar qm-head">
		<div class="qm-tabs" role="tablist" aria-label="Ways to write the {name.toLowerCase()}">
			{#each views as way (way)}{@render tab(way)}{/each}
			{@render tab('Preview')}
		</div>
		{@render picker()}
		<div class="qm-verbs">
			<div class="qm-pair">
				<button class="qm-control qm-lead" type="button" disabled={!session || refusal !== ''} onclick={() => download('pdf')}>Download PDF</button>
				<button class="qm-control qm-lead qm-caret" type="button" popovertarget="formats" aria-label="More formats" disabled={!session || refusal !== ''}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
				</button>
				<div class="qm-dropdown" id="formats" popover="auto" bind:this={formats} onbeforetoggle={place}>
					<button class="qm-control" type="button" onclick={() => download('docx')}>Download Word</button>
				</div>
			</div>
		</div>
	</header>
	<div class="qm-split qm-seam" data-qm-show={paged ? 2 : 1}>
		<div id="way" role="tabpanel" aria-labelledby="way-{view}">
			<div class="way">
				<div class="surface" bind:this={surface}>
					{#if view === 'Editor'}
						{#if drawn && quill && doc}
							<VisualEditor bind:this={editor} class="qm-pane" {doc} {quill} onChange={edited} onFieldErrors={(fields) => (marked = fields)} />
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
				<!-- What is wrong with a text stands under it, where a narrow screen shows no page. -->
				<p class={['said', { refused: refusal !== '' }]} role="status">{view === 'Editor' ? (previewTab > 0 ? refusal : '') : refusal || warning}</p>
			</div>
		</div>
		<section class="qm-sheet" id="page" aria-label="The rendered page">
			<div role="status">
				{#if marked.length}
					<p class="qm-strip">
						<button type="button" onclick={mend}>{marked.length === 1 ? '1 field needs fixing' : `${marked.length} fields need fixing`}</button>
					</p>
				{:else if refusal}
					<p class="qm-strip">
						<span>{session ? 'Couldn’t update the preview' : 'Couldn’t open the preview'}</span>
						{#if view === 'Editor'}<span class="qm-status">{refusal}</span>{/if}
					</p>
				{/if}
			</div>
			{#if drawn && session}
				<Preview bind:this={preview} {session} onPick={picked} />
			{:else if !refusal}
				{@render spinner('Loading the page')}
			{/if}
		</section>
	</div>
</div>

<style>
	.qm-embed {
		--qm-bg: var(--qd-panel);
		--qm-fg: var(--qd-ink);
		--qm-font: var(--sl-font);
		--qm-font-mono: var(--qd-mono);
		--qm-tail: 1rem;
		box-shadow: 0 30px 60px -40px rgb(0 0 0 / 0.35);
	}
	/* The page is what the ways to write it make, so its tab stands apart from theirs. */
	.qm-tabs > .qm-switch {
		position: relative;
		color: var(--qd-accent);
	}
	.qm-tabs > .qm-switch::before {
		content: '';
		position: absolute;
		inset-block: 0.5rem;
		inset-inline-start: -1px;
		border-inline-start: 1px solid color-mix(in oklab, var(--qd-ink) 25%, transparent);
	}
	.qm-tabs > .qm-switch[aria-selected='true']::before {
		opacity: 0;
	}
	/* The picker stands in the middle of the box while both panes show. */
	@container qm-embed (width >= 50rem) {
		.qm-head {
			display: grid;
			grid-template-columns: 1fr auto 1fr;
		}
		.qm-tabs {
			justify-self: start;
		}
	}
	.qm-dropdown {
		position: absolute;
	}
	.way {
		display: flex;
		flex-direction: column;
		height: 100%;
	}
	.qm-embed :global(.qm-editor),
	.way {
		background: var(--qd-paper);
	}
	.qm-embed :global(.qm-preview),
	.qm-sheet {
		background: var(--qd-desk);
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
		color: light-dark(#9e1518, #f9786c);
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
	}
</style>
