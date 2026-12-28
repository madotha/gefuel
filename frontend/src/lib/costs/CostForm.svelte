<script lang="ts">
	import { tick, untrack, type Snippet } from 'svelte';
	import type { Vehicle, VehicleSummary } from '#lib/api/client.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { amountText, formatDecimals, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import type { StopAnswer } from '#lib/stops/answers.ts';
	import { moveOnEnter } from '#lib/stops/enter.ts';
	import type { KeptRate } from '#lib/stops/rate.ts';
	import RateField from '#lib/stops/RateField.svelte';
	import {
		Button,
		Cell,
		desktop,
		Disclosure,
		FormFooter,
		ListGroup,
		Notice,
		NumberInput,
		TextArea,
		TextField
	} from '#lib/ui/index.ts';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import { costFieldTexts } from './answers.ts';
	import { categoryName, hasWarranty, offeredKinds } from './categories.ts';
	import {
		checkCost,
		detailFields,
		hasDetails,
		inVehicleCurrency,
		type CostBody,
		type CostValues
	} from './form.ts';
	import KindChips from './KindChips.svelte';

	/**
	 * The form of a cost, for a new one and for editing: amount, kind, save is enough. Who uses it sends the body and says what the
	 * server answered.
	 */
	interface Props {
		values: CostValues;
		vehicle: Pick<Vehicle, 'currency'>;
		/** For the hint at the odometer; left out when editing. */
		summary?: VehicleSummary | null;
		/** The instant as sent or stored before, see `CostContext`. */
		exactAt?: string | null;
		saveLabel?: string;
		disabled?: boolean;
		/** Right before what is typed is checked and sent: a new entry takes the time of now. */
		onsubmitting?: () => void;
		/** Sends the checked body. Null: done; else what to show (`readCostFailure`). */
		onsend: (body: CostBody) => Promise<StopAnswer | null>;
		/** Above the fields. */
		before?: Snippet;
		/** Below the message of a refused save: what else can be done. */
		choices?: Snippet<[busy: boolean]>;
		/** Below what it was: which plan it completes. */
		extra?: Snippet;
		/** Editing: the stored rate and the date it belongs to. */
		keptRate?: (KeptRate & { day: string }) | null;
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
		extra,
		keptRate = null,
		oncancel
	}: Props = $props();

	const kinds = offeredKinds();
	const currency = $derived(values.currency.trim().toUpperCase() || vehicle.currency);
	const foreign = $derived(currency !== vehicle.currency);
	/** An ECB rate belongs to its date: with another one the server takes the rate of that. */
	const kept = $derived(keptRate?.day === values.date ? keptRate : null);
	// What is typed there stays in view when the kind changes.
	const warranty = $derived(
		hasWarranty(values.category) || values.warranty_until !== '' || values.warranty_km !== ''
	);

	let busy = $state(false);
	let message = $state('');
	/** Texts by field, and what was in the fields then: changing a field takes its error away. */
	let rejected = $state.raw<{ errors: Record<string, string>; values: CostValues }>({
		errors: {},
		values: untrack(() => $state.snapshot(values))
	});
	const errors = $derived(
		Object.fromEntries(
			Object.entries(rejected.errors).filter(([field]) => {
				const key = field as keyof CostValues;
				return values[key] === rejected.values[key];
			})
		)
	);
	let moreOpen = $state(untrack(() => hasDetails(values, vehicle.currency)));
	/** Saved without an amount only when the person was told what that means. */
	let asked = $state(false);
	const without = $derived(values.amount.trim() === '');
	const confirming = $derived(asked && without);

	let form: HTMLFormElement;
	let problems: HTMLElement;

	export const first = () => form.querySelector<HTMLElement>('input:not([type=radio])');

	/** Puts the cursor into the first field. */
	export const focus = () => first()?.focus({ preventScroll: true });

	/** Takes the message of the last attempt away. */
	export function clear() {
		message = '';
	}

	async function show(answer: Pick<StopAnswer, 'errors' | 'message'>) {
		rejected = { errors: answer.errors, values: $state.snapshot(values) };
		message = answer.message;
		if (Object.keys(answer.errors).some((field) => detailFields.includes(field))) moreOpen = true;
		await tick();
		const field = form.querySelector<HTMLElement>('[aria-invalid="true"]');
		// The kinds are several buttons: the first of them.
		if (field) (field.querySelector('input') ?? field).focus();
		else problems.scrollIntoView({ block: 'center' });
	}

	/** What the save button does. */
	export async function submit() {
		if (busy || disabled) return;
		onsubmitting?.();
		clear();
		const checked = checkCost($state.snapshot(values), {
			vehicleCurrency: vehicle.currency,
			now: new Date(),
			exactAt
		});
		if (checked.errors) {
			await show({ errors: costFieldTexts(checked.errors), message: m.error_check_fields() });
			return;
		}
		rejected = { errors: {}, values: $state.snapshot(values) };
		if (without && !confirming) {
			asked = true;
			await tick();
			form.querySelector('.warning')?.scrollIntoView({ block: 'center' });
			return;
		}
		busy = true;
		const answer = await onsend(checked.body).finally(() => (busy = false));
		if (answer) await show(answer);
	}

	const paid = $derived.by(() => {
		const typed = amountText(values.amount);
		return typed === null ? '–' : formatDecimals(typed, currencyDecimals(currency));
	});
