<script lang="ts">
	import { tick } from 'svelte';
	import type { DemoDocument } from '../demo/documents';
	import DataToPage from './DataToPage.svelte';

	const { documents }: { documents: DemoDocument[] } = $props();

	let at = $state(0);
	let select = $state<HTMLSelectElement>();
	const open = $derived(documents[at]);

	/** Each document mounts a demo of its own, picker included, so the new picker takes the focus. */
	async function pick(event: Event & { currentTarget: HTMLSelectElement }): Promise<void> {
		at = event.currentTarget.selectedIndex;
		await tick();
		select?.focus();
	}
</script>

{#snippet picker()}
	<select bind:this={select} aria-label="Document" value={open.name} onchange={pick}>
		{#each documents as { name } (name)}
			<option>{name}</option>
		{/each}
	</select>
{/snippet}

{#key open}
	<DataToPage files={open.files} assets={open.assets} markdown={open.markdown} name={open.name} atText={open.atText} {picker} />
{/key}

<style>
	select {
		appearance: none;
		min-height: 2.25rem;
		margin: 0;
		padding: 0 1.875rem 0 0.75rem;
		border: 0;
		border-radius: 8px;
		background: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' fill='none' stroke='%2371717a' stroke-width='1.75' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m4 6 4 4 4-4'/%3E%3C/svg%3E")
			right 0.5rem center / 1rem no-repeat;
		field-sizing: content;
		color: var(--qd-ink);
		font: 600 1rem/1.25 var(--sl-font);
		cursor: pointer;
	}
	select:hover {
		background-color: var(--app-track);
	}
	select:focus-visible {
		outline: 1.5px solid var(--qd-ink);
		outline-offset: 2px;
	}
	option {
		background: var(--qd-panel);
		color: var(--qd-ink);
	}
</style>
