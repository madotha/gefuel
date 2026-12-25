<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell } from '#lib/ui/index.ts';
	import { shownPosition } from './edit.ts';
	import { locate, problemText } from './position.ts';

	interface Props {
		/** Decimal strings of the API; both set or both empty. */
		lat: string;
		lon: string;
		/** Taken from the device, or removed. */
		onmoved: () => void;
	}

	let { lat = $bindable(), lon = $bindable(), onmoved }: Props = $props();
	const position = $derived(lat && lon ? { lat, lon } : null);

	let searching = $state(false);
	let problem = $state('');

	async function use() {
		if (searching) return;
		searching = true;
		problem = '';
		const answer = await locate();
		searching = false;
		if (typeof answer === 'string') problem = problemText(answer);
		else {
			lat = answer.lat;
			lon = answer.lon;
			onmoved();
		}
	}

	function remove() {
		lat = '';
		lon = '';
		onmoved();
		problem = '';
	}
</script>

<!-- The station's coordinates: never typed, only taken from the device on a tap, or removed. -->
<Cell>
	<div>
		<p>
			<span class="label">{m.detail_position()}</span>
			<span class="value" role="status">
				{searching
					? m.location_searching()
					: position
						? shownPosition(position)
						: m.location_none()}
			</span>
		</p>
		<div class="buttons">
			<Button variant="tinted" onclick={use} disabled={searching}>{m.location_use()}</Button>
			{#if position}
				<Button variant="plain" onclick={remove} disabled={searching}>{m.location_remove()}</Button>
			{/if}
		</div>
		{#if problem}<p class="problem" role="alert">{problem}</p>{/if}
	</div>
</Cell>

<style>
	div {
		width: 100%;
		min-width: 0;
	}
	p {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 var(--space-3);
		overflow-wrap: anywhere;
	}
	.value {
		color: var(--text-secondary);
		font-variant-numeric: tabular-nums;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-top: var(--space-2);
	}
	.problem {
		margin-top: var(--space-2);
		font-size: var(--text-footnote);
		color: var(--danger);
	}
</style>
