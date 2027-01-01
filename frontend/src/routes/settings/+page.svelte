<script lang="ts">
	import { hasBoard } from '#lib/dashboard/board.ts';
	import { onMount } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		fieldErrors,
		redirectFor,
		type SingleSignOn,
		type TotpStatus
	} from '#lib/api/client.ts';
	import { failureMessage, fieldMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import HideSwitch from '#lib/costs/HideSwitch.svelte';
	import ReminderDefaults from '#lib/plans/ReminderDefaults.svelte';
	import PushSettings from '#lib/push/PushSettings.svelte';
	import ChannelSettings from '#lib/channels/ChannelSettings.svelte';
	import { backTo } from '#lib/nav.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import ExportSection from '#lib/export/ExportSection.svelte';
	import Devices from '#lib/devices/Devices.svelte';
	import AccessKeys from '#lib/keys/AccessKeys.svelte';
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
		desktop,
		Group,
		ListGroup,
		Notice,
		SwitchRow,
		TextField,
		TopBar
	} from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');

	// A changed password, second factor or link signs other devices out, and that ends their push messages.
	let devices = $state<Devices>();
	let pushes = $state<PushSettings>();
	let keys = $state<AccessKeys>();
	let keyCount = $state(0);
	/** A new password ends the keys of other programs, too, unless the person wants to keep them. */
	let revokeKeys = $state(true);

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

	// Single sign-on: the account's links.
	const provider = $derived(providerName(data.instance));
	let sso = $state<SingleSignOn | null>(null);
	// Back from the provider after linking (or not).
	const oidcError = page.url.searchParams.get('oidc_error');
	let ssoMessage = $state(oidcError ? oidcErrorMessage(oidcError) : '');
	let ssoNotice = $state('');
	/** Why the sections for the password and single sign-on are missing. */
	let ssoProblem = $state('');
	// An action that waits for the password typed again (step-up).
	let pending = $state<{
		section: 'sso' | 'password';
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
				new_password: newPassword,
				revoke_access_keys: revokeKeys
			});
			currentPassword = '';
			newPassword = '';
			repeatPassword = '';
			passwordNotice = first ? m.password_set_notice() : m.password_changed_notice();
			void devices?.reload();
			void pushes?.reload();
			void keys?.reload();
			sso = await api.oidcStatus();
		});
	}

	async function loadSso() {
		try {
			sso = await api.oidcStatus();
			ssoProblem = '';
			const back = page.url.searchParams.get('oidc');
			if (back === 'linked') ssoNotice = m.sso_linked_notice({ provider });
			if (back === 'reauthenticated') ssoNotice = m.sso_reauthenticated_notice();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else ssoProblem = failureMessage(failure);
		}
	}

	/** Runs `action`; a step-up refusal asks for the password and runs it again. */
	async function withStepUp(
		section: 'sso' | 'password',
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
			else {
				passwordErrors = fieldErrors(failure);
				passwordMessage = failureMessage(failure);
			}
			return false;
		}
	}

	async function unlink(id: string) {
		ssoMessage = ssoNotice = '';
		await withStepUp('sso', async () => {
			await api.oidcUnlink(id);
			ssoNotice = m.sso_unlinked_notice({ provider });
			void devices?.reload();
			void pushes?.reload();
			sso = await api.oidcStatus();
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
	onPullRefresh(() => Promise.all([load(), loadSso()]));

	function startEnrol() {
		notice = '';
		enrolling = true;
	}

	async function enrolled() {
		enrolling = false;
		notice = m.totp_enabled_notice();
		void devices?.reload();
		void pushes?.reload();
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
			void devices?.reload();
			void pushes?.reload();
			await load();
		} catch (caught) {
			await fail(caught);
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<TopBar
		title={desktop.current ? m.more_account() : m.settings_title()}
		onback={back}
		backLabel={m.action_back()}
		section
	/>

	{#if data.me}
		<Group id="profile" title={m.profile_section()}>
			<form onsubmit={saveProfile}>
				<ListGroup>
					<Cell label={m.profile_username()} value={data.me.username} />
					<Cell id="display-name">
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
		</Group>
	{/if}

	<!-- On the desktop they stand under the vehicles. -->
	{#if data.me && !desktop.current}
		<Group id="vehicles" title={m.settings_group_vehicles()}>
			<VehicleDefaults me={data.me} vehicles={data.vehicles} defaultId={data.defaultId} />
			<ListGroup id="form-fields">
				<Cell
					icon="list"
					label={m.fields_title()}
					hint={m.fields_entry_hint()}
					href={resolve('/settings/fields')}
				/>
				{#if hasBoard(data.me)}
					<Cell
						icon="chart"
						label={m.board_title()}
						hint={m.board_entry_hint()}
						href={resolve('/settings/board')}
					/>
				{/if}
			</ListGroup>
			<HideSwitch me={data.me} />
			<ReminderDefaults me={data.me} />
			<PushSettings me={data.me} bind:this={pushes} />
			<ChannelSettings me={data.me} />
		</Group>
	{/if}

	<Group id="security" title={m.settings_group_security()}>
		<div class="columns">
			<div>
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
							id="password"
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
							{#if keyCount > 0}
								<Cell>
									<SwitchRow label={m.program_with_password()} bind:checked={revokeKeys} />
								</Cell>
							{/if}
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
				{:else if ssoProblem}
					<Notice>{m.password_load_failed({ reason: ssoProblem })}</Notice>
					<div class="actions">
						<Button variant="tinted" onclick={loadSso}>{m.action_retry()}</Button>
					</div>
				{/if}
			</div>
			<div>
				{#if status}
					<ListGroup id="two-factor" header={m.totp_section()} footer={m.totp_intro()}>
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
					<ListGroup
						id="single-sign-on"
						header={m.sso_section()}
						footer={m.sso_intro({ provider })}
					>
						{#each sso.identities as identity (identity.id)}
							<Cell
								label={provider}
								value={identity.display_label
									? m.sso_connected_as({
											label: identity.display_label,
											date: dateFormat.format(new Date(identity.linked_at))
										})
									: m.sso_connected_since({
											date: dateFormat.format(new Date(identity.linked_at))
										})}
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
			</div>
		</div>
		{#if data.me}
			<Devices user={data.me.id} bind:this={devices} onended={() => void pushes?.reload()} />
			<AccessKeys
				me={data.me}
				vehicles={data.vehicles ?? []}
				bind:this={keys}
				bind:count={keyCount}
			/>
		{/if}
	</Group>

	{#if data.me?.can_invite && !data.me.is_admin}
		<!-- Admins manage invitations on the administration page. -->
		<Group id="invitations" title={m.invitations_section()}>
			<Invitations returnTo="settings" titled />
		</Group>
	{/if}

	{#if data.me && !desktop.current}
		<Group id="import" title={m.import_title()}>
			<ListGroup>
				<Cell
					icon="upload"
					label={m.import_entry()}
					hint={m.import_entry_hint()}
					href={resolve('/settings/import')}
				/>
			</ListGroup>
		</Group>
		<Group id="export" title={m.export_section()}>
			<ExportSection vehicles={data.vehicles} />
		</Group>
	{/if}
</main>
