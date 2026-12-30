<script lang="ts">
	import { hasBoard } from '#lib/dashboard/board.ts';
	import { afterNavigate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { adminSections } from '#lib/admin/sections.ts';
	import { GUIDE } from '#lib/about/links.ts';
	import { finderEnabled } from '#lib/finder/enabled.ts';
	import type { Me, Vehicle } from '#lib/api/client.ts';
	import ThemeSwitch from '#lib/appearance/ThemeSwitch.svelte';
	import SignOut from '#lib/offline/SignOut.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { countryNow } from '#lib/prices/choice.svelte.ts';
	import { pricesEnabled } from '#lib/prices/enabled.ts';
	import { countryName } from '#lib/prices/texts.ts';
	import { install } from '#lib/pwa/install.svelte.ts';
	import { apple, keyboard, search, shortcuts } from '#lib/search/search.svelte.ts';
	import { initials } from '#lib/sharing/people.ts';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import { Avatar, Icon, LanguageSwitch, PersonName, type IconName } from '#lib/ui/index.ts';

	/**
	 * "More" on the desktop: the list of its sections, which stays in view beside the open one. On the phone the same entries are
	 * the page /more. "More" itself opens on the vehicles.
	 */
	let { me, vehicles }: { me: Me; vehicles: Vehicle[] | null } = $props();

	const guess = $derived(countryNow(activeVehicle(vehicles, me.default_vehicle_id)?.currency));
	const path = $derived(page.url.pathname);

	let list: HTMLElement;

	// The section that opened starts at its top; the browser's way back restores its own place.
	afterNavigate(({ type }) => {
		if (type === 'link') window.scrollTo(0, 0);
		showCurrent();
	});

	/** In a low window the list scrolls: the open entry is in view, without moving the page. */
	function showCurrent() {
		const entry = list.querySelector('[aria-current]')?.getBoundingClientRect();
		if (!entry) return;
		const { top, bottom } = list.getBoundingClientRect();
		if (entry.bottom > bottom) list.scrollTop += entry.bottom - bottom + 8;
		else if (entry.top < top) list.scrollTop -= top - entry.top + 8;
	}

	/** The arrow keys move between the entries; Tab goes through them as through every other link. */
	function move(event: KeyboardEvent) {
		if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
		const links = [...list.querySelectorAll<HTMLElement>('a, button')];
		const at = links.findIndex((link) => link === document.activeElement);
		const next = links[at + (event.key === 'ArrowDown' ? 1 : -1)];
		if (at === -1 || !next) return;
		event.preventDefault();
		next.focus();
	}
</script>

{#snippet entry(icon: IconName, label: string, href: string, value?: string, current = false)}
	<!-- Without a reset the focus stays here: Tab then goes on to the section that opened. -->
	<!-- eslint-disable svelte/no-navigation-without-resolve -- the caller resolves it -->
	<li>
		<a
			class="entry"
			{href}
			aria-current={current || path === href ? 'page' : undefined}
			data-sveltekit-reset="false"
		>
			<span class="slot"><Icon name={icon} size={18} /></span>
			<span class="name">{label}</span>
			{#if value}<span class="value">{value}</span>{/if}
		</a>
	</li>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{/snippet}

<div class="column" data-stays>
	<p class="page-title">{m.more_title()}</p>
	<div class="search">
		<button
			type="button"
			aria-haspopup="dialog"
			aria-keyshortcuts={shortcuts.on ? (apple ? 'Meta+K' : 'Control+K') : undefined}
			onclick={() => (search.open = true)}
		>
			<Icon name="search" size={18} weight={2.3} />
			<span>{m.search_open()}</span>
			{#if shortcuts.on && keyboard.current}
				<kbd aria-hidden="true">{apple ? '⌘' : m.keys_print_ctrl()} K</kbd>
			{/if}
		</button>
	</div>
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<nav bind:this={list} aria-label={m.more_title()} onkeydown={move}>
		<ul class="card">
			{@render entry(
				'vehicle',
				m.vehicles_title(),
				resolve('/vehicles'),
				undefined,
				path === resolve('/more')
			)}
			{#if finderEnabled(me)}
				{@render entry('fuel', m.finder_entry(), resolve('/stations'))}
			{/if}
			{#if pricesEnabled(me)}
				{@render entry(
					'pin',
					m.prices_title(),
					resolve('/prices'),
					guess ? countryName(guess.country) : undefined
				)}
			{/if}
		</ul>
		<p class="title" id="more-settings">{m.settings_title()}</p>
		<ul class="card" aria-labelledby="more-settings">
			{@render entry('user', m.more_account(), resolve('/settings'))}
			{@render entry('list', m.fields_title(), resolve('/settings/fields'))}
			{#if hasBoard(me)}
				{@render entry('chart', m.board_title(), resolve('/settings/board'))}
			{/if}
			{@render entry('upload', m.import_title(), resolve('/settings/import'))}
			{@render entry('download', m.export_section(), resolve('/settings/export'))}
		</ul>
		{#if me.is_admin}
			<p class="title" id="more-admin">{m.admin_title()}</p>
			<ul class="card" aria-labelledby="more-admin">
				{#each adminSections as { path: to, icon, title } (to)}
					{@render entry(
						icon,
						title(),
						resolve(to),
						undefined,
						to === '/admin/users' && path === resolve('/admin')
					)}
				{/each}
			</ul>
		{/if}
		<p class="title" id="more-help">{m.help_title()}</p>
		<ul id="help" class="card" aria-labelledby="more-help">
			<li>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
				<a class="entry" href={GUIDE} target="_blank" rel="noopener noreferrer">
					<span class="slot"><Icon name="help" size={18} /></span>
					<span class="name">
						{m.help_guide()}
						<span class="hint">{m.help_guide_hint()}</span>
					</span>
					<!-- Read after the visible text, so the name still contains it. -->
					<span class="visually-hidden">{m.about_opens()}</span>
					<span class="go"><Icon name="external" size={18} weight={2.4} /></span>
				</a>
			</li>
			{#if !install.installed}
				{@render entry('install', m.install_title(), resolve('/install'))}
			{/if}
			{#if keyboard.current}
				<li>
					<button
						type="button"
						class="entry"
						aria-haspopup="dialog"
						onclick={() => (search.keys = true)}
					>
						<span class="slot"><Icon name="keyboard" size={18} /></span>
						<span class="name">{m.keys_title()}</span>
					</button>
				</li>
			{/if}
			{@render entry('info', m.about_title(), resolve('/about'))}
		</ul>
	</nav>

	<!-- Always in view: on the phone they are one tap away, too. -->
	<div class="foot">
		<div class="choices">
			<ThemeSwitch userId={me.id} small />
			<LanguageSwitch segmented />
		</div>
		<div class="card who">
			<Avatar text={initials(me.display_name)} />
			<div class="signed-in">
				<span class="visually-hidden">{m.home_signed_in_as()}</span>
				<strong><PersonName displayName={me.display_name} username={me.username} /></strong>
			</div>
			<SignOut userId={me.id} small />
		</div>
	</div>
</div>

<style>
	/* As high as the window: a low one scrolls the list, not the foot. The side padding is room for the shadows. */
	.column {
		position: sticky;
		top: 0;
		display: flex;
		flex-direction: column;
		max-height: 100dvh;
		margin: -2.125rem -1rem calc(-1 * var(--space-6));
		padding: 2.125rem 0 0;
		overflow-y: auto;
	}
	.page-title {
		flex: none;
		padding-inline: 1rem;
	}
	.search {
		flex: none;
		padding: 0.125rem 1rem 0.75rem;
	}
	/* Looks like the field it opens. */
	.search button {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		width: 100%;
		min-height: var(--tap);
		padding: 0.25rem 0.625rem;
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text-secondary);
		font-size: 1rem;
		text-align: start;
		cursor: pointer;
	}
	.search span {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	nav {
		display: flex;
		flex: 0 1 auto;
		flex-direction: column;
		gap: var(--space-2);
		min-height: 9rem;
		padding: 0.125rem 1rem 0.75rem;
		overflow-y: auto;
	}
	ul {
		display: flex;
		flex: none;
		flex-direction: column;
		gap: 0.125rem;
		margin: 0;
		padding: var(--space-1);
		list-style: none;
	}
	.title {
		padding: var(--space-1) 0.625rem 0;
		font-size: var(--text-footnote);
		font-weight: 700;
		color: var(--text-secondary);
	}
	.entry {
		position: relative;
		display: flex;
		align-items: center;
		gap: 0.625rem;
		min-height: var(--tap);
		padding: 0.25rem 0.625rem 0.25rem 0.5rem;
		border-radius: var(--space-3);
		color: var(--text);
		font-size: 1rem;
		font-weight: 600;
		text-decoration: none;
	}
	button.entry {
		width: 100%;
		border: 0;
		background: transparent;
		text-align: start;
		cursor: pointer;
	}
	.entry:hover {
		background: color-mix(in srgb, var(--tint) 50%, transparent);
	}
	.entry:focus-visible {
		outline-offset: -3px;
	}
	/* The open one: the tint, and a bar for eyes that do not see the tint. */
	.entry[aria-current] {
		background: var(--tint);
		color: var(--accent-text);
		font-weight: 700;
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.slot {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 1.875rem;
		height: 1.875rem;
		border-radius: 0.5rem;
		background: var(--tint);
		color: var(--accent-text);
	}
	.entry[aria-current] .slot {
		background: var(--surface);
	}
	.name {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		line-height: 1.25;
		overflow-wrap: anywhere;
	}
	.value,
	.hint {
		font-size: var(--text-footnote);
		font-weight: 500;
		color: var(--text-secondary);
	}
	.go {
		display: flex;
		color: var(--text-secondary);
	}
	.foot {
		display: flex;
		flex: none;
		flex-direction: column;
		gap: var(--space-2);
		padding: 0 1rem var(--space-4);
	}
	/* Side by side, with the same width for every choice. Very large text puts them below each other. */
	.choices {
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--space-2);
	}
	.choices > :global(*) {
		flex: 3 0 auto;
		margin-block: 0;
	}
	.choices > :global(:last-child) {
		flex-grow: 2;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.625rem;
		padding: var(--space-2) var(--space-3);
	}
	.signed-in {
		flex: 1;
		min-width: 0;
	}
	.who > :global(button) {
		flex: none;
		width: var(--tap);
		min-height: var(--tap);
		padding: 0;
	}
</style>
