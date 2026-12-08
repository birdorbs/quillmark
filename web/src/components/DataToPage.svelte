<script lang="ts">
	import { onDestroy } from 'svelte';
	import type { Document, LiveSession, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { init, Preview } from '@quillmark/svelte/preview';

	interface Props {
		/** The quill's files by path, as `Quill.fromTree` reads them. */
		files: Record<string, string>;
		/** The document the left side opens on. */
		markdown: string;
		/** The left side's file name. */
		name: string;
	}

	const { files, markdown, name }: Props = $props();

	let text = $state(markdown);
	let preview = $state.raw<ReturnType<typeof Preview>>();
	let session = $state.raw<LiveSession>();
	let refusal = $state('');
	let warning = $state('');
	let quill: Quill | undefined;
	let doc: Document | undefined;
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
			const d = (doc = q.parse(text));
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

	function typed(): void {
		clearTimeout(timer);
		timer = setTimeout(recompile, 150);
	}

	function recompile(): void {
		if (!quill || !session) return;
		let next: Document | undefined;
		try {
			next = quill.parse(text);
			preview?.refresh(session.update(next));
			doc?.free();
			doc = next;
			refusal = '';
			warning = flagged(quill, next);
		} catch (err) {
			if (next && next !== doc) next.free();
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

<div class="press not-content">
	<section class="side data">
		<header><span class="file">{name}</span><span class="hint">edit me</span></header>
		<textarea
			bind:value={text}
			oninput={typed}
			spellcheck="false"
			autocapitalize="off"
			autocomplete="off"
			aria-label="The document's data, as Quillmark Markdown"
		></textarea>
		<p class="status" class:refused={refusal !== ''} class:warned={refusal === '' && warning !== ''} role="status">
			{refusal || warning || 'Rendered in your browser by the engine that runs in Rust and Python.'}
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
	textarea {
		flex: 1;
		min-height: 26rem;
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
		textarea {
			min-height: 16rem;
		}
	}
</style>
