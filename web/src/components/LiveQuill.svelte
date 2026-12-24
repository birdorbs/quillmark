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
	{:else if ws && quill && doc && now}
		<div class="pane">
			<VisualEditor bind:this={editor} class="qm-pane" {doc} {quill} diagnostics={now.diagnostics} {...ws.editor} />
		</div>
		<div class="pane page">
			{#if now.session}
				<Preview bind:this={preview} session={now.session} {...ws.preview} />
			{:else}
				<p>Loading the page…</p>
			{/if}
		</div>
	{:else}
		<p>Loading the editor…</p>
	{/if}
</div>

<style>
	.live {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(18rem, 1fr));
		grid-auto-rows: 32rem;
		overflow: hidden;
		border: 1px solid var(--qd-rule);
		border-radius: 12px;
	}
	.pane {
		min-width: 0;
		min-height: 0;
	}
	.pane > :global(*) {
		height: 100%;
	}
	.page {
		background: var(--qd-desk);
	}
</style>
