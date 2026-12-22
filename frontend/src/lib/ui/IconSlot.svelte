<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		name: IconName;
		/** On an accent surface instead of a card. */
		onHero?: boolean;
	}

	let { name, onHero = false }: Props = $props();
</script>

<!-- The icon of a vehicle on its tinted square, the same place in every list. -->
<span class={['slot', onHero && 'on-hero']}><Icon {name} /></span>

<style>
	.slot {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		/* Grows with the text, but leaves room for it on a narrow phone. */
		width: min(2.5rem, 16vw);
		aspect-ratio: 1;
		border-radius: 25%;
		background: var(--tint);
		color: var(--accent-text);
	}
	.on-hero {
		background: var(--hero-slot);
		color: var(--on-hero);
	}
	.slot :global(svg) {
		width: 60%;
		height: 60%;
	}
</style>
