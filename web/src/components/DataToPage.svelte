<script lang="ts">
	import { onDestroy } from 'svelte';
	import type { Document, LiveSession, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { init, Preview, VisualEditor } from '@quillmark/svelte';
	import { tree } from '../demo/tree';

	interface Props {
		/** The quill's text files, by path. */
		files: Record<string, string>;
		/** The URLs of its other files, by path. */
		assets: Record<string, string>;
		/** The document the editor opens on. */
		markdown: string;
	}

	const { files, assets, markdown }: Props = $props();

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
		try {
			preview?.refresh(session.update(doc));
			refusal = '';
			warning = flagged(quill, doc);
		} catch (err) {
			refusal = said(err);
		}
	}

	function download(): void {
		if (timer !== undefined) recompile();
		if (!session || refusal) return;
		try {
			const [pdf] = session.render({ format: 'pdf' }).artifacts;
			const link = document.createElement('a');
			link.href = URL.createObjectURL(new Blob([new Uint8Array(pdf.bytes)], { type: 'application/pdf' }));
			link.download = 'invoice.pdf';
			link.click();
			URL.revokeObjectURL(link.href);
		} catch (err) {
			refusal = said(err);
		}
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
	<div class="panes">
		<div class="way">
			<div class="surface">
				{#if quill && doc}
					<VisualEditor class="qm-pane" {doc} {quill} onChange={edited} />
				{/if}
			</div>
			<p class="said" class:refused={refusal !== ''} role="status">{refusal || warning}</p>
		</div>
		<section class="sheet" class:stale={refusal !== ''} aria-label="The rendered page">
			{#if session}
				<Preview bind:this={preview} {session} />
			{:else if !refusal}
				<p class="loading">Loading…</p>
			{/if}
		</section>
	</div>
</div>
<p class="after not-content">
	<button type="button" disabled={!session || refusal !== ''} onclick={download}>Download this invoice as a PDF</button>
</p>

<style>
	.app {
		--qm-bg: var(--qd-panel);
		--qm-fg: var(--qd-ink);
		--qm-font: var(--sl-font);
		--qm-tail: 1rem;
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
		--app-danger: #f9786c;
	}
	.after {
		margin: 0.75rem 0 0;
		text-align: end;
	}
	button {
		margin: 0;
		border: 0;
		padding: 0.5rem 0;
		background: none;
		color: var(--qd-quiet);
		font: 500 0.875rem/1.25 var(--sl-font);
		cursor: pointer;
	}
	button:hover:not(:disabled) {
		color: var(--qd-ink);
	}
	button:disabled {
		opacity: 0.45;
		cursor: default;
	}
	button:focus-visible {
		outline: 1.5px solid var(--qd-ink);
		outline-offset: 2px;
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
	@media (max-width: 50rem) {
		.panes {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: calc((100cqi - 4rem) * 11 / 8.5 + 2rem) 24rem;
		}
		.sheet {
			order: -1;
			border-inline-start: 0;
			border-bottom: 1px solid var(--qd-rule);
		}
	}
</style>
