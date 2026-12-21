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
		type PasswordLoginMode,
		type SingleSignOn,
		type TotpStatus
	} from '#lib/api/client.ts';
	import { failureMessage, fieldMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import Invitations from '#lib/invitations/Invitations.svelte';
	import { providerName } from '#lib/sso/name.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import SsoConnect from '#lib/sso/SsoConnect.svelte';
	import RecoveryRenew from '#lib/totp/RecoveryRenew.svelte';
	import TotpEnrol from '#lib/totp/TotpEnrol.svelte';
	import { Button, Cell, ListGroup, Notice, SegmentedControl, TextField } from '#lib/ui/index.ts';

	let { data } = $props();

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

	// Single sign-on: the account's links, and (admins) who may use the password form.
	const provider = $derived(providerName(data.instance));
	let sso = $state<SingleSignOn | null>(null);
	// Back from the provider after linking (or not).
	const oidcError = page.url.searchParams.get('oidc_error');
	let ssoMessage = $state(oidcError ? oidcErrorMessage(oidcError) : '');
	let ssoNotice = $state('');
	let passwordLogin = $state<string>('all');
	let adminMessage = $state('');
	let adminNotice = $state('');
	// Break-glass would lock out this many users without single sign-on: ask first.
	let lockedOut = $state(0);
	// An action that waits for the password typed again (step-up).
	let pending = $state<{ section: 'sso' | 'admin'; retry: () => Promise<void> } | null>(null);
	const dateFormat = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });

	async function loadSso() {
		try {
			sso = await api.oidcStatus();
			const back = page.url.searchParams.get('oidc');
			if (back === 'linked') ssoNotice = m.sso_linked_notice({ provider });
			if (back === 'reauthenticated') ssoNotice = m.sso_reauthenticated_notice();
			if (data.me?.is_admin && sso.enabled) {
				passwordLogin = (await api.instanceSettings()).password_login;
			}
		} catch (caught) {
			await fail(caught);
		}
	}

	/** Runs `action`; a step-up refusal asks for the password and runs it again. */
	async function withStepUp(
		section: 'sso' | 'admin',
		action: () => Promise<void>
	): Promise<boolean> {
		try {
			await action();
			return true;
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				pending = {
					section,
					retry: async () => {
						pending = null;
						await withStepUp(section, action);
					}
				};
				return false;
			}
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return false;
			}
			if (section === 'sso') ssoMessage = failureMessage(failure);
			else adminMessage = failureMessage(failure);
			return false;
		}
	}

	async function unlink(id: string) {
		ssoMessage = ssoNotice = '';
		await withStepUp('sso', async () => {
			await api.oidcUnlink(id);
			ssoNotice = m.sso_unlinked_notice({ provider });
			sso = await api.oidcStatus();
		});
	}

	async function savePasswordLogin(event: Event, confirm = false) {
		event.preventDefault();
		adminMessage = adminNotice = '';
		lockedOut = 0;
		await withStepUp('admin', async () => {
			try {
				const saved = await api.setPasswordLogin(passwordLogin as PasswordLoginMode, confirm);
				passwordLogin = saved.password_login;
				adminNotice = m.password_login_saved();
			} catch (caught) {
				const failure = failureOf(caught);
				if (failure.kind === 'problem' && failure.code === 'users_without_single_sign_on') {
					lockedOut = failure.affectedUsers ?? 1;
					return;
				}
				throw caught;
			}
		});
	}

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

	onMount(() => {
		void load();
		void loadSso();
	});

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

	{#if sso && (sso.enabled || sso.identities.length > 0)}
		<ListGroup header={m.sso_section()} footer={m.sso_intro({ provider })}>
			{#each sso.identities as identity (identity.id)}
				<Cell
					label={provider}
					value={identity.display_label
						? m.sso_connected_as({
								label: identity.display_label,
								date: dateFormat.format(new Date(identity.linked_at))
							})
						: m.sso_connected_since({ date: dateFormat.format(new Date(identity.linked_at)) })}
				/>
			{:else}
				<Cell label={provider} value={m.sso_not_connected()} />
			{/each}
		</ListGroup>
		{#if ssoNotice}<Notice tone="info">{ssoNotice}</Notice>{/if}
		{#if ssoMessage}<Notice>{ssoMessage}</Notice>{/if}
		{#if pending?.section === 'sso'}
			<Reauthenticate
				returnTo="settings"
				ondone={pending.retry}
				oncancel={() => (pending = null)}
			/>
		{:else if sso.identities.length > 0}
			<div class="actions">
				{#each sso.identities as identity (identity.id)}
					<Button variant="plain" onclick={() => unlink(identity.id)}>
						{m.sso_disconnect({ provider })}
					</Button>
				{/each}
			</div>
		{:else if sso.enabled}
			<SsoConnect {provider} returnTo="settings" />
		{/if}
	{/if}

	{#if data.me?.is_admin && sso?.enabled}
		<form onsubmit={savePasswordLogin}>
			<ListGroup header={m.admin_section()} footer={m.password_login_hint({ provider })}>
				<Cell>
					<SegmentedControl
						label={m.password_login_label()}
						options={[
							{ value: 'all', label: m.password_login_all() },
							{ value: 'break_glass', label: m.password_login_break_glass() }
						]}
						bind:value={passwordLogin}
					/>
				</Cell>
			</ListGroup>
			{#if adminNotice}<Notice tone="info">{adminNotice}</Notice>{/if}
			{#if adminMessage}<Notice>{adminMessage}</Notice>{/if}
			{#if lockedOut > 0}
				<Notice>{m.password_login_confirm_text({ count: String(lockedOut), provider })}</Notice>
			{/if}
			{#if pending?.section !== 'admin'}
				<div class="actions">
					{#if lockedOut > 0}
						<Button onclick={(event: Event) => savePasswordLogin(event, true)}>
							{m.password_login_confirm()}
						</Button>
						<Button variant="plain" onclick={() => (lockedOut = 0)}>{m.action_cancel()}</Button>
					{:else}
						<Button type="submit">{m.password_login_save()}</Button>
					{/if}
				</div>
			{/if}
		</form>
		{#if pending?.section === 'admin'}
			<Reauthenticate
				returnTo="settings"
				ondone={pending.retry}
				oncancel={() => (pending = null)}
			/>
		{/if}
	{/if}

	{#if data.me?.can_invite && !data.me.is_admin}
		<!-- Admins manage invitations on the administration page. -->
		<Invitations returnTo="settings" />
	{/if}

	<div class="actions">
		<Button variant="plain" onclick={() => goto(resolve('/'))}>{m.action_back()}</Button>
	</div>
</main>
