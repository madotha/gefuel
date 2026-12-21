<script lang="ts">
	import { qrPath, qrSize } from './qr.ts';

	interface Props {
		/** Rows of `0` (light) and `1` (dark) modules, as the API sends them. */
		rows: string[];
		label: string;
	}

	let { rows, label }: Props = $props();

	const size = $derived(qrSize(rows));
	const path = $derived(qrPath(rows));
</script>

<!-- Always dark on white, also in dark mode: scanners expect it. -->
<svg viewBox="0 0 {size} {size}" role="img" aria-label={label} shape-rendering="crispEdges">
	<rect width={size} height={size} fill="#ffffff" />
	<path d={path} fill="#000000" />
</svg>

<style>
	svg {
		display: block;
		width: min(100%, 15rem);
		height: auto;
		margin-inline: auto;
		border-radius: var(--space-2);
	}
</style>
