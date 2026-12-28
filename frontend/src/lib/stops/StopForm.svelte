<script lang="ts">
	import { tick, untrack, type Snippet } from 'svelte';
	import { page } from '$app/state';
	import type { FuelStop, Vehicle, VehicleSummary } from '#lib/api/client.ts';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { purchaseOf } from '#lib/offline/provisional.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, desktop, Notice } from '#lib/ui/index.ts';
	import { fieldTexts, type StopAnswer } from './answers.ts';
	import { moveOnEnter } from './enter.ts';
	import { fieldsWith, filledFields, placesOf, shownPlaces, type FieldKey } from './fields.ts';
	import { KnownStops } from './known.svelte.ts';
	import { checkStop, valuesOfStop, type StopBody, type StopValues } from './form.ts';
	import type { Nearby } from './nearby.svelte.ts';
	import type { KeptRate } from './rate.ts';
	import { typedConsumption } from './consumption.ts';
	import { gapText, typedGap } from './gap.ts';
	import StopFields from './StopFields.svelte';
	import StopFooter from './StopFooter.svelte';
	import { typedTrips } from './trips.ts';
	import { saysMissing, stopWarnings } from './warnings.ts';

	/**
	 * The form of a fuel stop, for a new one and for editing: fields, live values, warnings that are confirmed once,
	 * errors at their fields. Who uses it sends the body and says what the server answered.
	 */
	interface Props {
		values: StopValues;
		vehicle: Vehicle;
		/** For hints and warnings. When editing, leave it out: it compares with the newest stop. */
		summary?: VehicleSummary | null;
		/** The time as sent or stored before, see `StopContext`. */
		exactAt?: string | null;
		/** The save button's text; it changes by itself while saving and when a warning has to be confirmed. */
		saveLabel?: string;
		/** Nothing can be saved, e.g. a vehicle the user may only read. */
		disabled?: boolean;
		/** Right before what is typed is checked and sent: a new entry takes the time of now. */
		onsubmitting?: () => void;
		/** Sends the checked body. Null: done; else what to show (`readStopFailure`). */
		onsend: (body: StopBody) => Promise<StopAnswer | null>;
		/** Above the fields. */
		before?: Snippet;
		/** Below the message of a refused save: what else can be done; `busy` while something is sent. */
		choices?: Snippet<[busy: boolean]>;
		/** Cells below the station's name. */
		station?: Snippet;
		/** The search for stations nearby, for a new stop. */
		nearby?: Nearby;
		/** Editing: the stored stop, for its exchange rate. */
		keptRate?: KeptRate | null;
		/** The ID it is or will be saved under. */
		stopId?: string;
		/** Editing: the stop as it is stored. */
		stored?: FuelStop | null;
		/** In the sheet of the desktop: "Cancel" stands next to the save button. */
		oncancel?: () => void;
	}

	let {
		values = $bindable(),
		vehicle,
		summary = null,
		exactAt = null,
		saveLabel = m.action_save(),
		disabled = false,
		onsubmitting,
		onsend,
		before,
		choices,
		station,
		nearby,
		keptRate = null,
		stopId = '',
		stored = null,
		oncancel
	}: Props = $props();

	/** For the consumption while typing: the stops before this one, from the server. */
	const known = new KnownStops();
	const vehicleId = $derived(vehicle.id);
	const editedId = $derived(stored?.id);
	/** When a waiting stop is sent meanwhile, it is on the server and has to be loaded. */
	const waiting = $derived(
		outbox.entries
			.filter((entry) => entry.vehicle === vehicle.id && entry.id !== stopId)
			.map(({ id }) => id)
			.sort()
			.join()
	);
	$effect(() => {
		const [id, edited] = [vehicleId, editedId];
		void waiting;
		const until = untrack(() => stored?.occurred_at);
		return known.load(
			id,
			edited === undefined || until === undefined ? null : { id: edited, until }
		);
	});
	const consumption = $derived(
		typedConsumption(
			values,
			known.of(vehicle.id),
			stored?.id ?? stopId,
			exactAt,
			purchaseOf(vehicle)
		)
	);

	let busy = $state(false);
	let message = $state('');
	/** Texts by field, and what was in the fields then: changing a field takes its error away. */
	let rejected = $state.raw<{ errors: Record<string, string>; values: StopValues }>({
		errors: {},
		values: untrack(() => $state.snapshot(values))
	});
	const errors = $derived(
		Object.fromEntries(
			Object.entries(rejected.errors).filter(([field]) => {
				const key = field as keyof StopValues;
				return values[key] === rejected.values[key];
			})
		)
	);

	// Warnings belong to finished numbers, not to every key: `settled` follows when a field is left.
	let settled = $state.raw<StopValues>(untrack(() => $state.snapshot(values)));
	/** The mark "a stop before is missing" counts at once: it has a button beside the question. */
	const finished = $derived({ ...settled, missed_previous: values.missed_previous });
	const warnings = $derived(
		stopWarnings(finished, vehicle, summary, stored && valuesOfStop(stored))
	);
	const warningKey = $derived(JSON.stringify(warnings));
	/** The warnings the user was asked about. Other ones ask again. */
	let asked = $state('');
	const confirming = $derived(warnings.length > 0 && asked === warningKey);

	const trips = $derived(typedTrips(finished, known.of(vehicle.id), stored?.id ?? stopId, exactAt));
	/** Trip A knows better: the vehicle's usual numbers count only without it. Null too when the stop was marked before. */
	const gap = $derived(
		trips?.a || (stored?.missed_previous && values.missed_previous)
			? null
			: typedGap(
					finished,
					known.of(vehicle.id),
					vehicle.tank_capacity_l,
					stored?.id ?? stopId,
					exactAt
				)
	);
	/** Never two hints for the same thing. Saving still asks about all of them. */
	const shownWarnings = $derived(
		gap || trips?.a?.doubt === 'missing' ? warnings.filter((each) => !saysMissing(each)) : warnings
	);

	/** Where this user wants the fields. */
	const chosen = $derived(placesOf(page.data.me));
	/** Fields that had something in them since the form was opened: emptying one does not take it away under the finger. */
	let held = $state.raw<FieldKey[]>(
		untrack(() => filledFields($state.snapshot(values), vehicle.currency))
	);
	const needed = $derived([
		...held,
		...filledFields(values, vehicle.currency),
		...fieldsWith(errors)
	]);
	const places = $derived(shownPlaces(chosen, needed));
	// What is filled in below "more details" must not stay hidden.
	let moreOpen = $state(untrack(() => held.some((key) => places[key] === 'more')));
	$effect(() => {
		const added = needed.filter((key) => !held.includes(key));
		if (added.length === 0) return;
		untrack(() => {
			held = [...new Set([...held, ...added])];
			// Nobody types into a hidden field: it came from elsewhere, after a conflict.
			if (added.some((key) => chosen[key] === 'hidden')) moreOpen = true;
		});
	});

	let form: HTMLFormElement;
	let problems: HTMLElement;

	const settle = () => (settled = $state.snapshot(values));

	export const first = () => form.querySelector<HTMLElement>('input:not([type=radio])');

	/** Puts the cursor into the first field. */
	export const focus = () => first()?.focus({ preventScroll: true });

	/** Takes the message of the last attempt away. */
	export function clear() {
		message = '';
		settle();
	}

	/** Shows errors and a message, and leads there: to the first wrong field, else to the message. */
	export async function show(answer: Pick<StopAnswer, 'errors' | 'message'>) {
		rejected = { errors: answer.errors, values: $state.snapshot(values) };
		message = answer.message;
		if (fieldsWith(answer.errors).some((key) => places[key] === 'more')) moreOpen = true;
		await tick();
		const field = form.querySelector<HTMLElement>('[aria-invalid="true"]');
		if (field) field.focus();
		else problems.scrollIntoView({ block: 'center' });
	}

	/** What the save button does. */
	export async function submit() {
		if (busy || disabled) return;
		onsubmitting?.();
		clear();
		const checked = checkStop(settled, {
			vehicleCurrency: vehicle.currency,
			now: new Date(),
			exactAt
		});
		if (checked.errors) {
			await show({
				errors: fieldTexts(checked.errors, settled),
				message: m.error_check_fields()
			});
			return;
		}
		rejected = { errors: {}, values: settled };
		if (warnings.length > 0 && !confirming) {
			asked = warningKey;
			await tick();
			form.querySelector('.warning')?.scrollIntoView({ block: 'center' });
			return;
		}
		busy = true;
		const answer = await onsend(checked.body).finally(() => (busy = false));
		if (answer) await show(answer);
	}
