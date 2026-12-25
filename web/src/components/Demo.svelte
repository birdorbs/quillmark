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
	<select bind:this={select} class="qm-control qm-pick" aria-label="Document" value={open.name} onchange={pick}>
		{#each documents as { name } (name)}
			<option>{name}</option>
		{/each}
	</select>
{/snippet}

{#key open}
	<DataToPage files={open.files} assets={open.assets} markdown={open.markdown} name={open.name} atText={open.atText} {picker} />
{/key}
