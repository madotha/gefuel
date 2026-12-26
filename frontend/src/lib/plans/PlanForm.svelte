<script lang="ts">
	import { tick, untrack, type Snippet } from 'svelte';
	import type { PlanKind, Vehicle } from '#lib/api/client.ts';
	import { categoryKeys, categoryName } from '#lib/costs/categories.ts';
	import KindChips from '#lib/costs/KindChips.svelte';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDate } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { moveOnEnter } from '#lib/stops/enter.ts';
	import {
		Button,
		Cell,
		desktop,
		Disclosure,
		FormFooter,
		ListGroup,
		Notice,
		NumberInput,
		SegmentedControl,
		SwitchRow,
		TextField
	} from '#lib/ui/index.ts';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import { planFieldTexts } from './answers.ts';
	import {
		canEnterItself,
		checkPlan,
		contractKinds,
		detailFields,
		emptyPlan,
		hasDetails,
		repeatFrom,
		type PlanBody,
		type PlanField,
		type PlanValues
	} from './form.ts';
	import { deadlineOf } from './plans.ts';

	/**
	 * The form of a plan: a date that comes due, or a contract. Few fields first; one that needs another appears with it. Who uses it sends the
	 * body and says what the server answered.
	 */
	interface Props {
		kind: PlanKind;
		values: PlanValues;
		vehicle: Pick<Vehicle, 'currency' | 'role'>;
		/** Nothing was due before the edit. */
		idle?: boolean;
		/** Null: done; else what to show. */
		onsend: (body: PlanBody) => Promise<Refused | null>;
		oncancel?: () => void;
		/** Above the fields. */
		before?: Snippet;
		/** Below the message of a refused save. */
		choices?: Snippet<[busy: boolean]>;
	}
	interface Refused {
		/** Codes by field. */
		errors?: Record<string, string>;
		message: string;
	}

	let {
		kind,
		values = $bindable(),
		vehicle,
		idle = false,
		onsend,
		oncancel,
		before,
		choices
	}: Props = $props();

	const contract = $derived(kind === 'contract');
	const owner = $derived(vehicle.role === 'owner');
	const kinds = untrack(() =>
		kind === 'task'
			? categoryKeys
			: [
					...contractKinds,
					...categoryKeys.filter((key) => key === values.category && !contractKinds.includes(key))
				]
	);
	const currency = $derived(values.currency.trim().toUpperCase() || vehicle.currency);

	let busy = $state(false);
	let message = $state('');
	/** Texts by field, and what was in the fields then: changing a field takes its error away. */
	let rejected = $state.raw<{ errors: Record<string, string>; values: PlanValues }>({
		errors: {},
		values: untrack(() => $state.snapshot(values))
	});
	const errors = $derived(
		Object.fromEntries(
			Object.entries(rejected.errors).filter(([field]) => {
				const key = field as PlanField;
				// Either of the two dates settles that one is missing.
				if (key === 'due_date' && values.due_km !== rejected.values.due_km) return false;
				return values[key] === rejected.values[key];
			})
		)
	);
	let moreOpen = $state(
		untrack(() =>
			hasDetails(kind, values, {
				...emptyPlan(kind, vehicle.currency, vehicle.role === 'owner'),
				repeat_from: values.category === '' ? '' : repeatFrom({ ...values, repeat_from: '' })
			})
		)
	);

	let form: HTMLFormElement;
	let problems: HTMLElement;

	/** Takes the message of the last attempt away. */
	export function clear() {
		message = '';
	}

	async function show(codes: Record<string, string>, text: string) {
		rejected = { errors: planFieldTexts(codes), values: $state.snapshot(values) };
		message = text;
		if (Object.keys(codes).some((field) => detailFields[kind].includes(field as PlanField)))
			moreOpen = true;
		await tick();
		const field = form.querySelector<HTMLElement>('[aria-invalid="true"]');
		// The kinds are several buttons: the first of them.
		if (field) (field.querySelector('input') ?? field).focus();
		else problems.scrollIntoView({ block: 'center' });
	}

	async function submit() {
		if (busy) return;
		clear();
		const checked = checkPlan($state.snapshot(values), { kind, idle });
		if (checked.errors) {
			await show(checked.errors, m.error_check_fields());
			return;
		}
		rejected = { errors: {}, values: $state.snapshot(values) };
		busy = true;
		const answer = await onsend(checked.body).finally(() => (busy = false));
		if (answer) await show(answer.errors ?? {}, answer.message);
	}

	const deadline = $derived(
		values.term_end === ''
			? null
			: deadlineOf(values.term_end, Number.parseInt(values.notice_months, 10) || 0)
	);
	/** What matters most of what was typed. */
	const main = $derived.by(() => {
		if (contract && deadline) return { label: m.plan_deadline(), value: formatDate(deadline) };
		const label = values.category === '' ? m.plan_due_label() : categoryName(values.category);
		if (values.due_date) return { label, value: formatDate(values.due_date) };
		return values.due_km.trim() === ''
			? { label, value: '–' }
			: { label, value: values.due_km.trim(), unit: 'km' };
	});
