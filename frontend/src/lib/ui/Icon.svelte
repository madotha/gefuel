<script lang="ts">
	import { icons, iconWeight, type IconName } from './icons.ts';

	interface Props {
		name: IconName;
		/** Size in px at the normal text size; it grows with the text. */
		size?: number;
		/** Left out: by the size. */
		weight?: number;
	}

	let { name, size = 24, weight = iconWeight(size) }: Props = $props();
	const length = $derived(`${size / 16}rem`);
</script>

<!-- Decoration only: the text next to it (or the control's label) carries the meaning. -->
<svg
	viewBox="0 0 24 24"
	width={length}
	height={length}
	fill="none"
	stroke="currentColor"
	stroke-width={weight}
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
	focusable="false"
>
	<path d={icons[name]} />
</svg>

<style>
	svg {
		flex: none;
	}
</style>
