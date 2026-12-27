<script lang="ts">
	import { onMount, tick } from 'svelte';
	import {
		api,
		failureOf,
		fieldErrors,
		type ChannelKind,
		type Me,
		type ReminderChannel
	} from '#lib/api/client.ts';
	import { fieldMessage } from '#lib/api/messages.ts';
	import { costsOffered } from '#lib/costs/offered.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import NotifyDetail from '#lib/push/NotifyDetail.svelte';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';
	import { channelName } from './name.ts';

	/** Reminders by mail, Telegram and Discord: only what the instance offers, and what this person has set up. */
	let { me }: { me: Me } = $props();

	/** How often it is asked whether the bot has heard of this person. */
	const POLL_MS = 3000;

	let channels = $state.raw<ReminderChannel[]>([]);
	/** The one that is being set up. */
	let open = $state<ChannelKind | null>(null);
	let address = $state('');
	let webhook = $state('');
	let code = $state('');
	/** To the bot, with a code for this person. */
	let link = $state<string | null>(null);
	let notice = $state('');
	let errors = $state<Record<string, string>>({});
	let form = $state<HTMLElement>();

	const action = new ServerAction((failure) => {
		errors = fieldErrors(failure);
		return Object.keys(errors).length > 0;
	});
	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	/** Told with the account: where there is nothing, nothing is asked for. */
	const any = $derived(me.reminder_channels && costsOffered(me));
	const shown = $derived(
		any ? channels.filter(({ offered, state }) => offered || state !== 'none') : []
	);
	const opened = $derived(shown.find(({ kind }) => kind === open) ?? null);

	async function load() {
		channels = (await api.channels()).channels;
	}
	const put = (channel: ReminderChannel) =>
		(channels = channels.map((one) => (one.kind === channel.kind ? channel : one)));

	function run(does: () => Promise<void>) {
		notice = '';
		errors = {};
		return action.run(does);
	}
	onMount(() => {
		if (any) void run(load);
	});
	onPullRefresh(() => (any ? run(load) : undefined));

	function hint({ kind, offered, state, target, paused }: ReminderChannel): string {
		if (!offered) return m.channel_not_offered();
		if (paused) return m.channel_paused();
		if (state === 'confirmed') return target ? m.channel_on_at({ target }) : m.channel_on();
		if (state === 'pending') return m.channel_pending();
		return {
			mail: m.channel_mail_hint,
			telegram: m.channel_telegram_hint,
			discord: m.channel_discord_hint
		}[kind]();
	}

	async function start(kind: ChannelKind) {
		action.reset();
		notice = '';
		errors = {};
		link = null;
		address = webhook = code = '';
		open = kind;
		await show();
	}

	/** The next step stands below the list: into view, and to its field if it has one. */
	async function show() {
		await tick();
		form?.scrollIntoView({ block: 'nearest' });
		form?.querySelector('input')?.focus();
	}

	const cancel = () =>
		run(async () => {
			const kind = open;
			open = null;
			link = null;
			// A code that was not used ends with it.
			if (kind && channels.find((one) => one.kind === kind)?.state === 'pending') {
				await api.removeChannel(kind);
				await load();
			}
		});

	const add = (kind: ChannelKind) =>
		run(async () => {
			const language = getLocale();
			const added = await api.addChannel(kind, {
				language,
				...(kind === 'mail' ? { address: address.trim() } : {}),
				...(kind === 'discord' ? { webhook: webhook.trim() } : {})
			});
			put(added.channel);
			link = added.link ?? null;
			// Never shown again, and not kept here either.
			webhook = '';
			if (added.channel.state === 'confirmed') done(kind);
			else await show();
		});

	const confirm = () =>
		run(async () => {
			put(await api.confirmMail(code.trim()));
			done('mail');
		});

	function done(kind: ChannelKind) {
		open = null;
		link = null;
		code = '';
		notice = m.channel_ready({ channel: channelName(kind) });
	}

	const test = (kind: ChannelKind) =>
		run(async () => {
			const { result } = await api.testChannel(kind);
			await load();
			const channel = channelName(kind);
			if (result === 'sent') notice = m.channel_test_sent({ channel });
			else if (result === 'gone') action.message = m.channel_test_gone({ channel });
			else if (result === 'refused') action.message = m.channel_test_refused({ channel });
			else action.message = m.channel_unreachable();
		});

	const remove = (kind: ChannelKind) =>
		run(async () => {
			await api.removeChannel(kind);
			await load();
			notice = m.channel_removed({ channel: channelName(kind) });
		});

	// The person is at the bot meanwhile: whether it worked is asked for here.
	$effect(() => {
		if (link === null) return;
		let asking = false;
		const ask = async () => {
			if (asking || document.visibilityState !== 'visible') return;
			asking = true;
			try {
				await load();
				const state = channels.find(({ kind }) => kind === 'telegram')?.state;
				if (state === 'confirmed') done('telegram');
				else if (state === 'none') {
					link = null;
					action.message = m.channel_code_expired();
				}
			} catch (caught) {
				// Once more in a moment; a signed-out session is told by the next tap.
				failureOf(caught);
			} finally {
				asking = false;
			}
		};
		const timer = setInterval(() => void ask(), POLL_MS);
		document.addEventListener('visibilitychange', ask);
		return () => {
			clearInterval(timer);
			document.removeEventListener('visibilitychange', ask);
		};
	});
