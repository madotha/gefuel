<script lang="ts">
	import { onMount, tick, type Snippet } from 'svelte';
	import { goto, replaceState } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { api, failureOf, redirectFor, type AdminUserInfo, type Me } from '#lib/api/client.ts';
	import { failureMessage, oidcErrorMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { backTo } from '#lib/nav.ts';
	import { handle } from '#lib/person.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import { initials } from '#lib/sharing/people.ts';
	import {
		Avatar,
		Button,
		Cell,
		desktop,
		Icon,
		ListGroup,
		Notice,
		Sheet,
		TopBar
	} from '#lib/ui/index.ts';
	import InsecureNotice from './InsecureNotice.svelte';
	import UserTable from './UserTable.svelte';

	/** The users: one opens on the phone in place of the list, on the desktop in the sheet beside the table. */
	let { me }: { me: Me | null } = $props();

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
	let busy = $state(false);
	// Back from the provider without a step-up.
	const refused = page.url.searchParams.get('oidc_error');
	let message = $state(refused ? oidcErrorMessage(refused) : '');
	let notice = $state(
		page.url.searchParams.get('oidc') === 'reauthenticated' ? m.sso_reauthenticated_notice() : ''
	);
	// An action that waits for the step-up.
	let pending = $state<{ retry: () => Promise<void> } | null>(null);

	const dateTime = new Intl.DateTimeFormat(getLocale(), {
		dateStyle: 'medium',
		timeStyle: 'short'
	});

	async function fail(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			return;
		}
		message = failureMessage(failure);
	}

	/** Runs `action`; a step-up refusal asks to confirm first and runs it again. */
	async function withStepUp(action: () => Promise<void>) {
		busy = true;
		try {
			await action();
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				pending = {
					retry: async () => {
						pending = null;
						await withStepUp(action);
					}
				};
				return;
			}
			await fail(caught);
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
			await fail(caught);
		}
	}

	onMount(() => void loadUsers());
	onPullRefresh(() => loadUsers());

	const up = backTo('/admin', { from: ['/admin'] });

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

	// ---- The desktop: the user in a sheet beside the table ----

	let sheet = $state<Sheet>();
	let table = $state<HTMLElement>();
	const at = $derived(users.findIndex((user) => user.id === selectedId));
	let lastShown = $state('');
	/** The row of the user in the sheet gets the focus back. */
	const row = $derived(
		table?.querySelector<HTMLElement>(`button[data-user="${selectedId ?? lastShown}"]`) ?? null
	);

	async function openBeside(id: string) {
		if (selectedId === null) {
			lastShown = id;
			select(id);
			return;
		}
		// One history entry for the sheet, however many users it shows.
		walk(id);
		await tick();
		sheet?.focusTitle();
	}

	function walk(id: string) {
		reset();
		lastShown = id;
		replaceState('', { user: id });
	}

	/** The arrows. At the end of the list they are dimmed, not disabled: that would take the focus away. */
	function step(by: -1 | 1) {
		const next = users[at + by];
		if (next) walk(next.id);
	}

	let closing = false;
	function close() {
		// Escape and a click at the same time must not go back twice.
		if (closing || selectedId === null) return;
		closing = true;
		reset();
		addEventListener('popstate', () => (closing = false), { once: true });
		history.back();
	}

	function back() {
		if (selectedId === null) up();
		else close();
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
		await withStepUp(async () => {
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
			if (action === 'revoke' && user.id === me?.id) {
				await goto(resolve('/'), { invalidateAll: true });
			}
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

	const lastActive = (user: AdminUserInfo): string =>
		user.last_active_at ? dateTime.format(new Date(user.last_active_at)) : m.admin_never();

	const label: Record<Action, () => string> = {
		disable: m.admin_disable,
		enable: m.admin_enable,
		grant: m.admin_grant,
		revoke: m.admin_revoke,
		password: m.admin_password_reset,
		totp: m.admin_totp_reset
	};

	/** What an admin may do with a user's account. */
	function accountActions(user: AdminUserInfo): Action[] {
		if (user.id === me?.id) return user.is_admin ? ['revoke'] : [];
		return user.disabled ? ['enable'] : ['disable', user.is_admin ? 'revoke' : 'grant'];
	}

	/** Another admin's password or TOTP: remove the role first (the server refuses too). */
	function signInActions(user: AdminUserInfo): Action[] {
		if (user.id === me?.id || (user.is_admin && !user.disabled)) return [];
		const list: Action[] = [];
		if (user.has_password) list.push('password');
		if (user.totp_enabled) list.push('totp');
		return list;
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

{#snippet facts(user: AdminUserInfo)}
	<Cell label={m.profile_username()} value={user.username} />
	<Cell label={m.admin_role()} value={summary(user)} />
	<Cell label={m.admin_methods()} value={methods(user)} />
	<Cell label={m.admin_last_active()} value={lastActive(user)} />
	{#if user.must_change_password}
		<Cell label={m.admin_must_change_password()} />
	{/if}
{/snippet}

{#snippet buttons(actions: Action[])}
	{#each actions as action (action)}
		<Button variant="tinted" onclick={() => ask(action)} disabled={busy}>{label[action]()}</Button>
	{/each}
{/snippet}

<!-- What happened, and what is asked; in between the actions of the caller. -->
{#snippet actions(user: AdminUserInfo, choices: Snippet<[AdminUserInfo]>)}
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if message}<Notice>{message}</Notice>{/if}
	{#if oneTimePassword}
		<ListGroup header={m.admin_one_time_title()} footer={m.admin_one_time_hint()}>
			<Cell><code class="secret">{oneTimePassword}</code></Cell>
		</ListGroup>
	{/if}

	{#if pending}
		<Reauthenticate returnTo="admin" ondone={pending.retry} oncancel={() => (pending = null)} />
	{:else if confirming}
		<Notice>{confirmText[confirming]()}</Notice>
		<div class="actions">
			<Button onclick={() => confirming && run(confirming)} disabled={busy}>
				{m.admin_confirm()}
			</Button>
			<Button variant="tinted" onclick={() => (confirming = null)}>{m.action_cancel()}</Button>
		</div>
	{:else}
		{@render choices(user)}
	{/if}
{/snippet}

{#snippet buttonsOnPhone(user: AdminUserInfo)}
	<div class="actions">
		{@render buttons([...accountActions(user), ...signInActions(user)])}
	</div>
{/snippet}

{#snippet buttonsInSheet(user: AdminUserInfo)}
	{#if accountActions(user).length > 0}
		<p class="small-title">{m.home_account_title()}</p>
		{@render buttons(accountActions(user))}
	{/if}
	{#if signInActions(user).length > 0}
		<p class="small-title">{m.admin_methods()}</p>
		{@render buttons(signInActions(user))}
	{/if}
	{#if user.id !== me?.id && !user.disabled}
		<p class="hint">{m.admin_asks_first()}</p>
	{/if}
{/snippet}

{#snippet moreUsers()}
	{#if nextCursor}
		<div class="actions">
			<Button variant="tinted" onclick={() => loadUsers(nextCursor)}>
				{m.admin_more_users()}
			</Button>
		</div>
	{/if}
{/snippet}

<main class={['page', { 'beside-sheet': desktop.current && selected !== null }]}>
	<TopBar title={m.admin_users_section()} onback={back} backLabel={m.action_back()} section />
	{#if desktop.current}<InsecureNotice />{/if}

	{#if desktop.current}
		{#if !selected}
			{#if notice}<Notice tone="info">{notice}</Notice>{/if}
			{#if message}<Notice>{message}</Notice>{/if}
		{/if}
		<p class="count">{m.admin_loaded({ count: String(users.length) })}</p>
		<div bind:this={table}>
			<UserTable
				{users}
				me={me?.id}
				openId={selectedId}
				{methods}
				{lastActive}
				onopen={(id) => void openBeside(id)}
			/>
		</div>
		{@render moreUsers()}
		<Sheet
			bind:this={sheet}
			beside
			open={selected !== null}
			title={selected?.display_name ?? ''}
			note={selected ? handle(selected) : undefined}
			closeLabel={m.action_close()}
			onclose={close}
			returnFocus={row}
		>
			{#snippet lead()}<Avatar text={initials(selected?.display_name ?? '')} />{/snippet}
			{#snippet tools()}
				<span class="arrows">
					<button
						type="button"
						aria-label={m.admin_previous()}
						aria-disabled={at <= 0}
						onclick={() => step(-1)}
					>
						<Icon name="up" size={20} weight={2.4} />
					</button>
					<button
						type="button"
						aria-label={m.admin_next()}
						aria-disabled={at === users.length - 1}
						onclick={() => step(1)}
					>
						<Icon name="down" size={20} weight={2.4} />
					</button>
				</span>
			{/snippet}
			{#if selected}
				<div class="user">
					<ListGroup>{@render facts(selected)}</ListGroup>
					{@render actions(selected, buttonsInSheet)}
				</div>
			{/if}
		</Sheet>
	{:else if selected}
		<ListGroup header={selected.display_name}>{@render facts(selected)}</ListGroup>
		{@render actions(selected, buttonsOnPhone)}
	{:else}
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		<ListGroup>
			{#each users as user (user.id)}
				<Cell
					label={user.display_name}
					hint={[handle(user), summary(user), methods(user)].filter(Boolean).join(' · ')}
					onclick={() => select(user.id)}
				/>
			{/each}
		</ListGroup>
		{@render moreUsers()}
	{/if}
</main>

<style>
	.secret {
		font-size: var(--input-size);
		overflow-wrap: anywhere;
		user-select: all;
	}
	/* Everything below is for the desktop. */
	.count {
		margin-block: 0 var(--space-3);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.hint {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.arrows {
		display: flex;
	}
	.arrows button {
		display: flex;
		align-items: center;
		justify-content: center;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: transparent;
		color: var(--accent-text-glass);
		cursor: pointer;
	}
	.arrows button[aria-disabled='true'] {
		color: var(--text-secondary);
		opacity: 0.45;
		cursor: default;
	}
	.user {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	.user > :global(*) {
		margin-block: 0;
	}
	.user :global(.card) {
		background: var(--card-sheet);
	}
	.user > :global(button) {
		justify-content: flex-start;
	}
	.small-title {
		padding: var(--space-1) 0.375rem 0;
		font-size: var(--text-footnote);
		font-weight: 700;
		color: var(--text-secondary);
	}
</style>
