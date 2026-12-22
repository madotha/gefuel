<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api/client.ts';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { dropDrafts } from '#lib/stops/draft.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, Cell, Icon, LanguageSwitch, ListGroup, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	async function logout() {
		// Even if the server cannot be reached, leave: the login page says what is wrong.
		await api.logout().catch(() => undefined);
		dropDrafts();
		toast.dismiss();
		lastLogin.failedCodeAttempts = 0;
		await goto(resolve('/login'), { invalidateAll: true });
	}
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.more_title()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>

		<ListGroup>
			<Cell icon="vehicle" label={m.vehicles_title()} href={resolve('/vehicles')} />
			<Cell icon="settings" label={m.home_settings()} href={resolve('/settings')} />
			{#if data.me.is_admin}
				<Cell icon="shield" label={m.home_admin()} href={resolve('/admin')} />
			{/if}
		</ListGroup>

		<ListGroup header={m.home_account_title()}>
			<Cell label={m.home_signed_in_as()} value={data.me.username} />
		</ListGroup>
		<Button variant="tinted" size="large" onclick={logout}>
			<Icon name="sign-out" size={20} />
			{m.action_logout()}
		</Button>

		<LanguageSwitch />
	</main>
{/if}
