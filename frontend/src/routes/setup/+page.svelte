<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Failure } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, locales } from '#lib/paraglide/runtime.js';
	import TotpEnrol from '#lib/totp/TotpEnrol.svelte';
	import { Button, Cell, ListGroup, Notice, SegmentedControl, TextField } from '#lib/ui/index.ts';

	let { data } = $props();

	// Step 1, the new password, is done on /password before the setup starts.
	type Step = 'instance' | 'totp' | 'sso' | 'car';
	const steps: Step[] = $derived(
		data.instance?.oidc_enabled ? ['instance', 'totp', 'sso', 'car'] : ['instance', 'totp', 'car']
	);
	let index = $state(0);
	const step = $derived(steps[index]);

	let name = $state('');
	let language = $state(getLocale());
	let currency = $state('');
	let busy = $state(false);
	let message = $state('');
	// Step "totp": already on (back from a later step), or being set up now.
	let totpOn = $state(false);
	let enrolling = $state(false);
	let errors = $state<Record<string, string>>({});

	const languageNames: Record<string, string> = { de: 'Deutsch', en: 'English' };
	const languageOptions = locales.map((value) => ({
		value,
		label: languageNames[value] ?? value,
		lang: value
	}));
	// Proposals only; any ISO 4217 code can be typed.
	const commonCurrencies = ['CHF', 'EUR', 'USD', 'GBP', 'SEK', 'NOK', 'DKK', 'PLN', 'CZK', 'HUF'];

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	async function fail(failure: Failure) {
		const target = redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			return;
		}
		errors = fieldErrors(failure);
		message = failureMessage(failure);
	}

	onMount(async () => {
		try {
			const settings = await api.instanceSettings();
			name = settings.instance_name;
			currency = settings.default_currency;
			totpOn = (await api.totpStatus()).enabled;
		} catch (caught) {
			await fail(failureOf(caught));
		}
	});

	async function saveInstance(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			await api.updateInstanceSettings({
				instance_name: name,
				default_language: language,
				default_currency: currency.trim().toUpperCase()
			});
			index += 1;
		} catch (caught) {
			await fail(failureOf(caught));
		} finally {
			busy = false;
		}
	}

	function leaveTotp(by: number) {
		enrolling = false;
		index += by;
	}

	function totpDone() {
		totpOn = true;
		enrolling = false;
		index += 1;
	}

	async function finish() {
		busy = true;
		message = '';
		try {
			await api.completeSetup();
			await goto(resolve('/'), { invalidateAll: true });
		} catch (caught) {
			await fail(failureOf(caught));
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<p class="step">
		{m.setup_step({ current: String(index + 2), total: String(steps.length + 1) })}
	</p>

	{#if step === 'instance'}
		<h1 class="page-title">{m.setup_instance_title()}</h1>
		<p class="page-intro">{m.setup_instance_intro()}</p>
		<form onsubmit={saveInstance}>
			<ListGroup>
				<Cell>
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
				<Cell>
					<SegmentedControl
						label={m.setup_language()}
						options={languageOptions}
						bind:value={language}
					/>
				</Cell>
				<Cell>
					<TextField
						label={m.setup_currency()}
						bind:value={currency}
						list="currencies"
						maxlength={3}
						autocomplete="off"
						autocapitalize="characters"
						spellcheck="false"
						hint={m.setup_currency_hint()}
						error={error('default_currency') ?? error('default_language')}
						required
					/>
					<datalist id="currencies">
						{#each commonCurrencies as code (code)}<option value={code}></option>{/each}
					</datalist>
				</Cell>
			</ListGroup>
			{#if message}<Notice>{message}</Notice>{/if}
			<div class="actions">
				<Button type="submit" disabled={busy}>{m.action_continue()}</Button>
			</div>
		</form>
	{:else if step === 'totp'}
		<h1 class="page-title">{m.setup_totp_title()}</h1>
		{#if totpOn}
			<Notice tone="info">{m.setup_totp_on()}</Notice>
			<div class="actions">
				<Button onclick={() => (index += 1)}>{m.action_continue()}</Button>
				<Button variant="plain" onclick={() => (index -= 1)}>{m.action_back()}</Button>
			</div>
		{:else}
			<p class="page-intro">{m.setup_totp_text()}</p>
			{#if enrolling}
				<TotpEnrol ondone={totpDone} />
			{/if}
			<div class="actions">
				{#if !enrolling}
					<Button onclick={() => (enrolling = true)}>{m.totp_setup_start()}</Button>
				{/if}
				<Button variant="plain" onclick={() => leaveTotp(1)}>
					{m.action_skip()}
				</Button>
				<Button variant="plain" onclick={() => leaveTotp(-1)}>
					{m.action_back()}
				</Button>
			</div>
		{/if}
	{:else}
		{#if step === 'sso'}
			<h1 class="page-title">{m.setup_sso_title()}</h1>
			<p class="page-intro">
				{m.setup_sso_text({ provider: data.instance?.oidc_name ?? m.setup_sso_title() })}
			</p>
		{:else}
			<h1 class="page-title">{m.setup_car_title()}</h1>
			<p class="page-intro">{m.setup_car_text()}</p>
		{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			{#if index === steps.length - 1}
				<Button onclick={finish} disabled={busy}>{m.setup_finish()}</Button>
			{:else}
				<Button onclick={() => (index += 1)}>{m.action_skip()}</Button>
			{/if}
			<Button variant="plain" onclick={() => (index -= 1)}>{m.action_back()}</Button>
		</div>
	{/if}
</main>

<style>
	.step {
		padding-top: var(--space-5);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		text-transform: uppercase;
	}
	.step + :global(.page-title) {
		padding-top: var(--space-2);
	}
</style>
