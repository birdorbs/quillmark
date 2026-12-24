<script lang="ts">
	import type { DemoDocument } from '../demo/documents';
	import DataToPage from './DataToPage.svelte';

	const { documents }: { documents: DemoDocument[] } = $props();

	let at = $state(0);
	const open = $derived(documents[at]);
</script>

<div class="demo not-content">
	<div class="bar">
		<div class="documents" role="group" aria-label="Document">
			{#each documents as { name }, i (name)}
				<button type="button" aria-pressed={i === at} onclick={() => (at = i)}>{name}</button>
			{/each}
		</div>
		<p>{open.hint}</p>
	</div>
	{#key open}
		<DataToPage files={open.files} assets={open.assets} markdown={open.markdown} name={open.name} atText={open.atText} />
	{/key}
	<p class="more"><a href="https://play.quillmark.dev/">Open the playground</a> for the full app.</p>
</div>

<style>
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.25rem 1.5rem;
		margin-block-end: 0.875rem;
	}
	.documents {
		display: flex;
		gap: 1.5rem;
	}
	button {
		margin: 0;
		padding: 0.375rem 0;
		border: 0;
		border-block-end: 2px solid transparent;
		background: none;
		font: 600 1.0625rem/1.4 var(--sl-font);
		color: var(--qd-quiet);
		cursor: pointer;
	}
	button:hover {
		color: var(--qd-ink);
	}
	button[aria-pressed='true'] {
		border-color: var(--qd-accent);
		color: var(--qd-ink);
	}
	button:focus-visible {
		outline: 2px solid var(--qd-ink);
		outline-offset: 3px;
	}
	p {
		margin: 0;
		font-size: 0.9375rem;
		line-height: 1.5;
		color: var(--qd-quiet);
	}
	.more {
		margin-block-start: 1rem;
	}
	.more a {
		color: var(--qd-ink);
		text-underline-offset: 0.2em;
	}
</style>
