<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		redirectFor,
		type Me,
		type PushDevice,
		type PushSettings
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { costsOffered } from '#lib/costs/offered.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { Button, Cell, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';
	import { checkPush, deviceHere, pushAbility, switchOff, switchOn } from './push.svelte.ts';
	import { deviceName } from './rules.ts';

	/** Reminders on the lock screen: for this device, what they say there, and the other devices. It counts at once. */
	let { me }: { me: Me } = $props();

	let settings = $state.raw<PushSettings | null>(null);
	let able = $state(pushAbility());
	let here = $state(untrack(() => deviceHere(me.id)));
	/** As tapped, until it is done. */
	let ahead = $state<boolean | null>(null);
	let detailAhead = $state<boolean | null>(null);
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');

	const offered = $derived(me.push_enabled && costsOffered(me));
	const mine = $derived(settings?.devices.find(({ id }) => id === here) ?? null);
	const others = $derived((settings?.devices ?? []).filter((device) => device !== mine));
	const on = $derived(ahead ?? (mine !== null && !mine.paused));
	const detail = $derived(detailAhead ?? me.notify_detail === 'detail');
	const hint = $derived(
		able === 'denied'
			? m.push_denied()
			: able === 'no'
				? window.isSecureContext
					? m.push_unsupported()
					: m.push_insecure()
				: mine?.paused
					? m.push_paused()
					: m.push_here_hint()
	);

	const dateFormat = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });
	const nameOf = (device: PushDevice) => deviceName(device.user_agent) ?? m.push_device_unknown();

	async function load() {
		settings = await api.push();
		here = deviceHere(me.id);
	}

	/** Runs `action`, says what went wrong, and shows what is true afterwards. */
	async function act(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		message = notice = '';
		try {
			await action();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			message = failureMessage(failure);
		} finally {
			able = pushAbility();
			ahead = detailAhead = null;
			busy = false;
		}
	}

	onMount(() => {
		if (!offered) return;
		void act(async () => {
			await checkPush(me.id);
			await load();
		});
	});
	onPullRefresh(() => (offered ? act(load) : undefined));

	const choose = (next: boolean) =>
		act(async () => {
			ahead = next;
			if (next) {
				// The question of the browser comes only right in the tap: nothing is waited for before.
				let done: boolean;
				try {
					done = await switchOn(me.id, settings!.public_key);
				} catch (caught) {
					if (failureOf(caught).kind === 'problem') throw caught;
					message = m.push_failed();
					return;
				}
				if (!done) notice = m.push_not_allowed();
			} else if (here) await switchOff(here);
			await load();
		});

	const chooseDetail = (next: boolean) =>
		act(async () => {
			detailAhead = next;
			await api.setNotifyDetail(next ? 'detail' : 'hint');
			await refreshAll();
		});

	const test = () =>
		act(async () => {
			const { result } = await api.testPushDevice(here!);
			if (result === 'sent') notice = m.push_test_sent();
			else if (result === 'gone') message = m.push_test_gone();
			else if (result === 'refused') message = m.push_test_refused();
			else message = m.push_test_unreachable();
			await load();
		});

	const remove = (id: string) =>
		act(async () => {
			await api.removePushDevice(id);
			await load();
		});
</script>

{#if offered}
	<ListGroup id="push" header={m.push_title()} footer={m.push_intro()}>
		{#if able === 'install'}
			<Cell label={m.push_install()} hint={m.push_install_hint()} href={resolve('/install')} />
		{:else}
			<Cell>
				<SwitchRow
					label={m.push_here()}
					{hint}
					disabled={settings === null || busy || (able !== 'yes' && !on)}
					bind:checked={() => on, (next) => void choose(next)}
				/>
			</Cell>
		{/if}
		<Cell>
			<SwitchRow
				label={m.push_detail()}
				hint={detail ? m.push_detail_on() : m.push_detail_off()}
				disabled={busy}
				bind:checked={() => detail, (next) => void chooseDetail(next)}
			/>
		</Cell>
	</ListGroup>
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if message}<Notice>{message}</Notice>{/if}
	{#if mine && !mine.paused}
		<div class="actions">
			<Button variant="tinted" disabled={busy} onclick={test}>{m.push_test()}</Button>
		</div>
	{/if}
	{#if others.length > 0}
		<ListGroup id="push-devices" header={m.push_others()}>
			{#each others as device (device.id)}
				<Cell
					label={nameOf(device)}
					hint={device.paused
						? m.push_other_paused()
						: m.push_since({ date: dateFormat.format(new Date(device.created_at)) })}
				>
					<Button variant="tinted" disabled={busy} onclick={() => remove(device.id)}>
						{m.push_remove()}<span class="visually-hidden">: {nameOf(device)}</span>
					</Button>
				</Cell>
			{/each}
		</ListGroup>
	{/if}
{/if}

<style>
	.actions {
		margin-bottom: var(--space-4);
	}
</style>
