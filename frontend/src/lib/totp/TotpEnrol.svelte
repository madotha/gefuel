<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type TotpSetup } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';
	import QrCode from './QrCode.svelte';
	import RecoveryCodeList from './RecoveryCodeList.svelte';
	import { groupKey } from './qr.ts';

	interface Props {
		/** TOTP is on and the user has seen the recovery codes. */
		ondone: () => void;
	}

	let { ondone }: Props = $props();

	// password: the server wants the password typed again first (step-up);
	// scan: secret shown, waiting for a code; codes: on, recovery codes shown once.
	let phase = $state<'loading' | 'password' | 'scan' | 'codes'>('loading');
	let setup = $state<TotpSetup | null>(null);
	let codes = $state<string[]>([]);
	let password = $state('');
	let code = $state('');
	let busy = $state(false);
	let message = $state('');
	let copied = $state('');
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

	async function start() {
		message = '';
		errors = {};
		try {
			setup = await api.totpSetup();
			phase = 'scan';
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				phase = 'password';
				return;
			}
			await fail(caught);
		}
	}

	onMount(start);

	async function reauthenticate(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			await api.reauthenticate(password);
			password = '';
			await start();
		} catch (caught) {
			await fail(caught);
		} finally {
			busy = false;
		}
	}

	async function confirm(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			const answer = await api.totpConfirm(code);
			codes = answer.recovery_codes;
			code = '';
			setup = null;
			phase = 'codes';
		} catch (caught) {
			await fail(caught);
		} finally {
			busy = false;
		}
	}

	async function copySecret() {
		copied = '';
		try {
			await navigator.clipboard.writeText(setup?.secret ?? '');
			copied = m.totp_copied();
		} catch {
			// No clipboard (permission, old browser): the text is on screen to copy by hand.
		}
	}
</script>

{#if phase === 'password'}
	<form onsubmit={reauthenticate}>
		<p class="page-intro">{m.totp_reauth_intro()}</p>
		<ListGroup>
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
		</ListGroup>
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.totp_reauth_submit()}</Button>
		</div>
	</form>
{:else if phase === 'scan' && setup}
	<p class="page-intro">{m.totp_scan_intro()}</p>
	<div class="actions">
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- otpauth: opens the authenticator app, not a page of this app -->
		<a class="app-link" href={setup.otpauth_uri}>{m.totp_open_app()}</a>
	</div>
	<ListGroup header={m.totp_secret_label()}>
		<Cell><code class="secret">{groupKey(setup.secret)}</code></Cell>
	</ListGroup>
	<div class="copy">
		<Button variant="plain" onclick={copySecret}>
			{m.totp_copy_secret()}
		</Button>
		<span role="status">{copied}</span>
	</div>
	<QrCode rows={setup.qr_rows} label={m.totp_qr_label()} />
	<form onsubmit={confirm}>
		<ListGroup>
			<Cell>
				<TextField
					label={m.totp_code_label()}
					bind:value={code}
					inputmode="numeric"
					autocomplete="one-time-code"
					maxlength={7}
					enterkeyhint="done"
					error={error('code')}
					required
				/>
			</Cell>
		</ListGroup>
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.totp_confirm()}</Button>
		</div>
	</form>
{:else if phase === 'codes'}
	<Notice tone="info">{m.totp_enabled_notice()}</Notice>
	<RecoveryCodeList {codes} {ondone} />
{:else if message}
	<Notice>{message}</Notice>
	<div class="actions">
		<Button onclick={start}>{m.action_retry()}</Button>
	</div>
{/if}

<style>
	.app-link {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-height: var(--tap);
		padding: 0 var(--space-5);
		border-radius: var(--radius);
		background: var(--accent);
		color: var(--on-accent);
		font-weight: 600;
		text-decoration: none;
	}
	.app-link:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.secret {
		font-family: var(--font-mono);
		font-size: var(--input-size);
		overflow-wrap: anywhere;
	}
	.copy {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin-block: var(--space-2) var(--space-4);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
