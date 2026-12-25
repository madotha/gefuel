<script lang="ts">
	import Section from '#lib/admin/Section.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import PriceSwitch from '#lib/prices/PriceSwitch.svelte';
	import SharingSwitches from '#lib/sharing/SharingSwitches.svelte';

	/** What the app offers everybody; another part to switch on or off goes here, too. */
	let { data } = $props();
</script>

<Section title={m.admin_group_features()}>
	{#if data.me}<SharingSwitches me={data.me} />{/if}
	<PriceSwitch />
</Section>
