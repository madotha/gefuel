<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';
	import RecoveryCodeList from './RecoveryCodeList.svelte';

	interface Props {
		/** Finished (new codes seen) or cancelled. */
		ondone: (renewed: boolean) => void;
	}

	let { ondone }: Props = $props();

	// code: a current code; password: the server wants the password typed again first
	// (step-up), then the same code is sent again; codes: the new codes, shown once.
	let phase = $state<'code' | 'password' | 'codes'>('code');
	let code = $state('');
	let password = $state('');
	let codes = $state<string[]>([]);
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	async function renew() {
		try {
			codes = (await api.totpRenewRecoveryCodes(code)).recovery_codes;
			code = '';
			phase = 'codes';
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				phase = 'password';
				return;
			}
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			errors = fieldErrors(failure);
			message = errors.code ? '' : failureMessage(failure);
			phase = 'code';
		}
	}

	async function submitCode(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		await renew();
		busy = false;
	}

	async function submitPassword(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			await api.reauthenticate(password);
			password = '';
			await renew();
		} catch (caught) {
			const failure = failureOf(caught);
			errors = fieldErrors(failure);
			message = errors.password ? '' : failureMessage(failure);
		} finally {
			busy = false;
		}
	}
</script>

{#if phase === 'codes'}
	<Notice tone="info">{m.totp_renewed_notice()}</Notice>
	<RecoveryCodeList {codes} ondone={() => ondone(true)} />
{:else if phase === 'password'}
	<form onsubmit={submitPassword}>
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
			<Button variant="tinted" onclick={() => ondone(false)}>{m.action_cancel()}</Button>
		</div>
	</form>
{:else}
	<form onsubmit={submitCode}>
		<ListGroup header={m.totp_renew_title()} footer={m.totp_renew_intro()}>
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
			<Button type="submit" disabled={busy}>{m.totp_renew_submit()}</Button>
			<Button variant="tinted" onclick={() => ondone(false)}>{m.action_cancel()}</Button>
		</div>
	</form>
{/if}
