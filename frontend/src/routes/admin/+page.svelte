<script lang="ts">
	import { onMount } from 'svelte';
	import { goto, pushState } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type AdminUserInfo,
		type InviteNewUsers
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import Invitations from '#lib/invitations/Invitations.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { backToHome } from '#lib/nav.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import { Button, Cell, ListGroup, Notice, SegmentedControl } from '#lib/ui/index.ts';

	let { data } = $props();

	type Action = 'disable' | 'enable' | 'grant' | 'revoke' | 'password' | 'totp';

	let users = $state<AdminUserInfo[]>([]);
	let nextCursor = $state<string | null>(null);
	// The open user lives in the history entry, so "Back" and the back gesture return to the list.
	const selectedId = $derived(page.state.user ?? null);
	const selected = $derived(users.find((user) => user.id === selectedId) ?? null);
	// A destructive action waits for "confirm" first.
	let confirming = $state<Action | null>(null);
	// Shown once after a password reset.
	let oneTimePassword = $state('');
	let inviteNewUsers = $state<string>('admins');
	let busy = $state(false);
	let message = $state('');
	let notice = $state(
		page.url.searchParams.get('oidc') === 'reauthenticated' ? m.sso_reauthenticated_notice() : ''
	);
	let settingsMessage = $state('');
	let settingsNotice = $state('');
	// An action that waits for the step-up, and where its form is.
	let pending = $state<{ section: 'user' | 'settings'; retry: () => Promise<void> } | null>(null);

	const dateTime = new Intl.DateTimeFormat(getLocale(), {
		dateStyle: 'medium',
		timeStyle: 'short'
	});

	async function fail(caught: unknown, section: 'user' | 'settings') {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			return;
		}
		if (section === 'user') message = failureMessage(failure);
		else settingsMessage = failureMessage(failure);
	}

	/** Runs `action`; a step-up refusal asks to confirm first and runs it again. */
	async function withStepUp(section: 'user' | 'settings', action: () => Promise<void>) {
		busy = true;
		try {
			await action();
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
				return;
			}
			await fail(caught, section);
		} finally {
			busy = false;
		}
	}

	async function loadUsers(after: string | null = null) {
		try {
			const result = await api.users(after);
			users = after === null ? result.users : [...users, ...result.users];
			nextCursor = result.next_cursor ?? null;
		} catch (caught) {
			await fail(caught, 'user');
		}
	}

	onMount(async () => {
		await loadUsers();
		try {
			inviteNewUsers = (await api.instanceSettings()).invite_new_users;
		} catch (caught) {
			await fail(caught, 'settings');
		}
	});

	const toHome = backToHome();

	function reset() {
		confirming = null;
		oneTimePassword = '';
		message = notice = '';
		pending = null;
	}

	function select(id: string) {
		reset();
		pushState('', { user: id });
	}

	function back() {
		if (selectedId) {
			reset();
			history.back();
		} else toHome();
	}

	const doneText: Record<Action, () => string> = {
		disable: () => m.admin_user_disabled_notice(),
		enable: () => m.admin_user_enabled_notice(),
		grant: () => m.admin_user_granted_notice(),
		revoke: () => m.admin_user_revoked_notice(),
		password: () => m.admin_password_reset_notice(),
		totp: () => m.admin_totp_reset_notice()
	};

	async function run(action: Action) {
		const user = selected;
		if (!user) return;
		confirming = null;
		message = notice = '';
		await withStepUp('user', async () => {
			switch (action) {
				case 'disable':
				case 'enable':
					await api.setUserDisabled(user.id, action === 'disable');
					break;
				case 'grant':
				case 'revoke':
					await api.setUserAdmin(user.id, action === 'grant');
					break;
				case 'password':
					oneTimePassword = (await api.resetUserPassword(user.id)).password;
					break;
				case 'totp':
					await api.resetUserTotp(user.id);
					break;
			}
			notice = doneText[action]();
			await loadUsers();
			// Removed one's own admin rights: this page is no longer for this account.
			if (action === 'revoke' && user.id === data.me?.id) {
				await goto(resolve('/'), { invalidateAll: true });
			}
		});
	}

	async function saveInviteNewUsers(event: SubmitEvent) {
		event.preventDefault();
		settingsMessage = settingsNotice = '';
		await withStepUp('settings', async () => {
			const saved = await api.setInviteNewUsers(inviteNewUsers as InviteNewUsers);
			inviteNewUsers = saved.invite_new_users;
			settingsNotice = m.password_login_saved();
		});
	}

	function methods(user: AdminUserInfo): string {
		const list: string[] = [];
		if (user.has_password) list.push(m.admin_method_password());
		if (user.totp_enabled) list.push(m.admin_method_totp());
		if (user.single_sign_on > 0) list.push(m.admin_method_sso());
		return list.length > 0 ? list.join(', ') : m.admin_method_none();
	}

	function summary(user: AdminUserInfo): string {
		const parts = [user.is_admin ? m.admin_role_admin() : m.admin_role_member()];
		if (user.disabled) parts.push(m.admin_status_disabled());
		return parts.join(' · ');
	}

	const confirmText: Record<Action, () => string> = {
		disable: () => m.admin_disable_confirm(),
		enable: () => '',
		grant: () => '',
		revoke: () => '',
		password: () => m.admin_password_reset_confirm(),
		totp: () => m.admin_totp_reset_confirm()
	};

	/** Destructive actions are confirmed first; the others run at once. */
	function ask(action: Action) {
		message = notice = '';
		if (confirmText[action]()) confirming = action;
		else void run(action);
	}
