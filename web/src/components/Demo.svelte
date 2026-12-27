<script lang="ts">
	import type { DemoDocument } from '../demo/documents';
	import DataToPage from './DataToPage.svelte';

	const { documents }: { documents: DemoDocument[] } = $props();

	let at = $state(0);
	const open = $derived(documents[at]);
</script>

{#snippet picker()}
	<!-- One select stays mounted across documents: iOS opens a select's menu when a script focuses it, so a remounted one could not take the focus back. -->
	<select class="qm-control qm-pick" aria-label="Document" value={open.name} onchange={(event) => (at = event.currentTarget.selectedIndex)}>
		{#each documents as { name } (name)}
			<option>{name}</option>
		{/each}
	</select>
{/snippet}

<DataToPage files={open.files} assets={open.assets} markdown={open.markdown} name={open.name} atText={open.atText} {picker} />
