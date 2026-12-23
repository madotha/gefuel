<script lang="ts">
	import { tick, untrack, type Snippet } from 'svelte';
	import type { Vehicle, VehicleSummary } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Notice } from '#lib/ui/index.ts';
	import { fieldTexts, type StopAnswer } from './answers.ts';
	import { moveOnEnter } from './enter.ts';
	import { checkStop, emptyStop, moreFields, type StopBody, type StopValues } from './form.ts';
	import type { Nearby } from './nearby.svelte.ts';
	import type { KeptRate } from './rate.ts';
	import StopFields from './StopFields.svelte';
	import StopFooter from './StopFooter.svelte';
	import { stopWarnings } from './warnings.ts';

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
	}

	let {
		values = $bindable(),
		vehicle,
		summary = null,
		exactAt = null,
		saveLabel = m.action_save(),
		disabled = false,
		onsend,
		before,
		choices,
		station,
		nearby,
		keptRate = null
	}: Props = $props();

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
	const warnings = $derived(stopWarnings(settled, vehicle, summary));
	const warningKey = $derived(JSON.stringify(warnings));
	/** The warnings the user was asked about. Other ones ask again. */
	let asked = $state('');
	const confirming = $derived(warnings.length > 0 && asked === warningKey);

	// What is filled in below "more details" must not stay hidden.
	let moreOpen = $state(
		untrack(() => {
			const empty = emptyStop(vehicle.currency, new Date());
			return moreFields.some((field) => values[field] !== empty[field]);
		})
	);

	let form: HTMLFormElement;
	let problems: HTMLElement;

	const settle = () => (settled = $state.snapshot(values));

	/** Puts the cursor into the first field. */
	export function focus() {
		form.querySelector('input')?.focus({ preventScroll: true });
	}

	/** Takes the message of the last attempt away. */
	export function clear() {
		message = '';
		settle();
	}

	/** Shows errors and a message, and leads there: to the first wrong field, else to the message. */
	export async function show(answer: Pick<StopAnswer, 'errors' | 'message'>) {
		rejected = { errors: answer.errors, values: $state.snapshot(values) };
		message = answer.message;
		if (moreFields.some((field) => field in answer.errors)) moreOpen = true;
		await tick();
		const field = form.querySelector<HTMLElement>('[aria-invalid="true"]');
		if (field) field.focus();
		else problems.scrollIntoView({ block: 'center' });
	}

	/** What the save button does. */
	export async function submit() {
		if (busy || disabled) return;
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
	onkeydown={moveOnEnter}
	onfocusout={settle}
	onchange={settle}
>
	{@render before?.()}

	<StopFields
		bind:values
		{errors}
		{warnings}
		{vehicle}
		{summary}
		bind:moreOpen
		{station}
		{nearby}
		{keptRate}
	/>

	<div bind:this={problems}>
		{#if message}<Notice>{message}</Notice>{/if}
		{@render choices?.(busy)}
	</div>

	<StopFooter {values} vehicleCurrency={vehicle.currency}>
		<Button type="submit" variant="light" size="large" disabled={busy || disabled}>
			{busy ? m.action_saving() : confirming ? m.action_save_anyway() : saveLabel}
		</Button>
	</StopFooter>
</form>
