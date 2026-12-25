<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, type StoredImport } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { fieldOf, type FieldKey } from '#lib/stops/fields.ts';
	import { Button, Cell, ListGroup, Notice } from '#lib/ui/index.ts';
	import { vehiclePick } from '#lib/vehicles/pick.svelte.ts';

	/** After the import: what is there now, the way back, and the fields it filled that the form hides. */
	interface Props {
		stored: StoredImport;
		hidden: FieldKey[];
		/** The mark "a stop before is missing" on a stored stop could not be set. */
		unmarked: boolean;
		/** Asks before it is undone. */
		onundo: (button: HTMLElement) => void;
	}

	let { stored, hidden, unmarked, onundo }: Props = $props();

	let fields = $state<'asked' | 'shown' | 'no'>('asked');
	let busy = $state(false);
	let message = $state('');

	const total = $derived(stored.vehicles.reduce((sum, { fuel_stops }) => sum + fuel_stops, 0));
	const parts = $derived(
		stored.vehicles
			.map(({ vehicle_name, is_new, fuel_stops }) => {
				const name = vehicle_name ?? m.import_vehicle_gone();
				return `${is_new ? m.import_vehicle_new({ name }) : name}: ${fuel_stops}`;
			})
			.join(' · ')
	);

	/** The history shows the vehicle the app is on: the one tapped here, as from the list of vehicles. */
	async function history(vehicle: string) {
		message = '';
		const problem = await vehiclePick.choose(vehicle);
		if (problem) message = problem;
		else await goto(resolve('/history'));
	}

	async function show() {
		busy = true;
		message = '';
		try {
			await api.setStopFields(Object.fromEntries(hidden.map((key) => [key, 'form'])));
			await refreshAll();
			fields = 'shown';
		} catch (caught) {
			message = failureMessage(failureOf(caught));
		} finally {
			busy = false;
		}
	}
</script>

<section class="hero">
	<h2>{total === 1 ? m.import_done_one() : m.import_done({ count: String(total) })}</h2>
	<p>{parts}</p>
	<div>
		{#each stored.vehicles as { vehicle_id, vehicle_name }, i (vehicle_id)}
			<Button
				variant={i === 0 ? 'light' : 'ghost'}
				size="large"
				disabled={vehiclePick.busy}
				onclick={() => void history(vehicle_id)}
			>
				{stored.vehicles.length === 1
					? m.import_to_history()
					: m.import_to_history_of({ vehicle: vehicle_name ?? '' })}
			</Button>
		{/each}
		<Button
			variant="ghost"
			size="large"
			aria-haspopup="dialog"
			onclick={(event) => onundo(event.currentTarget as HTMLElement)}
		>
			{m.import_undo_action()}
		</Button>
	</div>
</section>
{#if message}<Notice>{message}</Notice>{/if}
{#if unmarked}<Notice tone="warning">{m.import_unmarked()}</Notice>{/if}
{#if hidden.length > 0 && fields === 'asked'}
	<section class="card offer">
		<h2>{m.import_fields_title()}</h2>
		<p>{m.import_fields_text({ fields: hidden.map((key) => fieldOf(key).name()).join(', ') })}</p>
		<div>
			<Button variant="tinted" disabled={busy} onclick={show}>{m.import_fields_show()}</Button>
			<Button variant="plain" disabled={busy} onclick={() => (fields = 'no')}>
				{m.import_fields_not_now()}
			</Button>
		</div>
	</section>
{:else if fields === 'shown'}
	<Notice tone="info">{m.import_fields_shown()}</Notice>
{/if}
<ListGroup>
	<Cell icon="info" label={m.import_from_now()} hint={m.import_from_now_hint()} />
</ListGroup>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		margin-bottom: var(--space-3);
		padding: var(--space-5);
	}
	h2 {
		font-size: var(--text-title);
		overflow-wrap: anywhere;
	}
	.offer {
		padding: var(--space-4);
	}
	.offer h2 {
		font-size: var(--text-body);
	}
	.offer p {
		color: var(--text-secondary);
	}
	section > div {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-top: var(--space-2);
	}
	@media (min-width: 1100px) {
		.hero > div {
			max-width: 22rem;
		}
	}
</style>
