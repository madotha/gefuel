<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		fieldErrors,
		redirectFor,
		type MapPicture,
		type Vehicle,
		type Failure
	} from '#lib/api/client.ts';
	import { failureMessage, fieldMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import InsecureNotice from '#lib/admin/InsecureNotice.svelte';
	import MapChoice from '#lib/admin/MapChoice.svelte';
	import AddVehicle from '#lib/vehicles/AddVehicle.svelte';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { reloadFresh } from '#lib/pwa/shell.ts';
	import { providerName } from '#lib/sso/name.ts';
	import SsoConnect from '#lib/sso/SsoConnect.svelte';
	import TotpEnrol from '#lib/totp/TotpEnrol.svelte';
	import { languages } from '#lib/ui/languages.ts';
	import {
		Button,
		Cell,
		ListGroup,
		Logo,
		Notice,
		SegmentedControl,
		TextField
	} from '#lib/ui/index.ts';

	let { data } = $props();

	// Step 1, the new password, is done on /password before the setup starts.
	/** Step "map": left out when the installation has decided it. */
	let pictureFixed = $state(false);
	type Step = 'instance' | 'map' | 'totp' | 'sso' | 'vehicle';
	const steps: Step[] = $derived([
		'instance',
		...(pictureFixed ? [] : (['map'] as const)),
		'totp',
		...(data.instance?.oidc_enabled ? (['sso'] as const) : []),
		'vehicle'
	]);
	let picture = $state<MapPicture>('none');
	let index = $state(0);
	/** Not before: the answers would replace what is typed, or lead to another step. */
	let ready = $state(false);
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
	// Step "sso": whether the account is linked already.
	let ssoLinked = $state(false);
	let ssoNotice = $state('');
	// Step "vehicle": added already (also before a reload), only the end of the setup is missing.
	let vehicle = $state<Vehicle | null>(null);
	const provider = $derived(providerName(data.instance));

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
			picture = settings.map_picture;
			pictureFixed = settings.map_picture_fixed;
			vehicle = (await api.vehicles())[0] ?? null;
			totpOn = (await api.totpStatus()).enabled;
			if (data.instance?.oidc_enabled) {
				ssoLinked = (await api.oidcStatus()).identities.length > 0;
				// Back from the provider (linked or not): continue at the single sign-on step.
				const oidcError = page.url.searchParams.get('oidc_error');
				const back = page.url.searchParams.get('oidc');
				if (oidcError || back === 'linked' || back === 'reauthenticated') {
					index = steps.indexOf('sso');
					if (oidcError) message = oidcErrorMessage(oidcError);
					if (back === 'reauthenticated') ssoNotice = m.sso_reauthenticated_notice();
				}
			}
		} catch (caught) {
			await fail(failureOf(caught));
		} finally {
			ready = true;
		}
	});

	/** The first two steps: the second one sends what the first one has with it. */
	async function saveInstance(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			await api.updateInstanceSettings({
				instance_name: name,
				default_language: language,
				default_currency: currency.trim().toUpperCase(),
				...(step === 'map' ? { map_picture: picture } : {})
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

	function leaveSso(by: number) {
		message = ssoNotice = '';
		index += by;
	}

	function leaveVehicle(by: number) {
		message = '';
		index += by;
	}

	function totpDone() {
		totpOn = true;
		enrolling = false;
		index += 1;
	}

	async function vehicleAdded(added: Vehicle) {
		vehicle = added;
		await finish();
	}

	async function finish() {
		busy = true;
		message = '';
		try {
			await api.completeSetup();
			if (picture === 'osm') {
				// The page was loaded before its picture was allowed.
				history.replaceState(history.state, '', resolve('/'));
				await reloadFresh();
				return;
			}
			await goto(resolve('/'), { invalidateAll: true });
		} catch (caught) {
			await fail(failureOf(caught));
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<div class="brand"><Logo size={64} /></div>
	{#if ready}
		<p class="step">
			{m.setup_step({ current: String(index + 2), total: String(steps.length + 1) })}
		</p>
	{/if}

	{#if !ready}
		<p class="page-intro" role="status">{m.setup_loading()}</p>
	{:else if step === 'instance'}
		<h1 class="page-title">{m.setup_instance_title()}</h1>
		<p class="page-intro">{m.setup_instance_intro()}</p>
		<InsecureNotice />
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
					<SegmentedControl label={m.setup_language()} options={languages} bind:value={language} />
				</Cell>
				<Cell>
					<CurrencyField
						label={m.setup_currency()}
						bind:value={currency}
						hint={m.setup_currency_hint()}
						error={error('default_currency') ?? error('default_language')}
						required
					/>
				</Cell>
			</ListGroup>
			{#if message}<Notice>{message}</Notice>{/if}
			<div class="actions">
				<Button type="submit" disabled={busy}>{m.action_continue()}</Button>
			</div>
		</form>
	{:else if step === 'map'}
		<h1 class="page-title">{m.setup_map_title()}</h1>
		<p class="page-intro">{m.setup_map_text()}</p>
		<form onsubmit={saveInstance}>
			<MapChoice bind:picture footer={picture === 'own' ? m.setup_map_countries() : undefined} />
			{#if message}<Notice>{message}</Notice>{/if}
			<div class="actions">
				<Button type="submit" disabled={busy}>{m.action_continue()}</Button>
				<Button variant="tinted" onclick={() => (index -= 1)}>{m.action_back()}</Button>
			</div>
		</form>
	{:else if step === 'totp'}
		<h1 class="page-title">{m.setup_totp_title()}</h1>
		{#if totpOn}
			<Notice tone="info">{m.setup_totp_on()}</Notice>
			<div class="actions">
				<Button onclick={() => (index += 1)}>{m.action_continue()}</Button>
				<Button variant="tinted" onclick={() => (index -= 1)}>{m.action_back()}</Button>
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
				<Button variant="tinted" onclick={() => leaveTotp(1)}>
					{m.action_skip()}
				</Button>
				<Button variant="tinted" onclick={() => leaveTotp(-1)}>
					{m.action_back()}
				</Button>
			</div>
		{/if}
	{:else if step === 'sso'}
		<h1 class="page-title">{m.setup_sso_title()}</h1>
		{#if ssoLinked}
			<Notice tone="info">{m.setup_sso_linked({ provider })}</Notice>
		{:else}
			<p class="page-intro">{m.setup_sso_text({ provider })}</p>
			{#if ssoNotice}<Notice tone="info">{ssoNotice}</Notice>{/if}
			{#if message}<Notice>{message}</Notice>{/if}
			<SsoConnect {provider} returnTo="setup" />
		{/if}
		<div class="actions">
			<Button variant={ssoLinked ? 'filled' : 'tinted'} onclick={() => leaveSso(1)}>
				{ssoLinked ? m.action_continue() : m.action_skip()}
			</Button>
			<Button variant="tinted" onclick={() => leaveSso(-1)}>{m.action_back()}</Button>
		</div>
	{:else}
		<h1 class="page-title">{m.setup_vehicle_title()}</h1>
		{#if vehicle}
			<Notice tone="info">{m.vehicle_added({ name: vehicle.name })}</Notice>
			{#if message}<Notice>{message}</Notice>{/if}
			<div class="actions">
				<Button onclick={finish} disabled={busy}>{m.setup_finish()}</Button>
				<Button variant="tinted" onclick={() => leaveVehicle(-1)}>{m.action_back()}</Button>
			</div>
		{:else}
			<p class="page-intro">{m.setup_vehicle_text()}</p>
			<AddVehicle currency={currency.trim().toUpperCase()} onadded={vehicleAdded}>
				{#snippet actions()}
					<Button variant="tinted" onclick={finish} disabled={busy}>{m.action_skip()}</Button>
					<Button variant="tinted" onclick={() => leaveVehicle(-1)}>{m.action_back()}</Button>
				{/snippet}
			</AddVehicle>
			{#if message}<Notice>{message}</Notice>{/if}
		{/if}
	{/if}
</main>

<style>
	.step {
		margin-bottom: var(--space-1);
		font-size: var(--text-callout);
		font-weight: 600;
		color: var(--text-secondary);
	}
</style>
