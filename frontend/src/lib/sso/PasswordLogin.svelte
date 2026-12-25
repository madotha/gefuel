<script lang="ts">
	import { onMount } from 'svelte';
	import { api, type InstanceInfo, type PasswordLoginMode } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, ListGroup, Notice, SegmentedControl } from '#lib/ui/index.ts';
	import { providerName } from './name.ts';
	import Reauthenticate from './Reauthenticate.svelte';

	/** Who may use the password form, for the whole instance. Only with single sign-on: without it everyone needs a password. */
	interface Props {
		instance: InstanceInfo | null;
		/** Left out where the header above says it already. */
		header?: string;
	}

	let { instance, header }: Props = $props();

	const provider = $derived(providerName(instance));
	/** null: not known yet, or there is no single sign-on. */
	let mode = $state<string | null>(null);
	let notice = $state('');
	/** The limit would lock out this many users without single sign-on: ask first. */
	let lockedOut = $state(0);

	const loading = new ServerAction();
	const action = new ServerAction((failure) => {
		if (failure.kind !== 'problem' || failure.code !== 'users_without_single_sign_on') return false;
		lockedOut = failure.affectedUsers ?? 1;
		return true;
	});

	const load = () =>
		loading.run(async () => {
			if ((await api.oidcStatus()).enabled) mode = (await api.instanceSettings()).password_login;
		});
	onMount(load);

	async function save(confirm: boolean) {
		notice = '';
		lockedOut = 0;
		const wanted = mode as PasswordLoginMode;
		await action.run(async () => {
			mode = (await api.setPasswordLogin(wanted, confirm)).password_login;
			notice = m.password_login_saved();
		});
	}
</script>

{#if mode !== null}
	<form
		onsubmit={(event) => {
			event.preventDefault();
			void save(false);
		}}
	>
		<ListGroup id="password-login" {header} footer={m.password_login_hint({ provider })}>
			<Cell>
				<SegmentedControl
					label={m.password_login_label()}
					options={[
						{ value: 'all', label: m.password_login_all() },
						{ value: 'break_glass', label: m.password_login_break_glass() }
					]}
					bind:value={() => mode ?? 'all', (value) => (mode = value)}
				/>
			</Cell>
		</ListGroup>
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if action.message}<Notice>{action.message}</Notice>{/if}
		{#if lockedOut > 0}
			<Notice>{m.password_login_confirm_text({ count: String(lockedOut), provider })}</Notice>
		{/if}
		{#if !action.retry}
			<div class="actions">
				{#if lockedOut > 0}
					<Button disabled={action.busy} onclick={() => save(true)}>
						{m.password_login_confirm()}
					</Button>
					<Button variant="tinted" onclick={() => (lockedOut = 0)}>{m.action_cancel()}</Button>
				{:else}
					<Button type="submit" disabled={action.busy}>{m.password_login_save()}</Button>
				{/if}
			</div>
		{/if}
	</form>
	{#if action.retry}
		<Reauthenticate returnTo="admin" ondone={action.retry} oncancel={action.reset} />
	{/if}
{/if}
{#if loading.message}
	<Notice>{loading.message}</Notice>
	<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>
{/if}
