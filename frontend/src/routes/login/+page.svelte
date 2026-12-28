<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, failureOf, fieldErrors, needsSecondFactor, type Me } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import { gate } from '#lib/gate.ts';
	import { pendingInvitation } from '#lib/invitations/pending.ts';
	import SourceLink from '#lib/about/SourceLink.svelte';
	import { m } from '#lib/paraglide/messages.js';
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

	// password: username and password; code: the password was right, TOTP is on.
	let step = $state<'password' | 'code'>('password');
	let recovery = $state(false);
	let username = $state('');
	let password = $state('');
	let code = $state('');
	let busy = $state(false);
	// The provider sent the browser back without a sign-in.
	const oidcError = page.url.searchParams.get('oidc_error');
	let message = $state(oidcError ? oidcErrorMessage(oidcError) : '');
	let errors = $state<Record<string, string>>({});

	const sso = $derived(data.instance?.oidc_enabled === true);
	const provider = $derived(providerName(data.instance));
	// Break-glass: the password form is for admins; it opens on request.
	const breakGlass = $derived(sso && data.instance?.password_login === 'break_glass');
	let showPassword = $state(false);
	// Came from a link to a vehicle, which opens again after the sign-in.
	const invited = pendingInvitation.peek() !== null;

	async function signInWithProvider() {
		busy = true;
		message = '';
		try {
			const { authorization_url } = await leavingToSignIn(api.oidcStart);
			// To the provider; it sends the browser back to the callback, which signs in.
			if (!goToProvider(authorization_url)) {
				message = m.error_provider_address();
				busy = false;
			}
		} catch (error) {
			message = failureMessage(failureOf(error));
			busy = false;
		}
	}

	async function signedIn(me: Me, failedCodeAttempts = 0) {
		lastLogin.me = me;
		lastLogin.failedCodeAttempts = failedCodeAttempts;
		await goto(resolve(gate('/login', me, null) ?? '/'), { invalidateAll: true });
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		try {
			const answer = await signingIn(() => api.login({ username, password }));
			password = '';
			if (needsSecondFactor(answer)) {
				code = '';
				recovery = false;
				errors = {};
				step = 'code';
				return;
			}
			await signedIn(answer);
		} catch (error) {
			message = failureMessage(failureOf(error));
		} finally {
			busy = false;
		}
	}

	async function submitCode(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		message = '';
		errors = {};
		try {
			const { failed_code_attempts, ...me } = await api.loginTotp(code);
			code = '';
			await signedIn(me, failed_code_attempts);
		} catch (error) {
			const failure = failureOf(error);
			if (failure.kind === 'unauthorized') {
				// The 5 minutes for the code are over, the third code was wrong, or TOTP was
				// switched off meanwhile: start again with the password.
				step = 'password';
				message =
					failure.code === 'unauthorized' ? m.login_code_expired() : failureMessage(failure);
				return;
			}
			errors = fieldErrors(failure);
			message = errors.code ? '' : failureMessage(failure);
		} finally {
			busy = false;
		}
	}

	function back() {
		step = 'password';
		code = '';
		message = '';
		errors = {};
		// Ends the password step on the server too; if that fails, it ends by itself in 5 minutes.
		void api.logout().catch(() => undefined);
	}

	function toggleRecovery() {
		recovery = !recovery;
		code = '';
		errors = {};
		message = '';
	}
</script>

<main class="page">
	<div class="brand"><Logo size={64} /></div>
	<h1 class="page-title">{m.login_title()}</h1>

	{#if step === 'password'}
		<p class="page-intro">
			{m.login_intro({ instance: data.instance?.instance_name ?? m.app_name() })}
		</p>
		{#if invited}<Notice tone="info">{m.login_invited()}</Notice>{/if}

		{#if sso}
			<div class="actions">
				<Button onclick={signInWithProvider} disabled={busy}>{m.login_sso({ provider })}</Button>
			</div>
			{#if breakGlass && !showPassword}
				{#if message}<Notice>{message}</Notice>{/if}
				<p class="page-intro">{m.login_break_glass_intro()}</p>
				<div class="actions">
					<Button variant="tinted" onclick={() => (showPassword = true)}>
						{m.login_break_glass_show()}
					</Button>
				</div>
			{:else}
				<p class="page-intro">{m.login_or_password()}</p>
			{/if}
		{/if}

		{#if !breakGlass || showPassword}
			<form onsubmit={submit}>
				<ListGroup>
					<Cell>
						<TextField
							label={m.login_username()}
							bind:value={username}
							name="username"
							autocomplete="username"
							autocapitalize="none"
							spellcheck="false"
							enterkeyhint="next"
							required
						/>
					</Cell>
					<Cell>
						<TextField
							label={m.login_password()}
							type="password"
							bind:value={password}
							name="password"
							autocomplete="current-password"
							enterkeyhint="go"
							required
						/>
					</Cell>
				</ListGroup>

				{#if message}<Notice>{message}</Notice>{/if}

				<div class="actions">
					<Button type="submit" disabled={busy}>{m.login_submit()}</Button>
				</div>
			</form>
		{/if}
	{:else}
		<p class="page-intro">{recovery ? m.login_recovery_intro() : m.login_code_intro()}</p>

		<form onsubmit={submitCode}>
			<ListGroup>
				<Cell>
					{#if recovery}
						<TextField
							label={m.login_recovery_label()}
							bind:value={code}
							name="recovery-code"
							autocomplete="off"
							autocapitalize="none"
							spellcheck="false"
							enterkeyhint="go"
							error={errors.code ? fieldMessage('code', errors.code) : undefined}
							required
						/>
					{:else}
						<TextField
							label={m.login_code_label()}
							bind:value={code}
							name="one-time-code"
							inputmode="numeric"
							autocomplete="one-time-code"
							maxlength={7}
							enterkeyhint="go"
							error={errors.code ? fieldMessage('code', errors.code) : undefined}
							required
						/>
					{/if}
				</Cell>
			</ListGroup>

			{#if message}<Notice>{message}</Notice>{/if}

			<div class="actions">
				<Button type="submit" disabled={busy}>{m.login_submit()}</Button>
				<Button variant="tinted" onclick={toggleRecovery}>
					{recovery ? m.login_use_app_code() : m.login_use_recovery()}
				</Button>
				<Button variant="tinted" onclick={back}>{m.action_back()}</Button>
			</div>
		</form>
	{/if}

	<LanguageSwitch />
	<SourceLink url={data.instance?.source_url} />
</main>
