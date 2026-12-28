<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		fieldErrors,
		redirectFor,
		type Plan,
		type PlanKind,
		type Vehicle
	} from '#lib/api/client.ts';
	import { categoryName } from '#lib/costs/categories.ts';
	import { formatDate, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onlyReads } from '#lib/vehicles/access.ts';
	import { Button, Cell, ListGroup } from '#lib/ui/index.ts';
	import { uuidv7 } from '#lib/uuid.ts';
	import { planFailure } from './answers.ts';
	import {
		emptyPlan,
		isTouched,
		mergePlan,
		valuesOfPlan,
		type PlanBody,
		type PlanEditField
	} from './form.ts';
	import PlanForm from './PlanForm.svelte';
	import { canBeDone } from './plans.ts';
	import { expectedText, monthsText, repeatText } from './texts.ts';

	/** The form of a new or a stored plan: saving, and what happens when it changed or disappeared meanwhile. */
	interface Props {
		/** Null: a new one. */
		plan: Plan | null;
		kind: PlanKind;
		vehicle: Vehicle;
		onsaved: (plan: Plan) => void | Promise<void>;
		/** Deleted meanwhile, or its vehicle is no longer the user's. */
		ongone: () => void | Promise<void>;
		/** Signed out: the form is left without asking. */
		onleave: () => void;
		oncancel?: () => void;
	}

	let { plan, kind, vehicle, onsaved, ongone, onleave, oncancel }: Props = $props();

	const valuesOf = (from: Plan) => valuesOfPlan(from, vehicle.currency);
	// What the form started with: only a conflict changes it.
	let stored = $state.raw(untrack(() => plan));
	let start = untrack(() =>
		plan ? valuesOf(plan) : emptyPlan(kind, vehicle.currency, vehicle.role === 'owner')
	);
	let values = $state(untrack(() => ({ ...start })));
	/** The app names a new plan, so sending it again after a lost answer never makes a second one. */
	let id = untrack(() => plan?.id ?? uuidv7());
	let conflict = $state.raw<{ kept: PlanEditField[]; taken: PlanEditField[] } | null>(null);
	let form = $state<PlanForm>();

	const now = () => $state.snapshot(values);

	/** Whether something would be lost. */
	export const edited = (): boolean => isTouched(now(), start);

	async function save(body: PlanBody): Promise<Plan> {
		if (stored) return api.updatePlan(vehicle.id, id, { ...body, version: stored.version });
		try {
			return await api.createPlan(vehicle.id, { id, kind, ...body });
		} catch (caught) {
			const failure = failureOf(caught);
			// An earlier attempt arrived after all, and something was changed since: what stands here counts.
			if (failure.kind !== 'problem' || failure.code !== 'plan_exists') throw caught;
			const { version } = await api.plan(vehicle.id, id);
			return api.updatePlan(vehicle.id, id, { ...body, version });
		}
	}

	async function send(body: PlanBody) {
		conflict = null;
		try {
			await onsaved(await save(body));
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
			if (stored && code === 'not_found') {
				await ongone();
				return null;
			}
			if (stored && failure.kind === 'problem' && code === 'version_conflict' && failure.current) {
				const current = failure.current as Plan;
				const merged = mergePlan(valuesOf(stored), now(), valuesOf(current));
				if (merged.same) {
					await onsaved(current);
					return null;
				}
				values = merged.values;
				stored = current;
				start = valuesOf(current);
				conflict = { kept: merged.kept, taken: merged.taken };
				return { message: m.plan_conflict() };
			}
			// The next attempt makes another one.
			if (!stored && (code === 'plan_deleted' || code === 'id_taken')) id = uuidv7();
			if (onlyReads(failure)) void refreshAll();
			if (failure.kind === 'validation')
				return { errors: fieldErrors(failure), message: m.error_check_fields() };
			return { message: planFailure(failure) };
		}
	}

	function useCurrent() {
		if (stored) values = valuesOf(stored);
		conflict = null;
		form?.clear();
	}

	const day = (value: string | null | undefined) => (value ? formatDate(value) : '');
	const labels: Record<PlanEditField, () => string> = {
		category: m.plan_kind,
		title: m.cost_title_plain,
		due: m.plan_when,
		repeat: m.plan_repeat,
		lead: m.plan_lead,
		amount: m.plan_amount,
		auto_log: m.plan_enters_itself,
		provider: m.plan_provider,
		contract_number: m.plan_number,
		term: m.plan_term,
		notice: m.plan_notice,
		owner_only: m.plan_owner_only
	};
	const texts: Record<PlanEditField, (from: Plan) => string | null | undefined> = {
		category: (from) => categoryName(from.category),
		title: (from) => from.title,
		due: (from) =>
			[day(from.due_date), from.due_km && `${formatNumber(from.due_km)} km`]
				.filter(Boolean)
				.join(m.cost_or()),
		repeat: repeatText,
		lead: (from) =>
			[
				from.lead_days == null ? '' : `${from.lead_days} ${m.plan_days()}`,
				from.lead_km == null ? '' : `${formatNumber(from.lead_km)} km`
			]
				.filter(Boolean)
				.join(', '),
		amount: expectedText,
		auto_log: (from) => (from.auto_log ? m.totp_status_on() : m.totp_status_off()),
		provider: (from) => from.provider,
		contract_number: (from) => from.contract_number,
		term: (from) =>
			[
				[day(from.term_start), day(from.term_end)].filter(Boolean).join(' – '),
				from.renew_months ? `${m.plan_renews()}: ${monthsText(from.renew_months)}` : ''
			]
				.filter(Boolean)
				.join(', '),
		notice: (from) =>
			from.notice_months == null ? null : `${from.notice_months} ${m.plan_months()}`,
		owner_only: (from) => (from.owner_only ? m.totp_status_on() : m.totp_status_off())
	};
	const shown = (field: PlanEditField) =>
		(stored && texts[field](stored)) || m.vehicle_value_none();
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

<PlanForm
	bind:this={form}
	bind:values
	{kind}
	{vehicle}
	idle={stored !== null && !canBeDone(stored)}
	onsend={send}
	{oncancel}
	{choices}
/>
