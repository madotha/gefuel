<script lang="ts" module>
	/** Closed since the app was opened, by this account: it stays closed also when the server could not be told. */
	const closed = $state<{ user: string; news: boolean; hint: boolean }>({
		user: '',
		news: false,
		hint: false
	});
</script>

<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, type Me } from '#lib/api/client.ts';
	import { unseenNews, type Release } from '#lib/news/news.ts';
	import NewsSheet from '#lib/news/NewsSheet.svelte';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { thisDevice } from '#lib/pwa/device.ts';
	import { install } from '#lib/pwa/install.svelte.ts';
	import { update } from '#lib/pwa/update.svelte.ts';
	import { addComesFirst } from '#lib/stops/adding.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { extraOf } from './extra.ts';
	import InstallCard from './InstallCard.svelte';

	/** What the dashboard shows besides its content; which one, `extraOf` decides. */
	interface Props {
		me: Me;
		offline: boolean;
		/** The page has a notice of its own to say. */
		notice: boolean;
		/** A vehicle has a stop, as far as it is loaded. */
		hasStop: boolean;
	}

	let { me, offline, notice, hasStop }: Props = $props();

	untrack(() => {
		if (closed.user !== me.id) Object.assign(closed, { user: me.id, news: false, hint: false });
	});

	const news = $derived(closed.news ? null : unseenNews(me));
	const extra = $derived(
		extraOf({
			signedIn: true,
			onDashboard: page.url.pathname === resolve('/'),
			offline,
			busy:
				notice ||
				addComesFirst() ||
				vehicleSheet.open ||
				toast.current !== null ||
				update.waiting !== null,
			stopNeedsAttention:
				outbox.entries.some(({ state }) => state === 'refused') ||
				(outbox.pause === 'signed-out' && outbox.entries.length > 0),
			news: news !== null,
			newsClosedNow: closed.news,
			handheld: thisDevice() !== 'desktop',
			installed: install.installed,
			// Undefined: the server cannot remember it, so it is not asked for.
			hintClosed: closed.hint || me.install_hint_closed_at !== null,
			accountSince: me.created_at ?? null,
			hasStop,
			now: new Date()
		})
	);

	/** The list in the open sheet. */
	let shown = $state.raw<Release | null>(null);
	// Decided once, as soon as it is known which stops wait: a sheet that opens later would come under a finger that is on its
	// way to something else.
	let decided = false;
	$effect(() => {
		if (!outbox.ready || decided) return;
		decided = true;
		untrack(() => {
			if (extra === 'news') shown = news;
		});
	});

	function closeNews() {
		if (shown === null) return;
		const { version } = shown;
		shown = null;
		closed.news = true;
		// Not saved: it comes again when the app is opened the next time.
		void api.setNewsSeen(version).catch(() => undefined);
	}
	// Left with the browser's "Back": seen as well.
	onDestroy(closeNews);

	function closeHint() {
		closed.hint = true;
		void api.closeInstallHint().catch(() => undefined);
	}

	function notNow() {
		closeHint();
		// The button is gone: the focus goes to the top of the page, not nowhere.
		const title = document.querySelector<HTMLElement>('h1');
		title?.setAttribute('tabindex', '-1');
		title?.focus({ preventScroll: true });
	}

	// Whoever has the app needs no hint in the browser either, on no device.
	$effect(() => {
		if (install.installed && !offline && me.install_hint_closed_at === null && !closed.hint)
			untrack(closeHint);
	});
</script>

{#if extra === 'install' && shown === null}<InstallCard onclose={notNow} />{/if}
{#if shown}
	<NewsSheet open release={shown} running={me.app_version} onclose={closeNews} />
{/if}
