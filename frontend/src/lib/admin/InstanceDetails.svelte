<script lang="ts">
	import { onMount } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { api, fieldErrors } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import { languages } from '#lib/ui/languages.ts';
	import { Button, Cell, ListGroup, Notice, SegmentedControl, TextField } from '#lib/ui/index.ts';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';

	/** The instance's name, default language and default currency, which the setup asked for. */

	let loaded = $state(false);
	let name = $state('');
	let language = $state('');
	let currency = $state('');
	let errors = $state<Record<string, string>>({});
	let notice = $state('');

	const loading = new ServerAction();
	const action = new ServerAction((failure) => {
		errors = fieldErrors(failure);
		return failureMessage(failure);
	});
	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	const load = () =>
		loading.run(async () => {
			const settings = await api.instanceSettings();
			name = settings.instance_name;
			language = settings.default_language;
			currency = settings.default_currency;
			loaded = true;
		});
	onMount(load);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		notice = '';
		await action.run(async () => {
			errors = {};
			// The switches are left out: they stay as they are.
			const saved = await api.updateInstanceSettings({
				instance_name: name,
				default_language: language,
				default_currency: currency.trim().toUpperCase()
			});
			name = saved.instance_name;
			currency = saved.default_currency;
			// The title of the window and the currency of new vehicles come from there.
			await refreshAll();
			notice = m.admin_instance_saved();
		});
	}
</script>

{#if loaded}
	<form onsubmit={save}>
		<ListGroup footer={m.admin_instance_hint()}>
			<Cell id="instance-name">
				<TextField
					label={m.setup_instance_name()}
					bind:value={name}
					maxlength={100}
					autocomplete="off"
					hint={m.setup_instance_name_hint()}
					error={error('instance_name')}
					required
				/>
			</Cell>
			<Cell id="instance-language">
				<SegmentedControl
					label={m.setup_language()}
					options={languages}
					error={error('default_language')}
					bind:value={language}
				/>
			</Cell>
			<Cell id="instance-currency">
				<CurrencyField
					label={m.setup_currency()}
					bind:value={currency}
					hint={m.setup_currency_hint()}
					error={error('default_currency')}
					required
				/>
			</Cell>
		</ListGroup>
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if action.message}<Notice>{action.message}</Notice>{/if}
		{#if !action.retry}
			<div class="actions">
				<Button type="submit" disabled={action.busy}>{m.admin_instance_save()}</Button>
			</div>
		{/if}
	</form>
	{#if action.retry}
		<Reauthenticate returnTo="admin" ondone={action.retry} oncancel={action.reset} />
	{/if}
{/if}
{#if loading.message}
	<Notice>{loading.message}</Notice>
	<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>
{/if}
