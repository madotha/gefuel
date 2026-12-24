<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	interface Props {
		label: string;
		/** Small text below the label: what is inside. */
		hint?: string;
		open?: boolean;
		children: Snippet;
	}

	let { label, hint, open = $bindable(false), children }: Props = $props();
</script>

<!-- What most people skip: one quiet row until it is opened. A native <details>. -->
<details bind:open>
	<summary>
		<span class="text">
			<span class="label">{label}</span>
			{#if hint}<span class="hint">{hint}</span>{/if}
		</span>
		<span class="chevron"><Icon name="down" size={18} weight={2.4} /></span>
	</summary>
	{@render children()}
</details>

<style>
	summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		min-height: 3.25rem;
		padding: var(--space-2) var(--space-4);
		border-radius: var(--radius);
		list-style: none;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	.text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.label {
		color: var(--accent-text);
		font-weight: 600;
	}
	.hint {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.chevron {
		display: flex;
		color: var(--accent-text);
		transition: transform var(--motion-touch-time) var(--motion-touch-curve);
	}
	details[open] .chevron {
		transform: rotate(180deg);
	}
	/* The group inside brings its own margins. */
	details[open] > :global(section) {
		margin-top: var(--space-2);
	}
</style>
