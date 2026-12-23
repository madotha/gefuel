<script lang="ts">
	import { onMount } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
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
	import { backTo } from '#lib/nav.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import ExportRow from '#lib/export/ExportRow.svelte';
	import { BACKUP_PATH, csvPath } from '#lib/export/download.ts';
	import VehicleDefaults from '#lib/vehicles/VehicleDefaults.svelte';
	import Invitations from '#lib/invitations/Invitations.svelte';
	import { providerName } from '#lib/sso/name.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import SsoConnect from '#lib/sso/SsoConnect.svelte';
	import RecoveryRenew from '#lib/totp/RecoveryRenew.svelte';
	import TotpEnrol from '#lib/totp/TotpEnrol.svelte';
	import {
		Button,
		Cell,
		ListGroup,
		Notice,
		SegmentedControl,
		TextField,
		TopBar
	} from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');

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
	let pending = $state<{
		section: 'sso' | 'admin' | 'password';
		retry: () => Promise<void>;
	} | null>(null);
	const dateFormat = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });

	// Profile: the display name (the username cannot be changed here).
	let displayName = $state('');
	let profileMessage = $state('');
	let profileNotice = $state('');
	let profileErrors = $state<Record<string, string>>({});

	// Password: a change needs the current one; an account without one (single sign-on only)
	// sets a first password after the step-up.
	let currentPassword = $state('');
	let newPassword = $state('');
	let repeatPassword = $state('');
	let passwordMessage = $state('');
	let passwordNotice = $state('');
	let passwordErrors = $state<Record<string, string>>({});
	const hasPassword = $derived(sso?.has_password ?? true);

	async function saveProfile(event: SubmitEvent) {
		event.preventDefault();
		profileMessage = profileNotice = '';
		profileErrors = {};
		busy = true;
		try {
			const me = await api.updateProfile(displayName);
			displayName = me.display_name;
			profileNotice = m.profile_saved();
			await invalidateAll();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			profileErrors = fieldErrors(failure);
			profileMessage = failureMessage(failure);
		} finally {
			busy = false;
		}
	}

	async function savePassword(event: SubmitEvent) {
		event.preventDefault();
		passwordMessage = '';
		passwordNotice = '';
		passwordErrors = {};
		if (newPassword !== repeatPassword) {
			passwordErrors = { repeat: 'mismatch' };
			return;
		}
		const first = !hasPassword;
		await withStepUp('password', async () => {
			await api.changePassword({
				current_password: first ? null : currentPassword,
				new_password: newPassword
			});
			currentPassword = '';
			newPassword = '';
			repeatPassword = '';
			passwordNotice = first ? m.password_set_notice() : m.password_changed_notice();
			sso = await api.oidcStatus();
		});
	}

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
		section: 'sso' | 'admin' | 'password',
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
			else if (section === 'password') {
				passwordErrors = fieldErrors(failure);
				passwordMessage = failureMessage(failure);
			} else adminMessage = failureMessage(failure);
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
		displayName = data.me?.display_name ?? '';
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
	<TopBar title={m.settings_title()} onback={back} backLabel={m.action_back()} />

	{#if data.me}
		<form onsubmit={saveProfile}>
			<ListGroup header={m.profile_section()}>
				<Cell label={m.profile_username()} value={data.me.username} />
				<Cell>
					<TextField
						label={m.profile_display_name()}
						bind:value={displayName}
						autocomplete="name"
						hint={m.profile_display_name_hint()}
						error={profileErrors.display_name
							? fieldMessage('display_name', profileErrors.display_name)
							: undefined}
					/>
				</Cell>
			</ListGroup>
			{#if profileNotice}<Notice tone="info">{profileNotice}</Notice>{/if}
			{#if profileMessage}<Notice>{profileMessage}</Notice>{/if}
			<div class="actions">
				<Button type="submit" disabled={busy}>{m.profile_save()}</Button>
			</div>
		</form>
	{/if}

	{#if data.me}
		<VehicleDefaults me={data.me} vehicles={data.vehicles} />
	{/if}

	{#if sso}
		<form onsubmit={savePassword}>
			<!-- Lets password managers store the new password under the right name. -->
			<input
				class="visually-hidden"
				type="text"
				name="username"
				autocomplete="username"
				value={data.me?.username ?? ''}
				readonly
				tabindex="-1"
				aria-hidden="true"
			/>
			<ListGroup
				header={m.password_section()}
				footer={hasPassword ? m.password_change_hint() : m.password_set_hint({ provider })}
			>
				{#if hasPassword}
					<Cell>
						<TextField
							label={m.password_current()}
							type="password"
							bind:value={currentPassword}
							autocomplete="current-password"
							error={passwordErrors.current_password
								? fieldMessage('current_password', passwordErrors.current_password)
								: undefined}
							required
						/>
					</Cell>
				{/if}
				<Cell>
					<TextField
						label={m.password_new()}
						type="password"
						bind:value={newPassword}
						autocomplete="new-password"
						minlength={12}
						maxlength={128}
						error={passwordErrors.new_password
							? fieldMessage('new_password', passwordErrors.new_password)
							: undefined}
						required
					/>
				</Cell>
				<Cell>
					<TextField
						label={m.password_repeat()}
						type="password"
						bind:value={repeatPassword}
						autocomplete="new-password"
						error={passwordErrors.repeat ? m.field_password_mismatch() : undefined}
						required
					/>
				</Cell>
			</ListGroup>
			{#if passwordNotice}<Notice tone="info">{passwordNotice}</Notice>{/if}
			{#if passwordMessage}<Notice>{passwordMessage}</Notice>{/if}
			{#if pending?.section !== 'password'}
				<div class="actions">
					<Button type="submit">
						{hasPassword ? m.password_change_submit() : m.password_set_submit()}
					</Button>
				</div>
			{/if}
		</form>
		{#if pending?.section === 'password'}
			<Reauthenticate
				returnTo="settings"
				ondone={pending.retry}
				oncancel={() => (pending = null)}
			/>
		{/if}
	{/if}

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
				<Button variant="tinted" onclick={startRenew}>{m.totp_renew_start()}</Button>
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
					<Button variant="tinted" onclick={() => unlink(identity.id)}>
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
						<Button variant="tinted" onclick={() => (lockedOut = 0)}>{m.action_cancel()}</Button>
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

	{#if data.me}
		<ListGroup header={m.export_section()} footer={m.export_footer()}>
			<ExportRow
				label={m.export_backup_label()}
				hint={m.export_backup_hint()}
				path={BACKUP_PATH}
				fallbackName="gefuel-backup.json"
			/>
		</ListGroup>
		{#if data.vehicles && data.vehicles.length > 0}
			<ListGroup header={m.export_csv_label()} footer={m.export_csv_footer()}>
				{#each data.vehicles as vehicle (vehicle.id)}
					<ExportRow
						label={vehicle.name}
						hint={m.export_csv_hint()}
						path={csvPath(vehicle.id)}
						fallbackName="gefuel-vehicle.csv"
					/>
				{/each}
			</ListGroup>
		{/if}
		<p class="version">{m.app_version({ version: data.me.app_version })}</p>
	{/if}
</main>

<style>
	.version {
		margin-top: var(--space-6);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		text-align: center;
	}
</style>
