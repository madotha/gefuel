<script lang="ts">
	import { onMount } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { api } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';

	/** The page of price links, on or off for the whole instance. Like the switches for sharing it counts at once. */

	/** As the server has it; null: not known yet. */
	let saved = $state<boolean | null>(null);
	/** As shown: moves with the tap, and back when it is refused. */
	let shown = $state(false);
	let notice = $state('');
	const action = new ServerAction();
	const loading = new ServerAction();

	const load = () =>
		loading.run(async () => {
			saved = shown = (await api.instanceSettings()).fuel_price_links;
		});
	onMount(load);

	async function toggle(on: boolean) {
		shown = on;
		notice = '';
		await action.run(async () => {
			// The rest of the settings is sent back as it is now.
			const { instance_name, default_language, default_currency } = await api.instanceSettings();
			const settings = await api.updateInstanceSettings({
				instance_name,
				default_language,
				default_currency,
				fuel_price_links: on
			});
			saved = settings.fuel_price_links;
			// The rest of the app reads in the account whether the page is on.
			await refreshAll();
			notice = m.sharing_switch_saved();
		});
		shown = saved ?? false;
	}
</script>

<ListGroup id="fuel-prices" header={m.admin_prices_header()} footer={m.admin_prices_hint()}>
	<Cell>
		<SwitchRow
			label={m.admin_prices_label()}
			disabled={saved === null || action.busy}
			bind:checked={() => shown, (on) => void toggle(on)}
		/>
	</Cell>
</ListGroup>
{#if notice}<Notice tone="info">{notice}</Notice>{/if}
{#if action.message}<Notice>{action.message}</Notice>{/if}
{#if loading.message}
	<Notice>{loading.message}</Notice>
	<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>
{/if}
