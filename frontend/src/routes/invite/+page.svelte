<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, failureOf, fieldErrors, type InvitationPreview } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import JoinVehicle from '#lib/invitations/JoinVehicle.svelte';
	import { pendingInvitation } from '#lib/invitations/pending.ts';
	import { tokenFromHash } from '#lib/invitations/token.ts';
	import SourceLink from '#lib/about/SourceLink.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { leavingToSignIn, signingIn } from '#lib/offline/owed.ts';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { providerName } from '#lib/sso/name.ts';
	import { goToProvider } from '#lib/sso/provider.ts';
	import {
		Button,
		Cell,
		LanguageSwitch,
		ListGroup,
		Logo,
		Notice,
		TextField
	} from '#lib/ui/index.ts';

	let { data } = $props();

	// The token travels in the link's fragment (never sent to a server, never in a Referer).
	// It is read once and taken out of the address bar and the history; only memory keeps it. For a link to a vehicle
	// the tab keeps it while the reader signs in (pending.ts), and it is taken from there just the same.
	let token = $state('');
	let preview = $state<InvitationPreview | null>(null);
	let checking = $state(true);
	let username = $state('');
	let displayName = $state('');
	let password = $state('');
	let repeat = $state('');
	let busy = $state(false);
	// The provider sent the browser back without an account (the token is gone then).
	const oidcError = page.url.searchParams.get('oidc_error');
	let message = $state(oidcError ? oidcErrorMessage(oidcError) : '');
	let errors = $state<Record<string, string>>({});

	const sso = $derived(data.instance?.oidc_enabled === true);
	const provider = $derived(providerName(data.instance));
	// Break-glass: only admins may use passwords, so a new account signs up through the provider.
	const withPassword = $derived(!(sso && data.instance?.password_login === 'break_glass'));
	const dateFormat = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	onMount(async () => {
		const waiting = pendingInvitation.take();
		token = tokenFromHash(window.location.hash) ?? waiting ?? '';
		if (window.location.hash) {
			// The browser's own call: SvelteKit's replaceState would keep the address of the page, with the token, in the
			// state of the history entry.
			history.replaceState(history.state, '', resolve('/invite'));
		}
		if (!token) {
			checking = false;
			if (!message) message = m.error_invitation_invalid();
			return;
		}
		try {
			preview = await api.checkInvitation(token);
		} catch (caught) {
			message = failureMessage(failureOf(caught));
		} finally {
			checking = false;
		}
	});

	function failed(caught: unknown) {
		const failure = failureOf(caught);
		errors = fieldErrors(failure);
		message = failureMessage(failure);
		// Used up or revoked meanwhile: nothing left to fill in.
		if (failure.kind === 'problem' && failure.code === 'invitation_invalid') preview = null;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!withPassword) {
			// Enter in a field while only the provider can sign people up.
			await signUpWithProvider();
			return;
		}
		message = '';
		errors = {};
		if (password !== repeat) {
			errors = { repeat: 'mismatch' };
			return;
		}
		busy = true;
		try {
			const me = await signingIn(() =>
				api.acceptInvitation({
					token,
					username,
					display_name: displayName.trim() || null,
					password
				})
			);
			password = repeat = '';
			token = '';
			lastLogin.me = me;
			lastLogin.failedCodeAttempts = 0;
			await goto(resolve('/'), { invalidateAll: true });
		} catch (caught) {
			failed(caught);
		} finally {
			busy = false;
		}
	}

	async function signUpWithProvider() {
		message = '';
		errors = {};
		busy = true;
		try {
			const { authorization_url } = await leavingToSignIn(() =>
				api.acceptInvitationWithProvider({
					token,
					username,
					display_name: displayName.trim() || null
				})
			);
			// To the provider; the callback creates the account and signs it in.
			if (!goToProvider(authorization_url)) message = m.error_provider_address();
		} catch (caught) {
			failed(caught);
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<div class="brand"><Logo size={64} /></div>
	<h1 class="page-title">{m.invite_title()}</h1>

	{#if checking}
		<p class="page-intro">{m.invite_checking()}</p>
	{:else if preview?.kind === 'vehicle'}
		<JoinVehicle
			{token}
			{preview}
			me={data.me}
			vehicles={data.vehicles}
			instance={data.instance?.instance_name ?? m.app_name()}
			oninvalid={() => {
				preview = null;
				message = m.error_invitation_invalid();
			}}
		/>
	{:else if preview}
		<p class="page-intro">
			{m.invite_intro({
				name: preview.invited_by,
				instance: data.instance?.instance_name ?? m.app_name(),
				date: dateFormat.format(new Date(preview.expires_at))
			})}
		</p>
		{#if data.me}
			<Notice tone="info">{m.invite_signed_in({ username: data.me.username })}</Notice>
		{/if}

		<form onsubmit={submit}>
			<ListGroup header={m.invite_account_section()}>
				<Cell>
					<TextField
						label={m.login_username()}
						bind:value={username}
						autocomplete="username"
						autocapitalize="none"
						spellcheck="false"
						hint={m.invite_username_hint()}
						error={error('username')}
						required
					/>
				</Cell>
				<Cell>
					<TextField
						label={m.invite_display_name()}
						bind:value={displayName}
						autocomplete="name"
						hint={sso ? m.invite_display_name_hint_sso({ provider }) : m.invite_display_name_hint()}
						error={error('display_name')}
					/>
				</Cell>
			</ListGroup>

			{#if sso}
				<!-- The provider comes right after the account details; the password is the other way. -->
				{#if message}<Notice>{message}</Notice>{/if}
				<div class="actions">
					<Button onclick={signUpWithProvider} disabled={busy}>
						{m.invite_with_provider({ provider })}
					</Button>
				</div>
				{#if withPassword}
					<p class="page-intro">{m.invite_or_password()}</p>
				{/if}
			{/if}

			{#if withPassword}
				<ListGroup header={m.invite_password_section()} footer={m.invite_password_hint()}>
					<Cell>
						<TextField
							label={m.login_password()}
							type="password"
							bind:value={password}
							autocomplete="new-password"
							error={error('password')}
							required
						/>
					</Cell>
					<Cell>
						<TextField
							label={m.invite_password_repeat()}
							type="password"
							bind:value={repeat}
							autocomplete="new-password"
							error={errors.repeat ? m.field_password_mismatch() : undefined}
							required
						/>
					</Cell>
				</ListGroup>

				{#if message && !sso}<Notice>{message}</Notice>{/if}

				<div class="actions">
					<Button type="submit" variant={sso ? 'outline' : 'filled'} disabled={busy}>
						{m.invite_submit()}
					</Button>
				</div>
			{/if}
		</form>
	{:else}
		{#if message}<Notice>{message}</Notice>{/if}
		<p class="page-intro">{m.invite_ask_again()}</p>
		<div class="actions">
			<Button variant="tinted" onclick={() => goto(resolve(data.me ? '/' : '/login'))}>
				{data.me ? m.action_back() : m.login_title()}
			</Button>
		</div>
	{/if}

	<LanguageSwitch />
	<SourceLink url={data.instance?.source_url} />
</main>
