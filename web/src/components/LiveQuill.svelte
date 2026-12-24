<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import type { Document, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { loadSuite } from '@quillmark/fonts';
	import { createWorkspace, init, Preview, VisualEditor } from '@quillmark/svelte';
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

	type Workspace = ReturnType<typeof createWorkspace>;

	let editor = $state.raw<ReturnType<typeof VisualEditor>>();
	let preview = $state.raw<ReturnType<typeof Preview>>();
	let quill = $state.raw<Quill>();
	let doc = $state.raw<Document>();
	let ws = $state.raw<Workspace>();
	let now = $state.raw<Workspace['state']>();
	let failure = $state('');
	let gone = false;

	const engine = loadSuite().then((fonts) => new Engine({ fonts }));

	Promise.all([init(), tree(files, assets)])
		.then(([{ Quill }, loaded]) => {
			if (gone) return;
			quill = Quill.fromTree(loaded);
			doc = quill.parse(markdown);
			ws = createWorkspace({
				engine,
				quill,
				doc,
				editor: () => editor,
				preview: () => preview,
				onState: (next) => (now = next)
			});
			now = ws.state;
		})
		.catch((err) => (failure = err instanceof Error ? err.message : String(err)));

	onDestroy(() => {
		gone = true;
		void ws?.dispose(tick).then(() => {
			doc?.free();
			quill?.free();
		});
	});
</script>

<div class="live not-content">
	{#if failure}
		<p role="alert">{failure}</p>
	{:else}
		<div class="panes">
			<div class="pane">
				{#if ws && quill && doc && now}
					<VisualEditor bind:this={editor} class="qm-pane" {doc} {quill} diagnostics={now.diagnostics} {...ws.editor} />
				{/if}
			</div>
			<div class="pane page">
				{#if ws && now?.session}
					<Preview bind:this={preview} session={now.session} {...ws.preview} />
				{:else}
					<p>Loading…</p>
				{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	.live {
		--qm-bg: var(--qd-panel);
		--qm-fg: var(--qd-ink);
		--qm-font: var(--sl-font);
		--qm-tail: 1rem;
		container-type: inline-size;
		overflow: hidden;
		border: 1px solid var(--qd-rule);
		border-radius: 12px;
		background: var(--qd-paper);
		color: var(--qd-ink);
		font: 400 0.875rem/1.25 var(--sl-font);
	}
	.panes {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		/* A letter page at the preview's width, with the preview's margins. */
		grid-template-rows: max(32rem, calc((50cqi - 4rem) * 11 / 8.5 + 2rem));
	}
	.pane {
		min-width: 0;
		min-height: 0;
	}
	.pane > :global(.qm-editor),
	.pane > :global(.qm-preview) {
		height: 100%;
	}
	.pane > :global(.qm-editor) {
		background: var(--qd-paper);
	}
	.page {
		border-inline-start: 1px solid var(--qd-rule);
		background: var(--qd-desk);
	}
	.page > :global(.qm-preview) {
		background: var(--qd-desk);
	}
	p {
		margin: 0;
		padding: 1rem;
		color: var(--qd-quiet);
	}
	@container (max-width: 36rem) {
		.panes {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: calc((100cqi - 4rem) * 11 / 8.5 + 2rem) 24rem;
		}
		.page {
			order: -1;
			border-inline-start: 0;
			border-block-end: 1px solid var(--qd-rule);
		}
	}
</style>
