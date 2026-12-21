<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type TotpStatus } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import RecoveryRenew from '#lib/totp/RecoveryRenew.svelte';
	import TotpEnrol from '#lib/totp/TotpEnrol.svelte';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';

	let status = $state<TotpStatus | null>(null);
	let enrolling = $state(false);
	let renewing = $state(false);
	let password = $state('');
	let code = $state('');
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');
	let errors = $state<Record<string, string>>({});

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	async function fail(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			return;
		}
		errors = fieldErrors(failure);
		message = failureMessage(failure);
	}

	async function load() {
		try {
			status = await api.totpStatus();
		} catch (caught) {
			await fail(caught);
		}
	}

	onMount(load);

	function startEnrol() {
		notice = '';
		enrolling = true;
	}

	async function enrolled() {
		enrolling = false;
		notice = m.totp_enabled_notice();
		await load();
	}

	function startRenew() {
		notice = '';
		renewing = true;
	}

	async function renewed(done: boolean) {
		renewing = false;
		if (done) await load();
	}

	async function disable(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		notice = '';
		errors = {};
		try {
			await api.totpDisable({ password, code });
			password = code = '';
			notice = m.totp_disabled_notice();
			await load();
		} catch (caught) {
			await fail(caught);
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<h1 class="page-title">{m.settings_title()}</h1>

	{#if status}
		<ListGroup header={m.totp_section()} footer={m.totp_intro()}>
			<Cell
				label={m.totp_status_label()}
				value={status.enabled ? m.totp_status_on() : m.totp_status_off()}
			/>
			{#if status.enabled}
				<Cell label={m.totp_codes_left_label()} value={String(status.recovery_codes_left)} />
			{/if}
		</ListGroup>

		{#if notice}<Notice tone="info">{notice}</Notice>{/if}

		{#if status.enabled && renewing}
			<RecoveryRenew ondone={renewed} />
		{:else if status.enabled}
			<div class="actions">
				<Button variant="plain" onclick={startRenew}>{m.totp_renew_start()}</Button>
			</div>
			<form onsubmit={disable}>
				<ListGroup header={m.totp_disable_title()} footer={m.totp_disable_intro()}>
					<Cell>
						<TextField
							label={m.login_password()}
							type="password"
							bind:value={password}
							autocomplete="current-password"
							error={error('password')}
							required
						/>
					</Cell>
					<Cell>
						<TextField
							label={m.totp_disable_code_label()}
							bind:value={code}
							autocomplete="one-time-code"
							autocapitalize="none"
							spellcheck="false"
							error={error('code')}
							required
						/>
					</Cell>
				</ListGroup>
				{#if message}<Notice>{message}</Notice>{/if}
				<div class="actions">
					<Button type="submit" disabled={busy}>{m.totp_disable_submit()}</Button>
				</div>
			</form>
		{:else if enrolling}
			<TotpEnrol ondone={enrolled} />
		{:else}
			<div class="actions">
				<Button onclick={startEnrol}>{m.totp_setup_start()}</Button>
			</div>
		{/if}
	{:else if message}
		<Notice>{message}</Notice>
	{/if}

	<div class="actions">
		<Button variant="plain" onclick={() => goto(resolve('/'))}>{m.action_back()}</Button>
	</div>
</main>
