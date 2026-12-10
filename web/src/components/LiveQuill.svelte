<script lang="ts">
	import { onDestroy, tick } from 'svelte';
	import type { Document, Quill } from '@quillmark/wasm';
	import { Engine } from '@quillmark/wasm';
	import { loadSuite } from '@quillmark/fonts';
	import { createWorkspace, init, Preview, VisualEditor } from '@quillmark/svelte';

	interface Props {
		/** The quill's files by path, as `Quill.fromTree` reads them. */
		files: Record<string, string>;
		/** The document the form opens on. */
		markdown: string;
	}

	const { files, markdown }: Props = $props();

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

	init()
		.then(({ Quill }) => {
			if (gone) return;
			const enc = new TextEncoder();
			quill = Quill.fromTree(new Map(Object.entries(files).map(([path, text]) => [path, enc.encode(text)])));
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
			<VisualEditor bind:this={editor} {doc} {quill} diagnostics={now.diagnostics} {...ws.editor} />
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
		gap: 1rem;
		border: 1px solid var(--sl-color-gray-5);
		border-radius: 0.5rem;
		padding: 1rem;
		min-height: 20rem;
	}
	.pane {
		min-width: 0;
	}
	.page {
		background: var(--sl-color-gray-6);
		border-radius: 0.25rem;
		padding: 0.5rem;
	}
</style>
