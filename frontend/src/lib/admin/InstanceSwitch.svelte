<script lang="ts">
	import { onMount } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { api, type InstanceSettings } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';

	/** One part of the app, on or off for the whole instance. Like the switches for sharing it counts at once. */
	interface Props {
		setting:
			| 'fuel_price_links'
			| 'costs_enabled'
			| 'push_enabled'
			| 'photos_enabled'
			| 'access_keys_enabled'
			| 'station_finder'
			| 'mail_reminders'
			| 'telegram_reminders'
			| 'discord_reminders';
		/** Stable: an address can point to it. */
		id: string;
		/** None: it belongs to the one before it. */
		header?: string;
		label: string;
		hint: string;
		/** What is true besides with the settings as they are now. */
		also?: (settings: InstanceSettings) => string | null;
	}

	let { setting, id, header, label, hint, also }: Props = $props();

	/** As the server has it; null: not known yet. */
	let saved = $state<boolean | null>(null);
	/** As shown: moves with the tap, and back when it is refused. */
	let shown = $state(false);
	let addition = $state<string | null>(null);
	let notice = $state('');
	const action = new ServerAction();
	const loading = new ServerAction();

	const load = () =>
		loading.run(async () => {
			const settings = await api.instanceSettings();
			saved = shown = settings[setting];
			addition = also?.(settings) ?? null;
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
				[setting]: on
			});
			saved = settings[setting];
			// The rest of the app reads in the account whether it is on.
			await refreshAll();
			notice = m.sharing_switch_saved();
		});
		shown = saved ?? false;
	}
</script>

<ListGroup {id} {header} footer={addition ? `${hint} ${addition}` : hint}>
	<Cell>
		<SwitchRow
			{label}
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
