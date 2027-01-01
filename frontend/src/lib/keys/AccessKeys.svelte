<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		redirectFor,
		type AccessKeyInfo,
		type Me,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import { Button, Cell, ListGroup, Notice, Sheet } from '#lib/ui/index.ts';
	import NewKey from './NewKey.svelte';

	/** Keys with which other programs read: the list, a sheet for a new one, and one for each that is there. */
	interface Props {
		me: Me;
		vehicles: Vehicle[];
		/** How many there are; the page asks about them when the password changes. */
		count?: number;
	}
	let { me, vehicles, count = $bindable(0) }: Props = $props();

	let keys = $state.raw<AccessKeyInfo[] | null>(null);
	/** Why there is no list. */
	let problem = $state('');
	let notice = $state('');
	let making = $state(false);
	let chosen = $state.raw<AccessKeyInfo | null>(null);
	/** Revoking asks first. */
	let asking = $state(false);
	let opener = $state<HTMLElement | null>(null);

	const on = $derived(me.access_keys_enabled);
	const day = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium' });
	const moment = new Intl.DateTimeFormat(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });

	const action = new ServerAction((failure) => {
		if (failure.kind === 'network') return m.program_offline();
		// Revoked meanwhile from another device: that is what was asked for, or there is nothing left to renew.
		return failure.kind === 'problem' && failure.code === 'not_found';
	});

	const reach = (key: AccessKeyInfo) =>
		key.vehicle_id === null
			? m.program_all_vehicles()
			: (key.vehicle_name ?? m.program_vehicle_gone());
	const until = (key: AccessKeyInfo) => {
		const date = day.format(new Date(key.expires_at));
		return key.expired ? m.program_expired({ date }) : m.program_until({ date });
	};
	const kindOf = (key: AccessKeyInfo) =>
		key.kind === 'widget' ? m.program_kind_widget() : m.program_kind_read();
	const used = (key: AccessKeyInfo) =>
		key.last_used_at ? moment.format(new Date(key.last_used_at)) : m.program_never_used();

	/** Asks again; the page calls it when a new password has ended them. */
	export async function reload(): Promise<void> {
		try {
			keys = await api.accessKeys();
			count = keys.length;
			problem = '';
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			keys = null;
			problem = failure.kind === 'network' ? m.program_offline() : failureMessage(failure);
		}
	}

	onMount(() => void reload());
	onPullRefresh(reload);

	function open(event: MouseEvent, key: AccessKeyInfo | null) {
		opener = event.currentTarget as HTMLElement;
		action.reset();
		notice = '';
		asking = false;
		chosen = key;
		making = key === null;
	}

	async function change(run: () => Promise<unknown>, done: string) {
		await action.run(async () => {
			await run();
			notice = done;
		});
		if (action.message || action.retry) return;
		chosen = null;
		await reload();
	}
	const renew = (key: AccessKeyInfo) =>
		change(() => api.renewAccessKey(key.id), m.program_renewed({ name: key.name }));
	const revoke = (key: AccessKeyInfo) =>
		change(() => api.revokeAccessKey(key.id), m.program_revoked({ name: key.name }));
</script>

{#if on || count > 0}
	{#if keys}
		<ListGroup
			id="access-keys"
			header={m.program_title()}
			footer={on ? m.program_hint() : m.program_off()}
		>
			{#each keys as key (key.id)}
				<Cell
					label={key.name}
					hint={`${kindOf(key)} · ${reach(key)} · ${until(key)}`}
					popup
					onclick={(event) => open(event, key)}
				/>
			{:else}
				<Cell label={m.program_none()} />
			{/each}
		</ListGroup>
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if on}
			<div class="actions">
				<Button variant="tinted" onclick={(event: MouseEvent) => open(event, null)}>
					{m.program_new()}
				</Button>
			</div>
		{/if}
	{:else if problem}
		<ListGroup id="access-keys" header={m.program_title()}>
			<Cell label={problem} />
		</ListGroup>
		<div class="actions">
			<Button variant="tinted" onclick={reload}>{m.action_retry()}</Button>
		</div>
	{/if}
{/if}

<Sheet
	open={making}
	title={m.program_new()}
	closeLabel={m.action_close()}
	onclose={() => (making = false)}
	returnFocus={opener}
	tall
>
	{#if making}
		<NewKey {vehicles} onmade={() => void reload()} onclose={() => (making = false)} />
	{/if}
</Sheet>

<Sheet
	open={chosen !== null}
	title={asking ? m.program_revoke_title() : (chosen?.name ?? '')}
	closeLabel={m.action_close()}
	onclose={() => (chosen = null)}
	returnFocus={opener}
>
	{#if chosen}
		{const key = $derived(chosen)}
		{#if action.retry}
			<Reauthenticate returnTo="settings" ondone={action.retry} oncancel={action.reset} />
		{:else if asking}
			<p>{m.program_revoke_text({ name: key.name })}</p>
			{#if action.message}<Notice>{action.message}</Notice>{/if}
			<Button variant="danger" size="large" disabled={action.busy} onclick={() => revoke(key)}>
				{m.program_revoke()}
			</Button>
			<Button variant="tinted" size="large" onclick={() => (asking = false)}>
				{m.action_cancel()}
			</Button>
		{:else}
			<ListGroup>
				<Cell label={m.program_kind()} value={kindOf(key)} />
				<Cell label={m.program_vehicle()} value={reach(key)} />
				<Cell label={m.program_valid()} value={until(key)} />
				<Cell label={m.program_last_used()} value={used(key)} />
				<Cell label={m.program_begins()} value={`${key.prefix}…`} />
			</ListGroup>
			{#if action.message}<Notice>{action.message}</Notice>{/if}
			{#if on}
				<Button size="large" disabled={action.busy} onclick={() => renew(key)}>
					{key.valid_days === 365 ? m.program_renew_year() : m.program_renew_days()}
				</Button>
			{/if}
			<Button variant="tinted" size="large" onclick={() => (asking = true)}>
				{m.program_revoke()}
			</Button>
		{/if}
	{/if}
</Sheet>

<style>
	.actions {
		margin-bottom: var(--space-4);
	}
</style>
