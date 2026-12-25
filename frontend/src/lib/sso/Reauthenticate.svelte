<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		fieldErrors,
		redirectFor,
		type LinkReturn,
		type SingleSignOn
	} from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { keepAdminPlace } from '#lib/admin/sections.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';
	import { goToProvider } from './provider.ts';
	import { resume } from './resume.ts';

	interface Props {
		/** The password was confirmed (step-up): retry what needed it. */
		ondone: () => void | Promise<void>;
		oncancel: () => void;
		/**
		 * The page the provider sends the browser back to after a step-up through it
		 * (`?oidc=reauthenticated`); the action is then started again by hand.
		 */
		returnTo: LinkReturn;
		/** Right before the browser leaves for the provider: keep what was chosen (see resume.ts). */
		onprovider?: () => void;
	}

	let { ondone, oncancel, returnTo, onprovider }: Props = $props();

	let password = $state('');
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});
	// Who can confirm how: with the provider (an identity is linked), with the password (has one).
	let sso = $state<SingleSignOn | null>(null);
	const withProvider = $derived(sso !== null && sso.enabled && sso.identities.length > 0);
	const withPassword = $derived(sso === null || sso.has_password);
	const provider = $derived(sso?.provider_name ?? m.sso_generic_name());

	onMount(async () => {
		try {
			sso = await api.oidcStatus();
		} catch {
			// Without it, the password form is all there is.
		}
	});

	async function failed(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			return;
		}
		errors = fieldErrors(failure);
		message = errors.password ? '' : failureMessage(failure);
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			await api.reauthenticate(password);
			password = '';
			await ondone();
		} catch (caught) {
			await failed(caught);
		} finally {
			busy = false;
		}
	}

	async function confirmWithProvider() {
		busy = true;
		message = '';
		try {
			const { authorization_url } = await api.oidcReauthenticate(returnTo);
			// What an earlier attempt kept belongs to that one.
			resume.drop();
			if (returnTo === 'admin') keepAdminPlace(location.pathname);
			onprovider?.();
			if (!goToProvider(authorization_url)) message = m.error_provider_address();
		} catch (caught) {
			await failed(caught);
		} finally {
			busy = false;
		}
	}
</script>

{#if withProvider}
	<p class="page-intro">{m.sso_reauth_intro_provider({ provider })}</p>
	<div class="actions">
		<Button onclick={confirmWithProvider} disabled={busy}>{m.sso_reauth_with({ provider })}</Button>
		{#if !withPassword}
			<Button variant="tinted" onclick={oncancel}>{m.action_cancel()}</Button>
		{/if}
	</div>
{/if}
{#if !withPassword && message}<Notice>{message}</Notice>{/if}
{#if withPassword}
	<form onsubmit={submit}>
		<p class="page-intro">{withProvider ? m.sso_reauth_or_password() : m.totp_reauth_intro()}</p>
		<ListGroup>
			<Cell>
				<TextField
					label={m.login_password()}
					type="password"
					bind:value={password}
					autocomplete="current-password"
					error={errors.password ? fieldMessage('password', errors.password) : undefined}
					required
				/>
			</Cell>
		</ListGroup>
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.totp_reauth_submit()}</Button>
			<Button variant="tinted" onclick={oncancel}>{m.action_cancel()}</Button>
		</div>
	</form>
{/if}