</script>

<!-- The listeners only follow the fields inside. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
	bind:this={form}
	novalidate
	onsubmit={(event) => {
		event.preventDefault();
		void submit();
	}}
	onkeydown={(event) => moveOnEnter(event, desktop.current)}
	onfocusout={settle}
	onchange={settle}
>
	{@render before?.()}

	<StopFields
		bind:values
		{errors}
		warnings={shownWarnings}
		missing={gap && gapText(gap)}
		{vehicle}
		{summary}
		{places}
		{trips}
		bind:moreOpen
		{station}
		{nearby}
		{keptRate}
	/>

	<div class="problems" bind:this={problems}>
		{#if message}<Notice>{message}</Notice>{/if}
		{@render choices?.(busy)}
	</div>

	<StopFooter {values} vehicleCurrency={vehicle.currency} {consumption}>
		{#if oncancel}
			<Button variant="ghost" size="large" onclick={oncancel}>{m.action_cancel()}</Button>
		{/if}
		<Button type="submit" variant="light" size="large" disabled={busy || disabled}>
			{busy ? m.action_saving() : confirming ? m.action_save_anyway() : saveLabel}
		</Button>
	</StopFooter>
</form>

<style>
	/* In a sheet the footer stands at its lower edge, also below a short form. */
	:global(dialog) form {
		display: flex;
		flex: 1;
		flex-direction: column;
	}
	@media (max-width: 1099.98px) {
		:global(dialog) .problems {
			flex: 1;
		}
	}
	@media (min-width: 1100px) {
		:global(dialog) form :global(:is(section, .notice)) {
			margin-block: var(--space-2);
		}
	}
</style>
