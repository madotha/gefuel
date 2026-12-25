<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, EmptyState, Icon, InfoCard } from '#lib/ui/index.ts';

	// A vehicle shared meanwhile appears by itself when the app comes back to the foreground.
	function refresh() {
		if (document.visibilityState === 'visible') void invalidateAll();
	}
</script>

<svelte:document onvisibilitychange={refresh} />

<div class="stack">
	<EmptyState title={m.home_no_vehicle_title()} text={m.home_no_vehicle_text()}>
		{#snippet action()}
			<Button variant="light" size="large" href={resolve('/vehicles/new')}>
				<Icon name="plus" size={20} weight={2.6} />
				{m.home_no_vehicle_action()}
			</Button>
			<Button variant="ghost" size="large" href={resolve('/settings/import')}>
				{m.import_from_table()}
			</Button>
		{/snippet}
	</EmptyState>
	<InfoCard icon="users" title={m.home_shared_title()} text={m.home_shared_text()} />
</div>
