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
		setting="photos_enabled"
		id="photos"
		header={m.admin_photos_header()}
		label={m.admin_photos_label()}
		hint={m.admin_photos_hint()}
	/>
	<InstanceSwitch
		setting="push_enabled"
		id="push"
		header={m.push_title()}
		label={m.admin_push_label()}
		hint={m.admin_push_hint()}
	/>
	<InstanceSwitch
		setting="mail_reminders"
		id="mail"
		header={m.admin_channels_header()}
		label={m.admin_mail_label()}
		hint={m.admin_mail_hint()}
		also={({ mail_configured }) => (mail_configured ? null : m.admin_mail_missing())}
	/>
	<InstanceSwitch
		setting="telegram_reminders"
		id="telegram"
		label={m.admin_telegram_label()}
		hint={m.admin_telegram_hint()}
		also={({ telegram_configured }) => (telegram_configured ? null : m.admin_telegram_missing())}
	/>
	<InstanceSwitch
		setting="discord_reminders"
		id="discord"
		label={m.admin_discord_label()}
		hint={m.admin_discord_hint()}
	/>
	<InstanceSwitch
		setting="access_keys_enabled"
		id="access-keys"
		header={m.admin_keys_header()}
		label={m.admin_keys_label()}
		hint={m.admin_keys_hint()}
		also={({ access_key_count }) => m.admin_keys_count({ count: access_key_count })}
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
