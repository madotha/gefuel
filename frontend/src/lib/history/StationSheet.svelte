<script lang="ts">
	import type { FuelStop, StationChoice } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Nearby } from '#lib/stops/nearby.svelte.ts';
	import StationField from '#lib/stops/StationField.svelte';
	import { Button, Sheet } from '#lib/ui/index.ts';

	/** Another station for the selected stops. What it replaces is said before. */
	interface Props {
		open: boolean;
		vehicleId: string;
		stops: readonly FuelStop[];
		returnFocus?: HTMLElement | null;
		onset: (station: StationChoice) => void;
		oncancel: () => void;
	}

	let { open, vehicleId, stops, returnFocus = null, onset, oncancel }: Props = $props();

	const nearby = new Nearby(() => true);
	let name = $state('');
	let lat = $state('');
	let lon = $state('');
	let osmId = $state('');
	let error = $state<string>();
	let form = $state<HTMLFormElement>();

	const count = $derived(stops.length);
	/** The phone's place is a new name's only when all of them are from about now: the oldest says so. */
	const oldest = $derived(
		stops.reduce<string>(
			(least, { occurred_at }) =>
				least === '' || Date.parse(occurred_at) < Date.parse(least) ? occurred_at : least,
			''
		)
	);

	// Nothing of the last time, and nothing of the location, stays.
	$effect(() => {
		if (open) return;
		name = lat = lon = osmId = '';
		error = undefined;
		nearby.forget();
	});

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (name.trim() === '') {
			error = m.field_required();
			form?.querySelector('input')?.focus();
			return;
		}
		onset({ name: name.trim(), pin: lat && lon ? { lat, lon } : null, osmId });
	}
</script>

<Sheet
	{open}
	title={m.station_set_title()}
	note={m.select_count({ count: String(count) })}
	closeLabel={m.action_close()}
	onclose={oncancel}
	{returnFocus}
>
	<form bind:this={form} novalidate onsubmit={submit} oninput={() => (error = undefined)}>
		<p>
			{count === 1 ? m.station_set_text_one() : m.station_set_text({ count: String(count) })}
		</p>
		<StationField
			{vehicleId}
			bind:name
			bind:lat
			bind:lon
			bind:osmId
			{nearby}
			occurredAt={oldest.slice(0, 16)}
			{error}
		/>
		<div class="end">
			<Button type="submit" size="large">
				{count === 1 ? m.station_set_submit_one() : m.station_set_submit({ count: String(count) })}
			</Button>
			<Button variant="tinted" size="large" onclick={oncancel}>{m.action_cancel()}</Button>
		</div>
	</form>
</Sheet>

<style>
	form {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: var(--space-4);
	}
	.end {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin-top: auto;
	}
</style>
