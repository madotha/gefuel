<script lang="ts">
	import '../app.css';
	import { tick, untrack } from 'svelte';
	import { afterNavigate, beforeNavigate, goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { navigating, page } from '$app/state';
	import { adoptAccount, followSystem } from '#lib/appearance/appearance.svelte.ts';
	import { redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { batch } from '#lib/history/batch.svelte.ts';
	import { stopHistory } from '#lib/history/history.svelte.ts';
	import { isHeld, leadsBack, leaveThen } from '#lib/leave.ts';
	import { costsOffered } from '#lib/costs/offered.ts';
	import { stockUp } from '#lib/offline/cache.ts';
	import { signOutOwed } from '#lib/offline/owed.ts';
	import { lookAgain, timesAsked } from '#lib/session/asking.ts';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { reportText } from '#lib/offline/texts.ts';
	import type { Report as SyncReport } from '#lib/offline/sync.ts';
	import MoreNav from '#lib/more/MoreNav.svelte';
	import VehicleNav from '#lib/vehicles/VehicleNav.svelte';
	import VehiclePicker from '#lib/vehicles/VehiclePicker.svelte';
	import { accessChanges, ownChange } from '#lib/vehicles/access.ts';
	import { activeVehicle, canLog } from '#lib/vehicles/vehicles.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	// Listens for the browser's offer to install the app, which comes once and early.
	import '#lib/pwa/install.svelte.ts';
	import { inbox } from '#lib/inbox/inbox.svelte.ts';
	import Bell from '#lib/inbox/Bell.svelte';
	import InboxSheet from '#lib/inbox/InboxSheet.svelte';
	import { planList } from '#lib/plans/plans.svelte.ts';
	import PlanSheet from '#lib/plans/PlanSheet.svelte';
	import { tellTimeZone } from '#lib/plans/zone.ts';
	import { checkAgain, checkPush, hearWorker } from '#lib/push/push.svelte.ts';
	import { isStandalone } from '#lib/pwa/device.ts';
	import { reloadParts } from '#lib/pwa/refresh.ts';
	import { lookForUpdate, startUpdateWatch } from '#lib/pwa/update.svelte.ts';
	import { movePages } from '#lib/nav.ts';
	import Shortcuts from '#lib/search/Shortcuts.svelte';
	import { currentTab, hasNavigation, isSection, type TabPath } from '#lib/shell.ts';
	import { addComesFirst, addKindOf, isAdding, openAdd } from '#lib/stops/adding.svelte.ts';
	import AddSheet from '#lib/stops/AddSheet.svelte';
	import { dropDrafts } from '#lib/stops/draft.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import {
		Button,
		desktop,
		Notice,
		PullRefresh,
		Report,
		sidebar,
		TabBar,
		Toast,
		UpdateNotice,
		type Tab
	} from '#lib/ui/index.ts';
	import { holdKeyboard } from '#lib/ui/keyboard.ts';

	let { data, children } = $props();

	// The server could not tell who is signed in (offline, busy): say so instead of guessing.
	const problem = $derived(
		data.me === null && data.failure !== null && redirectFor(data.failure) === null
			? failureMessage(data.failure)
			: null
	);

	const path = $derived(page.url.pathname);
	const editing = $derived(page.state.stop !== undefined);
	// On the phone the form on a stop's page takes the whole window: its footer takes the place of the tab bar. So does the bar
	// of a selection in the history.
	const navigation = $derived(
		hasNavigation(path, data.me !== null, desktop.current) &&
			(desktop.current || (!editing && page.state.selecting !== true))
	);
	/** On the desktop the list of "More" stands beside its sections. */
	const sections = $derived(navigation && desktop.current && isSection(path));
	// The tapped tab is marked at once, not only when its page has loaded. If the way there is given up, the mark goes back.
	const heading = $derived(
		navigating.to && !navigating.willUnload ? navigating.to.url.pathname : path
	);
	const tab = (to: TabPath, label: string, icon: Tab['icon']): Tab => ({
		label,
		icon,
		href: resolve(to),
		current: currentTab(to, heading)
	});
	const tabs: [Tab, Tab, Tab, Tab] = $derived([
		tab('/', m.home_title(), 'home'),
		tab('/history', m.nav_history(), 'list'),
		tab('/costs', m.nav_costs(), 'coin'),
		tab('/more', m.nav_more(), 'more')
	]);
	const loggable = $derived(canLog(activeVehicle(data.vehicles, data.me?.default_vehicle_id)));

	$effect(startUpdateWatch);
	movePages();

	// A form opens over the page, and on the desktop the page stays usable beside it.
	beforeNavigate(({ type, to, shallow, willUnload, cancel, ...navigation }) => {
		if (!to || shallow || willUnload || (type !== 'link' && type !== 'goto')) return;
		const clicked = 'event' in navigation ? navigation.event?.target : null;
		const link = clicked instanceof Element ? clicked.closest('a') : null;
		// The form for a new stop opens over the page, wherever a link leads to it.
		if (to.route.id === '/add') {
			cancel();
			// The sheet of a plan goes first: it would lie under the form.
			if (page.state.plan) leaveThen(() => void openAdd(link, addKindOf(to.url)));
			else void openAdd(link, addKindOf(to.url));
			return;
		}
		// What the app itself opens has asked already; a link closes the form first, which may ask.
		if (type !== 'link' || !isHeld() || (link && leadsBack(link))) return;
		cancel();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- the address of the link
		leaveThen(() => void goto(to.url));
	});

	// Someone else signed in on this device: what the last account left unsaved is not theirs to see.
	const userId = $derived(data.me?.id);
	$effect(() => {
		if (userId !== undefined) dropDrafts(userId);
	});

	// The stops that wait on this device: sent for the account they belong to, and only while it is signed in.
	$effect(() => {
		const user = userId;
		if (user !== undefined) return untrack(() => outbox.start(user, sent));
	});

	async function sent({ confirmed, refused, pause }: SyncReport) {
		const text = reportText(confirmed.length, refused.length);
		if (text !== null) toast.show({ text, ms: 12_000 });
		// Someone else is signed in by now: this tab must not go on as the old account.
		if (pause === 'other-account') return refreshAll();
		if (confirmed.length === 0) return;
		void stopHistory.refresh();
		// Not under an open form for a stored stop; the page loads again when it is left.
		if (page.state.stop === undefined) await refreshAll();
	}

	// The number on the bell, and where the person's day begins and ends.
	const ready = $derived(
		data.me !== null && !data.me.must_change_password && !data.me.setup_pending
	);
	$effect(() => {
		const user = ready ? (userId ?? null) : null;
		untrack(() => inbox.start(user));
	});
	$effect(() => {
		const me = data.me;
		if (me && ready && !data.offline) untrack(() => tellTimeZone(me));
	});

	// Push messages: whether they are still for this person, and what the service worker says while the app is open.
	$effect(() => {
		const user = ready && !data.offline ? userId : undefined;
		if (user !== undefined) untrack(() => void checkPush(user));
		else if (data.me === null) checkAgain();
	});
	$effect(() =>
		hearWorker((news) => {
			if (news.type === 'PUSHED') return inbox.changed();
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- the address of the message
			leaveThen(() => void goto(news.path));
		})
	);

	// The copies for the next pump without reception.
	$effect(() => {
		const [user, vehicles, offline] = [userId, data.vehicles, data.offline];
		if (user === undefined || vehicles === null || offline) return;
		untrack(
			() =>
				void stockUp(
					user,
					vehicles.filter(canLog).map(({ id }) => id)
				)
		);
	});

	// Another page: shown with what the app has, while the server is asked whether that is still so.
	let askedBefore = 0;
	beforeNavigate(() => void (askedBefore = timesAsked()));
	afterNavigate(({ from, to, type, shallow }) => {
		if (type === 'enter' || shallow || from?.url?.pathname === to?.url?.pathname) return;
		// Unless the page change itself has asked (`invalidateAll`).
		if (data.said === null) return;
		// Signed out in another window without a connection: that comes first, here too.
		if (signOutOwed()) void refreshAll();
		else if (askedBefore === timesAsked()) void lookAgain(() => data.said);
	});

	/** The app runs on what is stored, or the server has not heard of a sign-out: look whether it can be reached again. */
	function reconnect() {
		if ((data.offline || signOutOwed()) && document.visibilityState === 'visible')
			void refreshAll();
	}

	/** Not where something is typed or open: what is pulled there is the form or the sheet. */
	const pullable = (under: Element) =>
		hasNavigation(path, data.me !== null) &&
		navigating.to === null &&
		!isHeld() &&
		Object.keys(page.state).length === 0 &&
		document.querySelector('dialog[open]') === null &&
		under.closest('textarea, input:focus') === null;

	/** Pulled down: everything on the page is asked for again, in place, so nothing typed is lost. */
	async function pulled() {
		lookForUpdate();
		void outbox.run();
		if (path !== resolve('/inbox')) inbox.changed();
		await Promise.all([refreshAll(), reloadParts()]);
		await tick();
		if (data.offline) toast.show({ text: m.refresh_offline() });
	}

	// Signed out: nothing of the account stays in memory.
	$effect(() => {
		if (data.me !== null) return;
		stopHistory.clear();
		batch.answer(null);
		toast.report = null;
	});

	// Also when another account takes over without a sign-out here (in another tab): plans can be for one person only.
	// Before the pages below load theirs.
	let planner: string | undefined;
	$effect.pre(() => {
		if (planner !== undefined && planner !== userId) untrack(() => planList.clear());
		planner = userId;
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
				({ id }) => !gone(id) || (!isAdding() && path !== resolve('/vehicles/[id]', { id }))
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

{#snippet bell()}<Bell sheet />{/snippet}

<svelte:window ononline={reconnect} />
<svelte:document
	onvisibilitychange={() => {
		reconnect();
		inbox.visible(document.visibilityState === 'visible');
	}}
/>

<div
	class={{ 'with-nav': navigation, rail: sidebar.folded }}
	style:--nav-chosen={sidebar.chosen === undefined ? undefined : `${sidebar.chosen / 16}rem`}
>
	{#if problem}
		<div class="page">
			<Notice>{problem}</Notice>
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
		</div>
	{/if}
	{#if navigation && desktop.current && data.me}
		<VehicleNav
			{tabs}
			vehicles={data.vehicles}
			shownId={data.me.default_vehicle_id}
			defaultId={data.defaultId}
			costs={costsOffered(data.me)}
			{bell}
		/>
	{/if}
	<!-- The same element on both layouts: a window that changes its width keeps what is typed on the page. -->
	<div data-page>
		<div class={{ sections }}>
			{#if sections && data.me}<MoreNav me={data.me} vehicles={data.vehicles} />{/if}
			<!-- From section to section the list beside them stands still. -->
			<div data-page={sections ? '' : undefined}>{@render children()}</div>
		</div>
	</div>
	{#if navigation && !desktop.current}
		<TabBar
			label={m.nav_label()}
			{tabs}
			add={{
				label: m.nav_add(),
				href: loggable ? resolve('/add') : null,
				onclick: holdKeyboard
			}}
		/>
	{/if}
	{#if data.me && navigation}
		<VehiclePicker
			vehicles={data.vehicles}
			shownId={data.me.default_vehicle_id}
			defaultId={data.defaultId}
		/>
	{/if}
	{#if data.me && ready}
		<!-- In this order: what is opened from another one lies on top of it. -->
		<InboxSheet />
		<Shortcuts me={data.me} sso={data.instance?.oidc_enabled === true} />
		{#key data.me.id}<PlanSheet me={data.me} vehicles={data.vehicles} />{/key}
	{/if}
	{#if data.me && !data.me.must_change_password}
		<AddSheet me={data.me} vehicles={data.vehicles} offline={data.offline} />
	{/if}
	<!-- A browser has its own. -->
	{#if data.me && isStandalone()}
		<PullRefresh enabled={pullable} refresh={pulled} busyLabel={m.refresh_busy()} />
	{/if}
	<div class="messages">
		<Report
			report={toast.report}
			closeLabel={m.action_close()}
			onclose={() => (toast.report = null)}
		/>
		<Toast
			message={toast.current}
			closeLabel={m.action_close()}
			onclose={(message) => toast.dismiss(message)}
		/>
		<!-- Not over the save button of a stop: an update can wait until it is saved. -->
		{#if !editing && !addComesFirst()}<UpdateNotice />{/if}
	</div>
</div>
