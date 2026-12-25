<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type InviteNewUsers } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import { Button, Cell, ListGroup, Notice, SegmentedControl } from '#lib/ui/index.ts';

	/** Who may invite new users: admins, or everybody. */
	let choice = $state<string>('admins');
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');
	/** The server asks to confirm first; then it is saved. */
	let asked = $state(false);

	async function fail(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) await goto(resolve(target), { invalidateAll: true });
		else message = failureMessage(failure);
	}

	onMount(async () => {
		try {
			choice = (await api.instanceSettings()).invite_new_users;
		} catch (caught) {
			await fail(caught);
		}
	});

	async function save() {
		asked = false;
		busy = true;
		message = notice = '';
		try {
			choice = (await api.setInviteNewUsers(choice as InviteNewUsers)).invite_new_users;
			notice = m.password_login_saved();
		} catch (caught) {
			const failure = failureOf(caught);
			asked = failure.kind === 'problem' && failure.code === 'reauthentication_required';
			if (!asked) await fail(caught);
		} finally {
			busy = false;
		}
	}
</script>

<form
	onsubmit={(event) => {
		event.preventDefault();
		void save();
	}}
>
	<ListGroup id="invite-new-users" footer={m.invite_new_users_hint()}>
		<Cell>
			<SegmentedControl
				label={m.invite_new_users_label()}
				options={[
					{ value: 'admins', label: m.invite_new_users_admins() },
					{ value: 'everyone', label: m.invite_new_users_everyone() }
				]}
				bind:value={choice}
			/>
		</Cell>
	</ListGroup>
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if message}<Notice>{message}</Notice>{/if}
	{#if !asked}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.password_login_save()}</Button>
		</div>
	{/if}
</form>
{#if asked}
	<Reauthenticate returnTo="admin" ondone={save} oncancel={() => (asked = false)} />
{/if}
