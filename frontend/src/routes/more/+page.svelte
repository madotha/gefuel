<script lang="ts">
	import { resolve } from '$app/paths';
	import ThemeSwitch from '#lib/appearance/ThemeSwitch.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { GUIDE } from '#lib/about/links.ts';
	import { install } from '#lib/pwa/install.svelte.ts';
	import SignOut from '#lib/offline/SignOut.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { inbox } from '#lib/inbox/inbox.svelte.ts';
	import { bellText } from '#lib/inbox/rules.ts';
	import { finderEnabled } from '#lib/finder/enabled.ts';
	import { countryNow } from '#lib/prices/choice.svelte.ts';
	import { pricesEnabled } from '#lib/prices/enabled.ts';
	import { countryName } from '#lib/prices/texts.ts';
	import MoreSearch from '#lib/search/MoreSearch.svelte';
	import { keyboard, search } from '#lib/search/search.svelte.ts';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import VehicleOverview from '#lib/vehicles/VehicleOverview.svelte';
	import { Cell, desktop, LanguageSwitch, ListGroup, PersonName, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const guess = $derived(
		countryNow(activeVehicle(data.vehicles, data.me?.default_vehicle_id)?.currency)
	);
</script>

{#if data.me && desktop.current}
	<!-- The list of the sections stands beside it (MoreNav); it opens on the first one. -->
	<VehicleOverview me={data.me} vehicles={data.vehicles} defaultId={data.defaultId} />
{:else if data.me}
	<main class="page">
		<TopBar title={m.more_title()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>

		<MoreSearch me={data.me} sso={data.instance?.oidc_enabled === true}>
			<ListGroup>
				<Cell icon="vehicle" label={m.vehicles_title()} href={resolve('/vehicles')} />
				{#if finderEnabled(data.me)}
					<Cell
						icon="fuel"
						label={m.finder_entry()}
						hint={m.finder_entry_hint()}
						href={resolve('/stations')}
					/>
				{/if}
				{#if pricesEnabled(data.me)}
					<Cell
						icon="pin"
						label={m.prices_nearby()}
						value={guess ? countryName(guess.country) : undefined}
						href={resolve('/prices')}
					/>
				{/if}
				<Cell
					icon="bell"
					label={m.inbox_title()}
					value={bellText(inbox.unread) || undefined}
					href={resolve('/inbox')}
				/>
				<Cell icon="settings" label={m.home_settings()} href={resolve('/settings')} />
				{#if data.me.is_admin}
					<Cell icon="shield" label={m.home_admin()} href={resolve('/admin')} />
				{/if}
			</ListGroup>

			<ListGroup header={m.home_account_title()}>
				<Cell label={m.home_signed_in_as()}>
					<PersonName displayName={data.me.display_name} username={data.me.username} end />
				</Cell>
			</ListGroup>
			<SignOut userId={data.me.id} size="large" />

			<ThemeSwitch userId={data.me.id} />

			<ListGroup id="help" header={m.help_title()} footer={m.help_note()}>
				<Cell
					icon="help"
					label={m.help_guide()}
					hint={m.help_guide_hint()}
					href={GUIDE}
					external={m.about_opens()}
				/>
				{#if !install.installed}
					<Cell icon="install" label={m.install_title()} href={resolve('/install')} />
				{/if}
				{#if keyboard.current}
					<Cell icon="keyboard" label={m.keys_title()} popup onclick={() => (search.keys = true)} />
				{/if}
				<Cell icon="info" label={m.about_title()} href={resolve('/about')} />
			</ListGroup>
			<LanguageSwitch />
		</MoreSearch>
	</main>
{/if}