</script>

<!-- The listener only follows the fields inside. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form
	bind:this={form}
	novalidate
	onsubmit={(event) => {
		event.preventDefault();
		void submit();
	}}
	onkeydown={(event) => moveOnEnter(event, desktop.current)}
>
	{@render before?.()}

	<ListGroup>
		<Cell>
			<NumberInput
				label={m.cost_amount()}
				unit={currency}
				decimals={currencyDecimals(currency)}
				grouped
				enterkeyhint="done"
				bind:value={values.amount}
				error={errors.amount}
			/>
		</Cell>
		<Cell>
			<KindChips
				label={m.cost_kind()}
				{kinds}
				bind:value={values.category}
				error={errors.category}
			/>
		</Cell>
	</ListGroup>
	{@render extra?.()}
	{#if confirming}<Notice tone="warning">{m.cost_without_amount()}</Notice>{/if}

	<ListGroup>
		<Cell>
			<TextField
				label={m.cost_title()}
				bind:value={values.title}
				maxlength={100}
				autocomplete="off"
				enterkeyhint="next"
				error={errors.title}
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.cost_date()}
				type="date"
				min="1886-01-01"
				bind:value={values.date}
				error={errors.date}
			/>
		</Cell>
		<Cell>
			<NumberInput
				label={m.cost_odometer()}
				unit="km"
				mode="numeric"
				decimals={3}
				enterkeyhint="done"
				bind:value={values.odometer_km}
				hint={summary?.last_odometer
					? m.stop_odometer_last({ km: formatNumber(summary.last_odometer.odometer_km) })
					: undefined}
				error={errors.odometer_km}
			/>
		</Cell>
	</ListGroup>

	<Disclosure
		label={m.stop_more()}
		hint={hasWarranty(values.category) ? m.cost_more_hint_warranty() : m.cost_more_hint()}
		bind:open={moreOpen}
	>
		<ListGroup>
			<Cell>
				<TextField
					label={m.cost_vendor()}
					bind:value={values.vendor}
					maxlength={100}
					autocomplete="off"
					enterkeyhint="done"
					error={errors.vendor}
				/>
			</Cell>
			<Cell>
				<CurrencyField
					label={m.stop_currency()}
					bind:value={values.currency}
					error={errors.currency}
				/>
			</Cell>
			{#if foreign && !without}
				<Cell>
					<RateField
						bind:values
						vehicleCurrency={vehicle.currency}
						day={values.date}
						converted={(rate) => inVehicleCurrency(values, rate, vehicle.currency)}
						{kept}
						error={errors.fx_rate}
					/>
				</Cell>
			{/if}
		</ListGroup>
		{#if warranty}
			<ListGroup header={m.cost_warranty()}>
				<Cell>
					<TextField
						label={m.cost_warranty_until()}
						type="date"
						bind:value={values.warranty_until}
						error={errors.warranty_until}
					/>
				</Cell>
				<Cell>
					<NumberInput
						label={m.cost_warranty_km()}
						unit="km"
						mode="numeric"
						decimals={3}
						enterkeyhint="done"
						bind:value={values.warranty_km}
						hint={m.cost_warranty_km_hint()}
						error={errors.warranty_km}
					/>
				</Cell>
			</ListGroup>
		{/if}
		<ListGroup header={m.cost_period()} footer={m.cost_period_hint()}>
			<Cell>
				<TextField
					label={m.cost_period_from()}
					type="date"
					bind:value={values.period_from}
					error={errors.period_from}
				/>
			</Cell>
			<Cell>
				<TextField
					label={m.cost_period_until()}
					type="date"
					bind:value={values.period_until}
					error={errors.period_until}
				/>
			</Cell>
		</ListGroup>
		<ListGroup>
			<Cell>
				<TextField
					label={m.stop_tags()}
					bind:value={values.tags}
					autocomplete="off"
					enterkeyhint="done"
					hint={m.stop_tags_hint()}
					error={errors.tags}
				/>
			</Cell>
			<Cell>
				<TextArea
					label={m.stop_note()}
					bind:value={values.note}
					maxlength={1000}
					error={errors.note}
				/>
			</Cell>
		</ListGroup>
	</Disclosure>

	<div class="problems" bind:this={problems}>
		{#if message}<Notice>{message}</Notice>{/if}
		{@render choices?.(busy)}
	</div>

	<FormFooter
		main={{
			label: values.category === '' ? m.nav_costs() : categoryName(values.category),
			value: paid,
			unit: currency
		}}
	>
		{#if oncancel}
			<Button variant="ghost" size="large" onclick={oncancel}>{m.action_cancel()}</Button>
		{/if}
		<Button type="submit" variant="light" size="large" disabled={busy || disabled}>
			{busy ? m.action_saving() : confirming ? m.action_save_anyway() : saveLabel}
		</Button>
	</FormFooter>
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
