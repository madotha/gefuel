<script lang="ts">
	import type { Snippet } from 'svelte';
	import { m } from '#lib/paraglide/messages.js';

	interface Props {
		/** Large title below the bar, as in iOS. */
		title: string;
		/** Name of the selected car; the real switcher arrives with the car list. */
		carName?: string;
		actions?: Snippet;
	}

	let { title, carName, actions }: Props = $props();
</script>

<header>
	<div class="bar">
		<!-- Placeholder for the car switcher: a button that will open a sheet with the cars. -->
		<!-- The name starts with the visible text (WCAG 2.5.3: label in name). -->
		<button
			type="button"
			class="switcher"
			aria-label="{carName ?? m.car_switcher_placeholder()}: {m.car_switcher_label()}"
		>
			<span>{carName ?? m.car_switcher_placeholder()}</span>
			<svg viewBox="0 0 12 8" width="12" height="8" aria-hidden="true" focusable="false">
				<path
					d="M1 1.5l5 5 5-5"
					fill="none"
					stroke="currentColor"
					stroke-width="1.8"
					stroke-linecap="round"
					stroke-linejoin="round"
				/>
			</svg>
		</button>
		{#if actions}<div class="actions">{@render actions()}</div>{/if}
	</div>
	<h1>{title}</h1>
</header>

<style>
	header {
		padding-top: var(--safe-top);
	}
	.bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		min-height: var(--bar-height);
	}
	.switcher {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 0;
		border-radius: var(--radius-pill);
		background: transparent;
		color: var(--accent);
		font-weight: 600;
		cursor: pointer;
	}
	h1 {
		font-size: var(--text-large-title);
		font-weight: 700;
		line-height: 1.15;
		letter-spacing: -0.01em;
	}
</style>
