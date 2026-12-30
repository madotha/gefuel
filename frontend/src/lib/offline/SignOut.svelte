<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { pendingInvitation } from '#lib/invitations/pending.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { resume } from '#lib/sso/resume.ts';
	import { dropDrafts } from '#lib/stops/draft.ts';
	import { endHere } from '#lib/push/push.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, Icon, Sheet } from '#lib/ui/index.ts';
	import { clearCache } from './cache.ts';
	import { waitingCount } from './outbox.svelte.ts';
	import { oweSignOut, settleSignOut } from './owed.ts';

	/**
	 * "Sign out": nothing of the account stays on the device but the stops that wait to be sent, and about those the user is
	 * asked first.
	 */
	interface Props {
		userId: string | undefined;
		size?: 'normal' | 'large';
		/** Only the sign, where there is little room. */
		small?: boolean;
	}

	let { userId, size = 'normal', small = false }: Props = $props();

	let count = $state(0);
	let busy = $state(false);

	async function ask() {
		if (busy) return;
		busy = true;
		count = userId === undefined ? 0 : await waitingCount(userId);
		busy = false;
		if (count > 0) pushState('', { ...page.state, signOut: true });
		else await leave();
	}

	async function leave() {
		if (busy) return;
		busy = true;
		// Even if the server cannot be reached, leave: the login page says what is wrong, and the server is told later. What is
		// on the device goes at once, without waiting for the answer; the start on the login page does wait for it.
		oweSignOut(userId ?? null);
		void settleSignOut(true);
		await endHere();
		dropDrafts();
		await clearCache();
		pendingInvitation.drop();
		resume.drop();
		toast.dismiss();
		lastLogin.me = null;
		lastLogin.failedCodeAttempts = 0;
		await goto(resolve('/login'), { invalidateAll: true });
		busy = false;
	}
</script>

<Button
	id="sign-out"
	variant="tinted"
	{size}
	title={small ? m.action_logout() : undefined}
	onclick={ask}
>
	{#if small || size === 'large'}<Icon name="sign-out" size={20} />{/if}
	<span class={{ 'visually-hidden': small }}>{m.action_logout()}</span>
</Button>

<Sheet
	open={page.state.signOut === true}
	title={count === 1
		? m.sign_out_waiting_title_one()
		: m.sign_out_waiting_title({ count: String(count) })}
	closeLabel={m.action_close()}
	onclose={() => history.back()}
>
	<p>{m.sign_out_waiting_text()}</p>
	<Button onclick={() => history.back()}>{m.sign_out_stay()}</Button>
	<Button variant="danger" disabled={busy} onclick={leave}>{m.sign_out_anyway()}</Button>
</Sheet>
