<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type Cost, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { formatDate, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onlyReads } from '#lib/vehicles/access.ts';
	import type { StopAnswer } from '#lib/stops/answers.ts';
	import type { KeptRate } from '#lib/stops/rate.ts';
	import { Button, Cell, ListGroup } from '#lib/ui/index.ts';
	import { amountOf, readCostFailure } from './answers.ts';
	import { categoryName } from './categories.ts';
	import CostForm from './CostForm.svelte';
	import {
		costEditBody,
		isTouched,
		mergeCost,
		valuesOfCost,
		type CostBody,
		type CostEditField
	} from './form.ts';
	import { periodText, warrantyText } from './texts.ts';

	/** The form of a stored cost: saving, and what happens when it changed or disappeared meanwhile. */
	interface Props {
		cost: Cost;
		vehicle: Vehicle;
		onsaved: (cost: Cost) => void | Promise<void>;
		/** The cost changed elsewhere: the page behind the form shows old values. */
		onstale: (current: Cost) => void;
		/** The cost was deleted meanwhile, or its vehicle is no longer the user's. */
		ongone: () => void | Promise<void>;
		/** Signed out: the page is left without asking. */
		onleave: () => void;
		oncancel?: () => void;
	}

	let { cost, vehicle, onsaved, onstale, ongone, onleave, oncancel }: Props = $props();

	const valuesOf = (from: Cost) => valuesOfCost(from, vehicle.currency);
	// What the form started with. It stays when the page loads the cost again: only a conflict changes it.
	let stored = $state.raw(untrack(() => cost));
	let values = $state(untrack(() => valuesOf(cost)));
	let conflict = $state.raw<{ kept: CostEditField[]; taken: CostEditField[] } | null>(null);
	let form = $state<CostForm>();

	const now = () => $state.snapshot(values);

	/** Whether something would be lost. */
	export const edited = (): boolean => isTouched(now(), valuesOf(stored));

	/** Puts the cursor into the first field. */
	export const focus = () => form?.focus();

	const only = (message: string): StopAnswer => ({ errors: {}, message, problem: null });

	const keptRate = $derived(
		stored.currency && stored.fx_rate && stored.fx_source
			? ({
					currency: stored.currency,
					fx_rate: stored.fx_rate,
					fx_source: stored.fx_source,
					fx_rate_date: stored.fx_rate_date,
					day: stored.local_date
				} satisfies KeptRate & { day: string })
			: null
	);

	async function send(body: CostBody): Promise<StopAnswer | null> {
		conflict = null;
		try {
			const edit = costEditBody(body, now(), stored, vehicle.currency);
			await onsaved(await api.updateCost(vehicle.id, stored.id, edit));
			return null;
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				onleave();
				await goto(resolve(target), { invalidateAll: true });
				return null;
			}
			const code = failure.kind === 'problem' ? failure.code : '';
			if (code === 'not_found') {
				await ongone();
				return null;
			}
			if (failure.kind === 'problem' && code === 'version_conflict' && failure.current) {
				const current = failure.current as Cost;
				const merged = mergeCost(valuesOf(stored), now(), valuesOf(current));
				if (merged.same) {
					await onsaved(current);
					return null;
				}
				values = merged.values;
				stored = current;
				conflict = { kept: merged.kept, taken: merged.taken };
				onstale(current);
				return only(m.cost_conflict());
			}
			if (onlyReads(failure)) {
				// May only read now. The form stays, with what is typed.
				void refreshAll();
				return only(code === 'forbidden' ? m.cost_edit_no_access() : failureMessage(failure));
			}
			if (failure.kind === 'validation' || code === 'odometer_out_of_order')
				return readCostFailure(failure);
			// There is no draft of an edit.
			return only(failure.kind === 'network' ? m.detail_not_sent() : failureMessage(failure));
		}
	}

	function useCurrent() {
		values = valuesOf(stored);
		conflict = null;
		form?.clear();
	}

	const labels: Record<CostEditField, () => string> = {
		amount: m.cost_amount,
		category: m.cost_kind,
		title: m.cost_title_plain,
		date: m.cost_date,
		odometer: m.stop_odometer,
		vendor: m.cost_vendor,
		currency: m.stop_currency,
		period: m.cost_period,
		warranty: m.cost_warranty,
		tags: m.stop_tags,
		note: m.stop_note
	};
	const texts: Record<CostEditField, (from: Cost) => string | null | undefined> = {
		amount: amountOf,
		category: (from) => categoryName(from.category),
		title: (from) => from.title,
		date: (from) => formatDate(from.local_date),
		odometer: (from) => from.odometer_km && `${formatNumber(from.odometer_km)} km`,
		vendor: (from) => from.vendor,
		currency: (from) =>
			from.fx_source === 'manual' && from.fx_rate
				? `${from.currency} (${formatNumber(from.fx_rate)})`
				: from.currency,
		period: periodText,
		warranty: warrantyText,
		tags: (from) => from.tags.join(', '),
		note: (from) => from.note
	};
	const shown = (field: CostEditField) => texts[field](stored) || m.vehicle_value_none();
</script>

{#snippet choices(busy: boolean)}
	{#if conflict}
		{#if conflict.kept.length + conflict.taken.length > 0}
			<ListGroup header={m.vehicle_conflict_title()}>
				{#each conflict.kept as field (field)}
					<Cell label={labels[field]()} hint={m.vehicle_conflict_kept({ value: shown(field) })} />
				{/each}
				{#each conflict.taken as field (field)}
					<Cell label={labels[field]()} hint={m.vehicle_conflict_taken({ value: shown(field) })} />
				{/each}
			</ListGroup>
		{/if}
		<Button variant="outline" onclick={useCurrent} disabled={busy}>
			{m.vehicle_conflict_use()}
		</Button>
	{/if}
{/snippet}

<CostForm
	bind:this={form}
	bind:values
	{vehicle}
	exactAt={stored.occurred_at}
	onsend={send}
	{choices}
	{keptRate}
	{oncancel}
/>
