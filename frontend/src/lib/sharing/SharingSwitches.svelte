<script lang="ts">
	import { onMount } from 'svelte';
	import { afterNavigate, refreshAll } from '$app/navigation';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { api, type Me } from '#lib/api/client.ts';
	import { oidcErrorMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { resume, type SharingSetting } from '#lib/sso/resume.ts';
	import { Button, Cell, ListGroup, Notice, Sheet, SwitchRow } from '#lib/ui/index.ts';
	import { ServerAction } from './action.svelte.ts';
	import StepUp from './StepUp.svelte';

	/** The two ways to share a vehicle, for the whole instance. A switch counts at once, unless something ends with it. */
	let { me }: { me: Me } = $props();

	type Switches = Record<SharingSetting, boolean>;

	/** As the server has it; null: not known yet. */
	let saved = $state.raw<Switches | null>(null);
	/** As shown: a tapped switch moves before the answer, and back when it is refused or cancelled. */
	const shown = $state<Switches>({ share_from_list: false, share_by_link: false });
	let pending = $state.raw<{ setting: SharingSetting; on: boolean } | null>(null);
	let notice = $state('');
	/** Why the identity provider sent the browser back without a step-up. */
	let refused = $state('');
	const action = new ServerAction();
	const loading = new ServerAction();

	function accept(settings: Switches) {
		saved = {
			share_from_list: settings.share_from_list,
			share_by_link: settings.share_by_link
		};
		Object.assign(shown, saved);
		// Back from the identity provider: as it was tapped.
		if (pending) shown[pending.setting] = pending.on;
	}

	const load = () => loading.run(async () => accept(await api.instanceSettings()));
	onMount(load);

	const asked = $derived(page.state.sharingSwitch === true && pending !== null);
	const ask = () => {
		if (page.state.sharingSwitch !== true) pushState('', { ...page.state, sharingSwitch: true });
	};
	function close(): Promise<void> {
		if (page.state.sharingSwitch !== true) return Promise.resolve();
		return new Promise((done) => {
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.back();
		});
	}

	// Closed in any way (also with the back gesture) without an answer: the switch goes back.
	let wasOpen = false;
	$effect(() => {
		const open = page.state.sharingSwitch === true;
		if (wasOpen && !open && pending !== null) giveUp();
		wasOpen = open;
	});
	function giveUp() {
		pending = null;
		action.reset();
		if (saved) Object.assign(shown, saved);
	}

	function toggle(setting: SharingSetting, on: boolean) {
		shown[setting] = on;
		notice = refused = '';
		action.reset();
		pending = { setting, on };
		// Links that are open end for good: that is asked first.
		if (setting === 'share_by_link' && !on) ask();
		else void save();
	}

	async function save() {
		const change = pending;
		if (change === null) return;
		await action.run(async () => {
			// The rest of the settings is sent back as it is now.
			const { instance_name, default_language, default_currency } = await api.instanceSettings();
			const settings = await api.updateInstanceSettings({
				instance_name,
				default_language,
				default_currency,
				[change.setting]: change.on
			});
			pending = null;
			accept(settings);
			await close();
			// The rest of the app reads in the account which ways are on.
			await refreshAll();
			notice = m.sharing_switch_saved();
		});
		if (action.retry) {
			ask();
			return;
		}
		if (pending !== null && !asked) {
			const message = action.message;
			giveUp();
			action.message = message;
		}
	}

	afterNavigate(({ type }) => {
		if (type !== 'enter') return;
		const kept = resume.peek();
		if (kept === null || kept.user !== me.id || kept.action.view !== 'switch') return;
		resume.drop();
		const error = page.url.searchParams.get('oidc_error');
		if (error) refused = oidcErrorMessage(error);
		pending = { setting: kept.action.setting, on: kept.action.on };
		shown[kept.action.setting] = kept.action.on;
		ask();
	});

	const title = $derived.by(() => {
		if (pending === null) return '';
		const name = pending.setting === 'share_from_list' ? m.sharing_list() : m.sharing_link_way();
		return pending.on ? m.sharing_switch_on({ name }) : m.sharing_switch_off({ name });
	});
	const text = $derived.by(() => {
		if (pending === null) return '';
		if (pending.setting === 'share_from_list') {
			return pending.on ? m.sharing_list_hint() : m.sharing_list_off_text();
		}
		return pending.on ? m.sharing_link_way_hint() : m.sharing_link_off_text();
	});
</script>

<ListGroup header={m.sharing_admin_title()} footer={m.sharing_admin_hint()}>
	<Cell id="sharing-list">
		<SwitchRow
			label={m.sharing_list()}
			hint={m.sharing_list_hint()}
			disabled={saved === null || action.busy}
			bind:checked={() => shown.share_from_list, (on) => toggle('share_from_list', on)}
		/>
	</Cell>
	<Cell id="sharing-link">
		<SwitchRow
			label={m.sharing_link_way()}
			hint={m.sharing_link_way_hint()}
			disabled={saved === null || action.busy}
			bind:checked={() => shown.share_by_link, (on) => toggle('share_by_link', on)}
		/>
	</Cell>
</ListGroup>
{#if notice}<Notice tone="info">{notice}</Notice>{/if}
{#if loading.message}
	<Notice>{loading.message}</Notice>
	<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>
{/if}
{#if action.message && !asked}<Notice>{action.message}</Notice>{/if}

<Sheet open={asked} {title} closeLabel={m.action_close()} onclose={() => void close()}>
	{#if refused}<Notice>{refused}</Notice>{/if}
	{#if action.retry && pending}
		<StepUp
			{action}
			returnTo="admin"
			keep={{ user: me.id, vehicle: null, action: { view: 'switch', ...pending } }}
			oncancel={() => void close()}
		/>
	{:else}
		<p>{text}</p>
		{#if action.message}<Notice>{action.message}</Notice>{/if}
		<Button size="large" disabled={action.busy} onclick={save}>
			{pending?.on ? m.sharing_switch_on_submit() : m.sharing_switch_off_submit()}
		</Button>
		<Button variant="tinted" size="large" onclick={() => void close()}>{m.action_cancel()}</Button>
	{/if}
</Sheet>
