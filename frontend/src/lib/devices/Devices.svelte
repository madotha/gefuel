<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type SessionInfo } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { checkPush } from '#lib/push/push.svelte.ts';
	import { deviceName } from '#lib/push/rules.ts';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, ListGroup, Notice, Sheet, StatusPill } from '#lib/ui/index.ts';

	/** Where the account is signed in. One device is signed out with a tap, all others after a question. */
	interface Props {
		user: string;
		/** Devices were signed out: their push messages ended, too. */
		onended?: () => void;
	}
	let { user, onended }: Props = $props();

	let sessions = $state.raw<SessionInfo[] | null>(null);
	/** Why there is no list. */
	let problem = $state('');
	let notice = $state('');
	let asking = $state(false);
	let opener = $state<HTMLElement | null>(null);

	const others = $derived((sessions ?? []).filter(({ current }) => !current));
	// This device first, then as the server has them: the one used last at the top.
	const listed = $derived([...(sessions ?? []).filter(({ current }) => current), ...others]);

	const action = new ServerAction((failure) => {
		if (failure.kind === 'network') return m.devices_offline();
		// Signed out in the meantime, there or from another device: that is what was asked for.
		return failure.kind === 'problem' && failure.code === 'not_found';
	});

	const locale = getLocale();
	const day = new Intl.DateTimeFormat(locale, { dateStyle: 'medium' });
	const moment = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' });
	const nameOf = (session: SessionInfo) =>
		deviceName(session.user_agent) ?? m.push_device_unknown();
	const hintOf = (session: SessionInfo) => {
		const since = m.devices_since({ date: day.format(new Date(session.signed_in_at)) });
		return session.current
			? since
			: `${since} · ${m.devices_last_used({ date: moment.format(new Date(session.last_seen_at)) })}`;
	};

	/** Asks again; the page calls it when something else has signed devices out. */
	export async function reload(): Promise<void> {
		try {
			sessions = await api.sessions();
			problem = '';
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			sessions = null;
			problem = failure.kind === 'network' ? m.devices_offline() : failureMessage(failure);
		}
	}

	onMount(() => void reload());
	onPullRefresh(reload);

	async function end(run: () => Promise<void>, done: string) {
		if (action.busy) return;
		notice = '';
		await action.run(run);
		if (action.message) return;
		asking = false;
		notice = done;
		onended?.();
		await reload();
	}

	const signOut = (session: SessionInfo) =>
		end(() => api.endSession(session.id), m.devices_signed_out({ device: nameOf(session) }));
	const signOutOthers = () =>
		end(async () => {
			// First the messages to this browser are linked to its session, or they would end as well.
			await checkPush(user);
			await api.endOtherSessions();
		}, m.devices_all_signed_out());

	function ask(event: MouseEvent) {
		opener = event.currentTarget as HTMLElement;
		action.reset();
		notice = '';
		asking = true;
	}
</script>

{#if sessions}
	<ListGroup id="devices" header={m.devices_title()} footer={m.devices_hint()}>
		{#each listed as session (session.id)}
			<Cell label={nameOf(session)} hint={hintOf(session)}>
				{#if session.current}
					<StatusPill kind="value">{m.devices_this()}</StatusPill>
				{:else}
					<Button variant="tinted" disabled={action.busy} onclick={() => signOut(session)}>
						{m.action_logout()}<span class="visually-hidden">: {nameOf(session)}</span>
					</Button>
				{/if}
			</Cell>
		{/each}
	</ListGroup>
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if action.message && !asking}<Notice>{action.message}</Notice>{/if}
	{#if others.length > 0}
		<div class="actions">
			<Button variant="tinted" disabled={action.busy} onclick={ask}>{m.devices_all()}</Button>
		</div>
	{/if}
{:else if problem}
	<ListGroup id="devices" header={m.devices_title()}>
		<Cell label={problem} />
	</ListGroup>
	<div class="actions">
		<Button variant="tinted" onclick={reload}>{m.action_retry()}</Button>
	</div>
{/if}

<Sheet
	open={asking}
	title={m.devices_all_title()}
	closeLabel={m.action_close()}
	onclose={() => (asking = false)}
	returnFocus={opener}
>
	<p>{m.devices_all_text()}</p>
	{#if action.message}<Notice>{action.message}</Notice>{/if}
	<Button variant="danger" size="large" disabled={action.busy} onclick={signOutOthers}>
		{m.devices_all_submit()}
	</Button>
	<Button variant="tinted" size="large" onclick={() => (asking = false)}>
		{m.action_cancel()}
	</Button>
</Sheet>

<style>
	.actions {
		margin-bottom: var(--space-4);
	}
</style>