</script>

<main class="page">
	<h1 class="page-title">{m.admin_title()}</h1>

	{#if selected}
		<ListGroup header={selected.username}>
			<Cell label={m.admin_display_name()} value={selected.display_name} />
			<Cell label={m.admin_role()} value={summary(selected)} />
			<Cell label={m.admin_methods()} value={methods(selected)} />
			<Cell
				label={m.admin_last_active()}
				value={selected.last_active_at
					? dateTime.format(new Date(selected.last_active_at))
					: m.admin_never()}
			/>
			{#if selected.must_change_password}
				<Cell label={m.admin_must_change_password()} />
			{/if}
		</ListGroup>

		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		{#if oneTimePassword}
			<ListGroup header={m.admin_one_time_title()} footer={m.admin_one_time_hint()}>
				<Cell><code class="secret">{oneTimePassword}</code></Cell>
			</ListGroup>
		{/if}

		{#if pending?.section === 'user'}
			<Reauthenticate returnTo="admin" ondone={pending.retry} oncancel={() => (pending = null)} />
		{:else if confirming}
			<Notice>{confirmText[confirming]()}</Notice>
			<div class="actions">
				<Button onclick={() => confirming && run(confirming)} disabled={busy}>
					{m.admin_confirm()}
				</Button>
				<Button variant="plain" onclick={() => (confirming = null)}>{m.action_cancel()}</Button>
			</div>
		{:else}
			<div class="actions">
				{#if selected.id === data.me?.id}
					{#if selected.is_admin}
						<Button variant="plain" onclick={() => ask('revoke')} disabled={busy}>
							{m.admin_revoke()}
						</Button>
					{/if}
				{:else}
					{#if selected.disabled}
						<Button variant="plain" onclick={() => ask('enable')} disabled={busy}>
							{m.admin_enable()}
						</Button>
					{:else}
						<Button variant="plain" onclick={() => ask('disable')} disabled={busy}>
							{m.admin_disable()}
						</Button>
						<Button
							variant="plain"
							onclick={() => ask(selected.is_admin ? 'revoke' : 'grant')}
							disabled={busy}
						>
							{selected.is_admin ? m.admin_revoke() : m.admin_grant()}
						</Button>
					{/if}
					<!-- Another admin's password or TOTP: remove the role first (the server refuses too). -->
					{#if selected.has_password && !(selected.is_admin && !selected.disabled)}
						<Button variant="plain" onclick={() => ask('password')} disabled={busy}>
							{m.admin_password_reset()}
						</Button>
					{/if}
					{#if selected.totp_enabled && !(selected.is_admin && !selected.disabled)}
						<Button variant="plain" onclick={() => ask('totp')} disabled={busy}>
							{m.admin_totp_reset()}
						</Button>
					{/if}
				{/if}
			</div>
		{/if}
	{:else}
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		<ListGroup header={m.admin_users_section()}>
			{#each users as user (user.id)}
				<Cell>
					<button type="button" class="row" onclick={() => select(user.id)}>
						<span class="name">{user.username}</span>
						<span class="meta">{summary(user)} · {methods(user)}</span>
					</button>
				</Cell>
			{/each}
		</ListGroup>
		{#if nextCursor}
			<div class="actions">
				<Button variant="plain" onclick={() => loadUsers(nextCursor)}>
					{m.admin_more_users()}
				</Button>
			</div>
		{/if}

		<form onsubmit={saveInviteNewUsers}>
			<ListGroup header={m.admin_section()} footer={m.invite_new_users_hint()}>
				<Cell>
					<SegmentedControl
						label={m.invite_new_users_label()}
						options={[
							{ value: 'admins', label: m.invite_new_users_admins() },
							{ value: 'everyone', label: m.invite_new_users_everyone() }
						]}
						bind:value={inviteNewUsers}
					/>
				</Cell>
			</ListGroup>
			{#if settingsNotice}<Notice tone="info">{settingsNotice}</Notice>{/if}
			{#if settingsMessage}<Notice>{settingsMessage}</Notice>{/if}
			{#if pending?.section !== 'settings'}
				<div class="actions">
					<Button type="submit" disabled={busy}>{m.password_login_save()}</Button>
				</div>
			{/if}
		</form>
		{#if pending?.section === 'settings'}
			<Reauthenticate returnTo="admin" ondone={pending.retry} oncancel={() => (pending = null)} />
		{/if}

		<Invitations returnTo="admin" showCreator />
	{/if}

	<div class="actions">
		<Button variant="plain" onclick={back}>{m.action_back()}</Button>
	</div>
</main>

<style>
	.row {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		flex: 1;
		min-height: var(--tap);
		justify-content: center;
		padding: 0;
		border: 0;
		background: transparent;
		color: var(--text);
		font: inherit;
		text-align: start;
		cursor: pointer;
	}
	.row:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
		border-radius: var(--space-1);
	}
	.name {
		color: var(--accent);
	}
	.meta {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.secret {
		font-size: var(--input-size);
		overflow-wrap: anywhere;
		user-select: all;
	}
</style>
