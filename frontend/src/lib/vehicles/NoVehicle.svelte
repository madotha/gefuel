<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, EmptyState, Icon, InfoCard } from '#lib/ui/index.ts';

	/** The user has no vehicle in use: none at all, or only archived ones. */
	interface Props {
		vehicles: Vehicle[];
		/** The archive stands right below. */
		inList?: boolean;
	}

	let { vehicles, inList = false }: Props = $props();

	const archive = $derived(vehicles.length > 0);

	// A vehicle shared meanwhile appears by itself when the app comes back to the foreground.
	function refresh() {
		if (document.visibilityState === 'visible') void invalidateAll();
	}
</script>

<svelte:document onvisibilitychange={refresh} />

<div class="stack">
	<EmptyState
		title={archive ? m.home_all_archived_title() : m.home_no_vehicle_title()}
		text={archive ? m.home_all_archived_text() : m.home_no_vehicle_text()}
	>
		{#snippet action()}
			<Button variant="light" size="large" href={resolve('/vehicles/new')}>
				<Icon name="plus" size={20} weight={2.6} />
				{m.home_no_vehicle_action()}
			</Button>
			{#if archive && !inList}
				<Button variant="ghost" size="large" href={resolve('/vehicles')}>{m.archive_show()}</Button>
			{:else}
				<Button variant="ghost" size="large" href={resolve('/settings/import')}>
					{m.import_from_table()}
				</Button>
			{/if}
		{/snippet}
	</EmptyState>
	{#if !archive}
		<InfoCard icon="users" title={m.home_shared_title()} text={m.home_shared_text()} />
	{/if}
</div>
