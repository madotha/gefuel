<script lang="ts">
	import '../app.css';
	import { untrack } from 'svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { adoptAccount, followSystem } from '#lib/appearance/appearance.svelte.ts';
	import { redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { stopHistory } from '#lib/history/history.svelte.ts';
	import VehiclePicker from '#lib/vehicles/VehiclePicker.svelte';
	import { accessChanges, ownChange } from '#lib/vehicles/access.ts';
	import { activeVehicle, canLog } from '#lib/vehicles/vehicles.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { startUpdateWatch } from '#lib/pwa/update.svelte.ts';
	import { currentTab, hasNavigation, type TabPath } from '#lib/shell.ts';
	import { dropDrafts } from '#lib/stops/draft.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, Notice, TabBar, Toast, UpdateNotice, type Tab } from '#lib/ui/index.ts';
	import { holdKeyboard } from '#lib/ui/keyboard.ts';

	let { data, children } = $props();

	// The server could not tell who is signed in (offline, busy): say so instead of guessing.
	const problem = $derived(
		data.me === null && data.failure !== null && redirectFor(data.failure) === null
			? failureMessage(data.failure)
			: null
	);

	const path = $derived(page.url.pathname);
	// The form on a stop's page is a form like /add: its footer takes the place of the tab bar.
	const editing = $derived(page.state.stop !== undefined);
	const navigation = $derived(hasNavigation(path, data.me !== null) && !editing);
	const tab = (to: TabPath, label: string, icon: Tab['icon']): Tab => ({
		label,
		icon,
		href: resolve(to),
		current: currentTab(to, path)
	});
	const tabs: [Tab, Tab, Tab, Tab] = $derived([
		tab('/', m.home_title(), 'home'),
		tab('/history', m.nav_history(), 'list'),
		tab('/stats', m.nav_stats(), 'chart'),
		tab('/more', m.nav_more(), 'more')
	]);
	const loggable = $derived(canLog(activeVehicle(data.vehicles, data.me?.default_vehicle_id)));

	$effect(startUpdateWatch);

	// Someone else signed in on this device: what the last account left unsaved is not theirs to see.
	const userId = $derived(data.me?.id);
	$effect(() => {
		if (userId !== undefined) dropDrafts(userId);
	});

	// Signed out: nothing of the account stays in memory.
	$effect(() => {
		if (data.me === null) stopHistory.clear();
	});

	// Access can change while the app is open: whoever loses it is told, instead of seeing a vehicle vanish. Not on the
	// pages that say it themselves.
	let known: { user: string; vehicles: Vehicle[] } | null = null;
	$effect(() => {
		const [user, vehicles] = [userId, data.vehicles];
		if (user === undefined) known = null;
		if (user === undefined || vehicles === null) return;
		const before = known?.user === user ? known.vehicles : [];
		known = { user, vehicles };
		untrack(() => {
			const news = accessChanges(before, vehicles).filter(({ id }) => !ownChange.take(id));
			const gone = (id: string) => !vehicles.some((vehicle) => vehicle.id === id);
			const told = news.find(
				({ id }) =>
					!gone(id) || (path !== resolve('/add') && path !== resolve('/vehicles/[id]', { id }))
			);
			if (told) toast.show({ text: told.text, ms: 12_000 });
		});
	});

	// The system's theme changes while "System" is chosen; the account's theme once it is loaded.
	$effect(followSystem);
	$effect(() => {
		const me = data.me;
		// Only a new account load counts, not the later choices that are read inside.
		if (me) untrack(() => adoptAccount(me.id, me.color_mode));
	});

	$effect(() => {
		document.documentElement.lang = getLocale();
		document.title = data.instance?.instance_name ?? m.app_name();
	});
</script>

<div class={{ 'with-nav': navigation }}>
	{#if problem}
		<div class="page">
			<Notice>{problem}</Notice>
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
		</div>
	{/if}
	{@render children()}
	{#if navigation}
		<TabBar
			label={m.nav_label()}
			appName={m.app_name()}
			{tabs}
			add={{
				label: m.nav_add(),
				href: loggable ? resolve('/add') : null,
				onclick: holdKeyboard
			}}
		/>
	{/if}
	{#if data.me && (navigation || path === resolve('/add'))}
		<VehiclePicker vehicles={data.vehicles} defaultId={data.me.default_vehicle_id} />
	{/if}
	<div class="messages">
		<Toast
			message={toast.current}
			closeLabel={m.action_close()}
			onclose={(message) => toast.dismiss(message)}
		/>
		<!-- Not over the save button of a stop: an update can wait until it is saved. -->
		{#if path !== resolve('/add') && !editing}<UpdateNotice />{/if}
	</div>
</div>
