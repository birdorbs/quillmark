<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import type { AuthoringDocument, Document, LiveSession, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { init, Preview } from '@quillmark/svelte/preview';

	interface Props {
		/** The quill's files by path, as `Quill.fromTree` reads them. */
		files: Record<string, string>;
		/** The document the left side opens on. */
		markdown: string;
	}

	const { files, markdown }: Props = $props();

	const views = ['Markdown', 'Form', 'JSON'] as const;
	type View = (typeof views)[number];
	type TextView = Exclude<View, 'Form'>;

	let view = $state<View>('Markdown');
	const texts = $state<Record<TextView, string>>({ Markdown: markdown, JSON: '' });
	const tabs: Partial<Record<View, HTMLButtonElement>> = $state({});
	let Editor = $state.raw<typeof import('@quillmark/svelte').VisualEditor>();
	let edits = 0;
	const written: Record<TextView, number> = { Markdown: 0, JSON: -1 };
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

	init()
		.then(async ({ Quill }) => {
			if (gone) return;
			const enc = new TextEncoder();
			const q = (quill = Quill.fromTree(new Map(Object.entries(files).map(([path, body]) => [path, enc.encode(body)]))));
			const d = (doc = q.parse(markdown));
			warning = flagged(q, d);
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
			next = view === 'Form' ? doc : read(quill, view);
			preview?.refresh(session.update(next));
			if (next !== doc) doc.free();
			doc = next;
			edits += 1;
			if (view !== 'Form') written[view] = edits;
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

	async function show(next: View): Promise<void> {
		if (next === view || !quill || !doc) return;
		if (timer !== undefined) recompile();
		if (next === 'Form') {
			try {
				Editor ??= (await import('@quillmark/svelte')).VisualEditor;
			} catch (err) {
				refusal = said(err);
				return;
			}
			if (gone) return;
		} else if (written[next] !== edits) {
			texts[next] = next === 'JSON' ? JSON.stringify(quill.toAuthoring(doc), null, 2) : doc.toMarkdown().replace(/^\$(id: .*|kind: main)\n/gm, '');
			written[next] = edits;
		}
		view = next;
		refusal = '';
		if (next !== 'Form') {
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
		await show(views[(views.indexOf(view) + step + views.length) % views.length]);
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

<div class="press not-content">
	<section class="side data">
		<header class="ways">
			<div role="tablist" aria-label="Ways to fill in the invoice">
				{#each views as name (name)}
					<button
						bind:this={tabs[name]}
						type="button"
						role="tab"
						id="way-{name}"
						aria-selected={view === name}
						aria-controls="way"
						tabindex={view === name ? 0 : -1}
						onclick={() => show(name)}
						onkeydown={stepped}>{name}</button
					>
				{/each}
			</div>
			<span class="hint">edit me</span>
		</header>
		<div class="way" id="way" role="tabpanel" aria-labelledby="way-{view}">
			{#if view === 'Form'}
				{#if Editor && quill && doc}
					<Editor class="qm-pane" {doc} {quill} onChange={edited} />
				{/if}
			{:else}
				<textarea
					bind:value={texts[view]}
					oninput={edited}
					spellcheck="false"
					autocapitalize="off"
					autocomplete="off"
					aria-label="The invoice's data, as {view}"
				></textarea>
			{/if}
		</div>
		<p class="status" class:refused={refusal !== ''} class:warned={refusal === '' && warning !== ''} role="status">
			{refusal || warning || 'Every tab edits the same invoice, checked by the same rules.'}
		</p>
	</section>
	<section class="side page" aria-label="The rendered page">
		<header><span class="file">invoice.pdf</span></header>
		<div class="sheet" class:stale={refusal !== ''}>
			{#if session}
				<Preview bind:this={preview} {session} />
			{:else if !refusal}
				<p class="loading">Loading the typesetter…</p>
			{/if}
		</div>
	</section>
</div>

<style>
	.press {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 6fr);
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
	.page {
		border-inline-start: 1px solid var(--qd-rule);
		background: var(--qd-desk);
	}
	header {
		display: flex;
		justify-content: space-between;
		padding: 0.6rem 1rem;
		border-bottom: 1px solid var(--qd-rule);
		font: 500 0.75rem/1 var(--qd-mono);
		color: var(--qd-quiet);
	}
	.hint {
		color: var(--qd-ink);
	}
	.ways {
		align-items: center;
		padding-block: 0;
	}
	[role='tablist'] {
		display: flex;
		gap: 1.25rem;
	}
	[role='tab'] {
		margin: 0 0 -1px;
		padding: 0.6rem 0;
		border: 0;
		border-bottom: 2px solid transparent;
		background: none;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	[role='tab']:hover,
	[role='tab'][aria-selected='true'] {
		color: var(--qd-ink);
	}
	[role='tab'][aria-selected='true'] {
		border-bottom-color: var(--qd-accent);
	}
	[role='tab']:focus-visible {
		outline: 2px solid var(--qd-ink);
		outline-offset: 2px;
	}
	.way {
		position: relative;
		flex: 1;
		min-height: 26rem;
		--qm-bg: var(--qd-panel);
		--qm-fg: var(--qd-ink);
		--qm-accent: var(--qd-accent);
		--qm-tail: 1rem;
	}
	.way > :global(*) {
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
		outline: 2px solid var(--qd-ink);
		outline-offset: -2px;
	}
	.status {
		margin: 0;
		padding: 0.6rem 1rem;
		border-top: 1px solid var(--qd-rule);
		font: 400 0.75rem/1.4 var(--qd-mono);
		color: var(--qd-quiet);
	}
	.status.refused,
	.status.warned {
		max-height: 12rem;
		overflow: auto;
		white-space: pre-wrap;
		color: var(--qd-ink);
	}
	.status.refused {
		font-weight: 700;
	}
	.sheet {
		flex: 1;
		padding: 1.25rem;
		min-height: 26rem;
	}
	.stale {
		opacity: 0.45;
	}
	.loading {
		font: 400 0.8125rem/1.6 var(--qd-mono);
		color: var(--qd-quiet);
	}
	@media (max-width: 50rem) {
		.press {
			grid-template-columns: minmax(0, 1fr);
		}
		.page {
			border-inline-start: 0;
			border-top: 1px solid var(--qd-rule);
		}
		.way {
			min-height: 22rem;
		}
	}
</style>