</script>

{#snippet amountCell()}
	<Cell>
		<NumberInput
			label={m.plan_amount()}
			unit={currency}
			decimals={currencyDecimals(currency)}
			grouped
			enterkeyhint="done"
			bind:value={values.amount}
			error={errors.amount}
		/>
	</Cell>
{/snippet}

{#snippet repeatMonths()}
	{#if values.due_date !== ''}
		<Cell>
			<NumberInput
				label={m.plan_repeat_every()}
				unit={m.plan_months()}
				mode="numeric"
				decimals={0}
				enterkeyhint="done"
				bind:value={values.repeat_months}
				hint={m.plan_repeat_hint()}
				error={errors.repeat_months}
			/>
		</Cell>
	{/if}
{/snippet}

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
			<KindChips
				label={contract ? m.plan_kind_contract() : m.plan_kind_task()}
				{kinds}
				bind:value={values.category}
				error={errors.category}
			/>
		</Cell>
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
		{#if contract}
			<Cell>
				<TextField
					label={m.plan_provider()}
					bind:value={values.provider}
					maxlength={100}
					autocomplete="off"
					enterkeyhint="next"
					error={errors.provider}
				/>
			</Cell>
		{/if}
	</ListGroup>

	{#if contract}
		<ListGroup header={m.plan_term()} footer={m.plan_term_hint()}>
			<Cell>
				<TextField
					label={m.plan_term_end()}
					type="date"
					bind:value={values.term_end}
					error={errors.term_end}
				/>
			</Cell>
			{#if values.term_end !== ''}
				<Cell>
					<NumberInput
						label={m.plan_notice()}
						unit={m.plan_months()}
						mode="numeric"
						decimals={0}
						enterkeyhint="done"
						bind:value={values.notice_months}
						error={errors.notice_months}
					/>
				</Cell>
				<Cell>
					<NumberInput
						label={m.plan_renews()}
						unit={m.plan_months()}
						mode="numeric"
						decimals={0}
						enterkeyhint="done"
						bind:value={values.renew_months}
						hint={m.plan_renews_hint()}
						error={errors.renew_months}
					/>
				</Cell>
			{/if}
		</ListGroup>
		<ListGroup header={m.plan_payment()}>
			{@render amountCell()}
			<Cell>
				<TextField
					label={m.plan_payment_next()}
					type="date"
					bind:value={values.due_date}
					error={errors.due_date}
				/>
			</Cell>
			{@render repeatMonths()}
		</ListGroup>
	{:else}
		<ListGroup header={m.plan_when()} footer={m.plan_when_hint()}>
			<Cell>
				<TextField
					label={m.plan_due_date()}
					type="date"
					bind:value={values.due_date}
					error={errors.due_date}
				/>
			</Cell>
			{@render repeatMonths()}
			<Cell>
				<NumberInput
					label={m.plan_due_km()}
					unit="km"
					mode="numeric"
					decimals={3}
					enterkeyhint="done"
					bind:value={values.due_km}
					error={errors.due_km}
				/>
			</Cell>
			{#if values.due_km.trim() !== ''}
				<Cell>
					<NumberInput
						label={m.plan_repeat_every()}
						unit="km"
						mode="numeric"
						decimals={3}
						enterkeyhint="done"
						bind:value={values.repeat_km}
						hint={m.plan_repeat_hint()}
						error={errors.repeat_km}
					/>
				</Cell>
			{/if}
		</ListGroup>
	{/if}

	<Disclosure
		label={m.stop_more()}
		hint={contract ? m.plan_more_hint_contract() : m.plan_more_hint()}
		bind:open={moreOpen}
	>
		{#if contract}
			<ListGroup>
				<Cell>
					<TextField
						label={m.plan_number()}
						bind:value={values.contract_number}
						maxlength={100}
						autocomplete="off"
						enterkeyhint="done"
						error={errors.contract_number}
					/>
				</Cell>
				<Cell>
					<TextField
						label={m.plan_term_start()}
						type="date"
						bind:value={values.term_start}
						error={errors.term_start}
					/>
				</Cell>
			</ListGroup>
		{/if}
		<ListGroup>
			{#if !contract}{@render amountCell()}{/if}
			<Cell>
				<CurrencyField
					label={m.stop_currency()}
					bind:value={values.currency}
					error={errors.currency}
				/>
			</Cell>
			{#if canEnterItself(values)}
				<Cell>
					<SwitchRow
						label={m.plan_enters_itself()}
						hint={m.plan_enters_itself_hint()}
						bind:checked={values.auto_log}
					/>
				</Cell>
			{/if}
		</ListGroup>
		{#if !contract && !(values.auto_log && canEnterItself(values)) && (values.repeat_months.trim() !== '' || values.repeat_km.trim() !== '')}
			<ListGroup footer={m.plan_from_hint()}>
				<Cell>
					<SegmentedControl
						label={m.plan_from()}
						options={[
							{ value: 'done', label: m.plan_from_done() },
							{ value: 'schedule', label: m.plan_from_schedule() }
						]}
						bind:value={
							() => repeatFrom(values),
							(next) => (values.repeat_from = next === 'done' ? 'done' : 'schedule')
						}
					/>
				</Cell>
			</ListGroup>
		{/if}
		<ListGroup
			header={m.plan_lead()}
			footer={contract ? m.plan_lead_hint_contract() : m.plan_lead_hint()}
		>
			<Cell>
				<NumberInput
					label={contract ? m.plan_lead_notice() : m.plan_lead_date()}
					unit={m.plan_days()}
					mode="numeric"
					decimals={0}
					enterkeyhint="done"
					bind:value={values.lead_days}
					error={errors.lead_days}
				/>
			</Cell>
			{#if !contract && values.due_km.trim() !== ''}
				<Cell>
					<NumberInput
						label={m.plan_lead_km()}
						unit="km"
						mode="numeric"
						decimals={3}
						enterkeyhint="done"
						bind:value={values.lead_km}
						error={errors.lead_km}
					/>
				</Cell>
			{/if}
		</ListGroup>
		{#if owner}
			<ListGroup>
				<Cell>
					<SwitchRow
						label={m.plan_owner_only()}
						hint={m.plan_owner_only_hint()}
						bind:checked={values.owner_only}
					/>
				</Cell>
			</ListGroup>
		{/if}
	</Disclosure>

	<div class="problems" bind:this={problems}>
		{#if message}<Notice>{message}</Notice>{/if}
		{@render choices?.(busy)}
	</div>

	<FormFooter {main}>
		{#if oncancel}
			<Button variant="ghost" size="large" onclick={oncancel}>{m.action_cancel()}</Button>
		{/if}
		<Button type="submit" variant="light" size="large" disabled={busy}>
			{busy ? m.action_saving() : m.action_save()}
		</Button>
	</FormFooter>
</form>

<style>
	/* In a sheet the footer stands at its lower edge, also below a short form. */
	form {
		display: flex;
		flex: 1;
		flex-direction: column;
	}
	.problems {
		flex: 1;
	}
	@media (min-width: 1100px) {
		form :global(:is(section, .notice)) {
			margin-block: var(--space-2);
		}
	}
</style>
