<script lang="ts" module>
	import type { IconName } from './icons.ts';

	export interface Tab {
		label: string;
		icon: IconName;
		/** A resolved address. */
		href: string;
		/** `page`: this very page; `true`: a page below it. */
		current?: 'page' | 'true';
	}
</script>

<script lang="ts">
	import { follow, toTop } from '#lib/motion/index.ts';
	import Icon from './Icon.svelte';

	interface Props {
		/** Accessible name of the navigation. */
		label: string;
		/** Two tabs before and two after the add button. */
		tabs: [Tab, Tab, Tab, Tab];
		/** The add button; without `href` it is dimmed and does nothing (no vehicle). */
		add: { label: string; href: string | null; onclick?: () => void };
	}

	let { label, tabs, add }: Props = $props();

	/**
	 * The tab of the very page that is open leads to its top. As a navigation it would open the page anew, and the history would lose what it
	 * has loaded.
	 */
	function again(event: MouseEvent & { currentTarget: HTMLAnchorElement }) {
		const modified = event.metaKey || event.ctrlKey || event.shiftKey || event.altKey;
		if (modified || event.button !== 0 || event.currentTarget.href !== location.href) return;
		event.preventDefault();
		toTop();
	}

	let marker: HTMLElement;
	let glideTo: ReturnType<typeof follow>;
	$effect(() => {
		void tabs.map(({ current }) => current);
		glideTo ??= follow(marker);
		glideTo(marker.parentElement?.querySelector('[aria-current] .capsule') ?? null);
	});
</script>

{#snippet tab(item: Tab)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a class="tab" href={item.href} aria-current={item.current} onclick={again}>
		<span class="capsule">
			<Icon name={item.icon} weight={2.3} />
			<span class="label">{item.label}</span>
		</span>
	</a>
{/snippet}

<!-- The navigation below 1100 px; from there on it is the Sidebar. -->
<nav class="glass" aria-label={label}>
	<div class="items">
		<span class="marker" bind:this={marker}></span>
		{@render tab(tabs[0])}
		{@render tab(tabs[1])}
		{#if add.href === null}
			<!-- A disabled link: no address, still announced with its name and state. -->
			<a class="add" role="link" aria-disabled="true" aria-label={add.label}>
				<Icon name="plus" size={30} weight={2.8} />
			</a>
		{:else}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
			<a class="add give round" href={add.href} aria-label={add.label} onclick={add.onclick}>
				<Icon name="plus" size={30} weight={2.8} />
			</a>
		{/if}
		{@render tab(tabs[2])}
		{@render tab(tabs[3])}
	</div>
</nav>

<style>
	nav {
		position: fixed;
		inset: auto 0 0;
		z-index: 10;
		container-type: inline-size;
		border-top: 1px solid var(--edge-bar);
		border-radius: var(--radius-tabbar) var(--radius-tabbar) 0 0;
		box-shadow: var(--shadow-tabbar);
	}
	.items {
		position: relative;
		isolation: isolate;
		display: flex;
		align-items: flex-start;
		max-width: var(--content-max);
		margin-inline: auto;
		padding: var(--space-1) max(var(--space-1), var(--safe-right))
			max(var(--space-1), calc(var(--safe-bottom) - 0.25rem)) max(var(--space-1), var(--safe-left));
	}
	a {
		color: var(--on-glass);
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}
	.tab {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: 1 1 0;
		min-width: var(--tap);
		min-height: 49px;
		border-radius: 0.875rem;
		font-size: var(--text-tab);
		font-weight: 600;
	}
	.tab:focus-visible {
		outline-offset: -2px;
	}
	.capsule {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 2px;
		min-width: min(3.75rem, 100%);
		padding: 0.25rem 0.25rem 0.1875rem;
		border-radius: 0.875rem;
	}
	/* The tab gives under the finger like every button; its icon hops when it becomes the chosen one, while the marker arrives. */
	.capsule {
		transition: transform var(--motion-touch-time) var(--motion-touch-curve);
	}
	.tab:active .capsule {
		transform: scale(var(--motion-press-round));
		transition-duration: var(--motion-press-time);
	}
	.items:global([data-gliding]) [aria-current] .capsule :global(svg) {
		animation: hop var(--motion-hop-time) var(--motion-hop-curve);
	}
	@keyframes hop {
		30% {
			transform: translateY(1px) scale(0.84);
		}
		65% {
			transform: translateY(-3px) scale(1.16);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.tab:active .capsule {
			transform: none;
		}
	}
	[aria-current] {
		color: var(--accent-text);
		font-weight: 700;
	}
	.marker,
	.items:not(:global([data-gliding])) [aria-current] .capsule {
		background: var(--tab-active);
	}
	.marker {
		border-radius: 0.875rem;
	}
	/* Very large text on a narrow phone: the icons stay, the names are for screen readers. */
	@container (max-width: 19rem) {
		.label {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}
	}
	.add {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 64px;
		height: 64px;
		margin: -24px 6px 0;
		border: 4px solid var(--add-ring);
		border-radius: 50%;
		background: linear-gradient(180deg, var(--action-from), var(--action-to)) padding-box;
		color: var(--on-accent);
		box-shadow: var(--shadow-add);
	}
	.add :global(svg) {
		width: 30px;
		height: 30px;
	}
	.add[aria-disabled] {
		opacity: 0.45;
		box-shadow: none;
		cursor: not-allowed;
	}
</style>
