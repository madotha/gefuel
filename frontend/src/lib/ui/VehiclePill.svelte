<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		/** The active vehicle, or what stands for it ("no vehicle"). */
		name: string;
		/** The kind of vehicle. */
		icon: IconName;
		/** What the button does, added to the name for screen readers. */
		label: string;
		onclick: (event: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
	}

	let { name, icon, label, onclick }: Props = $props();
</script>

<!-- The name starts with the visible text (WCAG 2.5.3: label in name). -->
<button type="button" aria-haspopup="dialog" aria-label="{name}: {label}" {onclick}>
	<Icon name={icon} size={20} weight={2.3} />
	<span>{name}</span>
	<Icon name="down" size={16} weight={2.8} />
</button>

<style>
	button {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		min-width: 0;
		max-width: 100%;
		min-height: var(--tap);
		padding: 0 0.875rem 0 var(--space-3);
		border: 0;
		border-radius: var(--radius-pill);
		background: var(--tint);
		color: var(--accent-text);
		font-size: 1rem;
		font-weight: 700;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	button:active {
		opacity: 0.7;
	}
	span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
