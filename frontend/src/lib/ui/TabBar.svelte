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
	import Icon from './Icon.svelte';
	import Logo from './Logo.svelte';

	interface Props {
		/** Accessible name of the navigation. */
		label: string;
		appName: string;
		/** Two tabs before and two after the add button. */
		tabs: [Tab, Tab, Tab, Tab];
		/** The add button; without `href` it is dimmed and does nothing (no vehicle). */
		add: { label: string; href: string | null; onclick?: () => void };
	}

	let { label, appName, tabs, add }: Props = $props();
</script>

{#snippet tab(item: Tab)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a class="tab" href={item.href} aria-current={item.current}>
		<span class="capsule">
			<Icon name={item.icon} weight={2.3} />
			<span class="label">{item.label}</span>
		</span>
	</a>
{/snippet}

<!-- One navigation: a bar at the bottom of the phone, a column at the side from 1100 px. -->
<nav class="glass" aria-label={label}>
	<div class="items">
		<div class="brand"><Logo size={32} /><span>{appName}</span></div>
		{@render tab(tabs[0])}
		{@render tab(tabs[1])}
		{#if add.href === null}
			<!-- A disabled link: no address, still announced with its name and state. -->
			<a class="add" role="link" aria-disabled="true" aria-label={add.label}>
				<Icon name="plus" size={30} weight={2.8} />
				<span class="add-label" aria-hidden="true">{add.label}</span>
			</a>
		{:else}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
			<a class="add" href={add.href} aria-label={add.label} onclick={add.onclick}>
				<Icon name="plus" size={30} weight={2.8} />
				<span class="add-label" aria-hidden="true">{add.label}</span>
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
		display: flex;
		align-items: flex-start;
		max-width: var(--content-max);
		margin-inline: auto;
		padding: var(--space-1) max(var(--space-1), var(--safe-right))
			max(var(--space-1), calc(var(--safe-bottom) - 0.25rem)) max(var(--space-1), var(--safe-left));
	}
	.brand {
		display: none;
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
	[aria-current] {
		color: var(--accent-text);
		font-weight: 700;
	}
	[aria-current] .capsule {
		background: var(--tab-active);
	}
	/* Very large text on a narrow phone: the icons stay, the names are for screen readers. */
	@media (max-width: 1099.98px) {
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
	.add:active:not([aria-disabled]) {
		transform: scale(0.96);
	}
	.add[aria-disabled] {
		opacity: 0.45;
		box-shadow: none;
		cursor: not-allowed;
	}
	.add-label {
		display: none;
	}

	/* Side navigation: plain on purpose; the detailed desktop design comes later. */
	@media (min-width: 1100px) {
		nav {
			inset: 0 auto 0 0;
			width: var(--nav-width);
			border-top: 0;
			border-inline-end: 1px solid var(--separator);
			border-radius: 0;
			box-shadow: none;
		}
		.items {
			flex-direction: column;
			align-items: stretch;
			gap: var(--space-1);
			height: 100%;
			padding: var(--space-4) var(--space-3);
			overflow-y: auto;
		}
		.brand {
			display: flex;
			align-items: center;
			gap: var(--space-2);
			padding: 0 var(--space-2) var(--space-4);
			color: var(--accent-text);
			font-size: var(--text-title);
			font-weight: 800;
		}
		.brand span {
			color: var(--text);
		}
		.tab {
			flex: none;
			justify-content: stretch;
			min-height: var(--tap);
			font-size: var(--text-body);
		}
		.capsule {
			flex-direction: row;
			flex: 1;
			gap: var(--space-3);
			min-height: var(--tap);
			padding: 0 var(--space-3);
		}
		.add {
			gap: var(--space-2);
			width: auto;
			height: auto;
			min-height: 3rem;
			margin: var(--space-2) 0;
			padding: var(--space-2) var(--space-3);
			border: 0;
			border-radius: var(--radius-button);
			background: linear-gradient(180deg, var(--button-from), var(--action-to));
			box-shadow: var(--shadow-button);
			font-weight: 700;
		}
		.add :global(svg) {
			width: 20px;
			height: 20px;
		}
		.add-label {
			display: inline;
		}
	}
</style>
