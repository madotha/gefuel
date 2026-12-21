<script lang="ts">
	interface Props {
		/** Size in px at the normal text size. */
		size?: number;
	}

	let { size = 56 }: Props = $props();
	const length = $derived(`${size / 16}rem`);
</script>

<!-- The logo (docs/icon-small.svg): the pump in the text colour, the heart in coral. -->
<svg viewBox="0 0 64 64" width={length} height={length} aria-hidden="true" focusable="false">
	<path
		fill="currentColor"
		fill-rule="evenodd"
		d="M16 5H34A5 5 0 0 1 39 10V52H11V10A5 5 0 0 1 16 5Z M18 11H32A2 2 0 0 1 34 13V33A2 2 0 0 1 32 35H18A2 2 0 0 1 16 33V13A2 2 0 0 1 18 11Z M7 52H43V59H7Z"
	/>
	<path
		class="heart"
		d="M25 29 C19 24.8 17.5 21.8 17.5 19.55 C17.5 17.15 19.3 15.5 21.55 15.5 C23.2 15.5 24.4 16.55 25 17.9 C25.6 16.55 26.8 15.5 28.45 15.5 C30.7 15.5 32.5 17.15 32.5 19.55 C32.5 21.8 31 24.8 25 29 Z"
	/>
	<path
		fill="none"
		stroke="currentColor"
		stroke-width="6"
		stroke-linecap="round"
		stroke-linejoin="round"
		d="M39 22H47V45A4 4 0 0 0 55 45V16"
	/>
</svg>

<style>
	svg {
		display: block;
		flex: none;
	}
	.heart {
		fill: var(--brand-heart);
	}
</style>