</script>

{#if shown.length > 0}
	<ListGroup id="channels" header={m.channels_title()} footer={m.channels_intro()}>
		{#each shown as channel (channel.kind)}
			{const name = $derived(channelName(channel.kind))}
			<Cell label={name} hint={hint(channel)}>
				{#if channel.state === 'confirmed' || !channel.offered}
					<Button variant="tinted" disabled={action.busy} onclick={() => remove(channel.kind)}>
						{m.push_remove()}<span class="visually-hidden">: {name}</span>
					</Button>
				{:else if open !== channel.kind}
					<Button variant="tinted" disabled={action.busy} onclick={() => start(channel.kind)}>
						{m.channel_set_up()}<span class="visually-hidden">: {name}</span>
					</Button>
				{/if}
			</Cell>
		{/each}
		{#if !me.push_enabled}<NotifyDetail {me} />{/if}
	</ListGroup>

	{#if opened && opened.state !== 'confirmed'}
		<section class="card" bind:this={form} aria-labelledby="channel-form">
			<h3 id="channel-form">{channelName(opened.kind)}</h3>
			{#if opened.kind === 'mail' && opened.state === 'pending' && opened.target}
				<form
					onsubmit={(event) => {
						event.preventDefault();
						void confirm();
					}}
				>
					<p>{m.channel_code_sent({ target: opened.target })}</p>
					<TextField
						label={m.channel_code()}
						bind:value={code}
						inputmode="numeric"
						autocomplete="one-time-code"
						maxlength={6}
						error={error('code')}
						required
					/>
					<div class="buttons">
						<Button type="submit" disabled={action.busy}>{m.channel_confirm()}</Button>
						<Button variant="tinted" disabled={action.busy} onclick={cancel}>
							{m.action_cancel()}
						</Button>
					</div>
				</form>
			{:else if opened.kind === 'telegram'}
				<p>{link ? m.channel_telegram_open_text() : m.channel_telegram_text()}</p>
				<div class="buttons">
					{#if link}
						<Button href={link} external={m.about_opens()}>{m.channel_telegram_open()}</Button>
					{:else}
						<Button disabled={action.busy} onclick={() => add('telegram')}>
							{m.channel_telegram_link()}
						</Button>
					{/if}
					<Button variant="tinted" disabled={action.busy} onclick={cancel}>
						{m.action_cancel()}
					</Button>
				</div>
				{#if link}<p class="waiting" role="status">{m.channel_telegram_waiting()}</p>{/if}
			{:else}
				{const kind = $derived(opened.kind)}
				<form
					onsubmit={(event) => {
						event.preventDefault();
						void add(kind);
					}}
				>
					{#if kind === 'mail'}
						<TextField
							label={m.channel_address()}
							bind:value={address}
							type="email"
							autocomplete="email"
							maxlength={254}
							hint={m.channel_address_hint()}
							error={error('address')}
							required
						/>
					{:else}
						<TextField
							label={m.channel_webhook()}
							bind:value={webhook}
							type="url"
							autocomplete="off"
							maxlength={300}
							hint={m.channel_webhook_hint()}
							error={error('webhook')}
							required
						/>
					{/if}
					<div class="buttons">
						<Button type="submit" disabled={action.busy}>
							{kind === 'mail' ? m.channel_send_code() : m.channel_set_up()}
						</Button>
						<Button variant="tinted" disabled={action.busy} onclick={cancel}>
							{m.action_cancel()}
						</Button>
					</div>
				</form>
			{/if}
		</section>
	{/if}
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if action.message}<Notice>{action.message}</Notice>{/if}
	{#if shown.some(({ state, offered }) => state === 'confirmed' && offered)}
		<div class="tests">
			{#each shown.filter(({ state, offered }) => state === 'confirmed' && offered) as { kind } (kind)}
				<Button variant="tinted" disabled={action.busy} onclick={() => test(kind)}>
					{m.channel_test({ channel: channelName(kind) })}
				</Button>
			{/each}
		</div>
	{/if}
{/if}

<style>
	section {
		margin-bottom: var(--space-4);
		padding: var(--space-4);
	}
	h3 {
		margin: 0 0 var(--space-3);
		font-size: var(--text-body);
	}
	p {
		margin: 0 0 var(--space-3);
	}
	.waiting {
		margin: var(--space-3) 0 0;
		color: var(--text-secondary);
	}
	.buttons,
	.tests {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.buttons {
		margin-top: var(--space-3);
	}
	.tests {
		margin-bottom: var(--space-4);
	}
</style>
