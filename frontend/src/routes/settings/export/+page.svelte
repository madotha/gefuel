<script lang="ts">
	import ExportSection from '#lib/export/ExportSection.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { TopBar } from '#lib/ui/index.ts';

	// A section of "More" on the desktop. On the phone the export is part of the settings, and nothing leads here but a
	// link or a window that became narrower.
	let { data } = $props();
</script>

{#if data.me}
	<main class="page">
		<TopBar
			title={m.export_section()}
			onback={() => void goto(resolve('/settings'), { replaceState: true })}
			backLabel={m.settings_title()}
			section
		/>
		<ExportSection vehicles={data.vehicles} page />
	</main>
{/if}
