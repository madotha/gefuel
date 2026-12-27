<script lang="ts">
	import InstanceSwitch from '#lib/admin/InstanceSwitch.svelte';
	import Section from '#lib/admin/Section.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import SharingSwitches from '#lib/sharing/SharingSwitches.svelte';

	/** What the app offers everybody; another part to switch on or off goes here, too. */
	let { data } = $props();
</script>

<Section title={m.admin_group_features()}>
	{#if data.me}<SharingSwitches me={data.me} />{/if}
	<InstanceSwitch
		setting="costs_enabled"
		id="costs"
		header={m.admin_costs_header()}
		label={m.admin_costs_label()}
		hint={m.admin_costs_hint()}
	/>
	<InstanceSwitch
		setting="push_enabled"
		id="push"
		header={m.push_title()}
		label={m.admin_push_label()}
		hint={m.admin_push_hint()}
	/>
	<InstanceSwitch
		setting="station_finder"
		id="stations"
		header={m.admin_finder_header()}
		label={m.admin_finder_label()}
		hint={m.admin_finder_hint()}
		also={({ map_picture }) => (map_picture === 'osm' ? m.admin_finder_live() : null)}
	/>
	<InstanceSwitch
		setting="fuel_price_links"
		id="fuel-prices"
		header={m.admin_prices_header()}
		label={m.admin_prices_label()}
		hint={m.admin_prices_hint()}
	/>
</Section>
