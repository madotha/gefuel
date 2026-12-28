<script lang="ts">
	import type { OdometerEstimate, Plan } from '#lib/api/client.ts';
	import { categoryName } from '#lib/costs/categories.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { formatDate, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, StatusPill } from '#lib/ui/index.ts';
	import { canBeDone, entersItself, isPutOff } from './plans.ts';
	import {
		dayText,
		expectedText,
		kmLeftText,
		monthsText,
		nextText,
		repeatText,
		whenPill
	} from './texts.ts';

	/** Inside its sheet: a plan with what can be done with it. The most likely action comes first. */
	interface Props {
		plan: Plan;
		odometer: OdometerEstimate | null;
		writable: boolean;
		/** The vehicle is in the archive: its plans rest, and nobody is reminded. */
		archived: boolean;
		/** Costs are on for the instance: else nothing can be completed. */
		enabled: boolean;
		busy: boolean;
		message: string;
		/** Done, with a cost: the form for it opens. */
		onpaid: () => void;
		/** Done without one. */
		ondone: () => void;
		onlater: () => void;
		/** Remind again. */
		onagain: () => void;
		onedit: () => void;
		ondelete: () => void;
	}

	let {
		plan,
		odometer,
		writable,
		archived,
		enabled,
		busy,
		message,
		onpaid,
		ondone,
		onlater,
		onagain,
		onedit,
		ondelete
	}: Props = $props();

	const today = localDate();
	const contract = $derived(plan.kind === 'contract');
	const pill = $derived(whenPill(plan, odometer, today));
	const repeat = $derived(repeatText(plan));
	const doable = $derived(writable && enabled && canBeDone(plan) && !entersItself(plan));
	const next = $derived(doable ? nextText(plan.next_if_done_today, today) : '');
	const putOff = $derived(isPutOff(plan, today));
	const ended = $derived(plan.state === 'ended');
	const expected = $derived(expectedText(plan));
</script>

{#if pill || ended}
	<div class="state">
		<StatusPill kind={pill?.kind ?? 'partial'}>
			{pill?.text ?? (contract ? m.plan_ended() : m.plan_done())}
		</StatusPill>
	</div>
{/if}

<ListGroup>
	{#if plan.title}<Cell label={m.plan_kind()} value={categoryName(plan.category)} />{/if}
	{#if contract}
		{#if plan.provider}<Cell label={m.plan_provider()} value={plan.provider} />{/if}
		{#if plan.contract_number}<Cell label={m.plan_number()} value={plan.contract_number} />{/if}
		{#if plan.notice_deadline}
			<Cell label={m.plan_deadline()} value={formatDate(plan.notice_deadline)} />
		{/if}
		{#if plan.term_end}
			<Cell
				label={m.plan_term_end()}
				hint={plan.renew_months
					? m.plan_renews_by({ every: monthsText(plan.renew_months) })
					: undefined}
				value={formatDate(plan.term_end)}
			/>
		{/if}
		{#if plan.due_date}<Cell label={m.plan_payment_next()} value={formatDate(plan.due_date)} />{/if}
	{:else}
		{#if plan.due_date}<Cell label={m.plan_due_label()} value={formatDate(plan.due_date)} />{/if}
		{#if plan.due_km}
			<Cell
				label={plan.due_date ? m.plan_or_at() : m.plan_due_label()}
				hint={[
					kmLeftText(plan.due_km, odometer),
					plan.estimated_due_date && m.plan_about({ when: formatDate(plan.estimated_due_date) })
				]
					.filter(Boolean)
					.join(' · ') || undefined}
				value={`${formatNumber(plan.due_km)} km`}
			/>
		{/if}
	{/if}
	{#if repeat}<Cell label={m.plan_repeat()} value={repeat} />{/if}
	{#if expected}
		<Cell
			label={m.plan_amount()}
			hint={plan.auto_log ? m.plan_enters_itself() : undefined}
			value={expected}
		/>
	{/if}
	{#if plan.last_done_date}
		<Cell label={m.plan_last_done()} value={formatDate(plan.last_done_date)} />
	{/if}
	{#if plan.owner_only}<Cell label={m.plan_owner_only()} hint={m.plan_owner_only_note()} />{/if}
</ListGroup>

{#if putOff && plan.snoozed_until && !archived}
	<div class="line">
		<p>{m.plan_put_off({ date: dayText(plan.snoozed_until, today) })}</p>
		<Button variant="plain" disabled={busy} onclick={onagain}>{m.plan_remind_again()}</Button>
	</div>
{/if}
{#if message}<Notice>{message}</Notice>{/if}

<div class="actions">
	{#if doable}
		<Button size="large" disabled={busy} onclick={onpaid}>{m.plan_done_paid()}</Button>
		<Button variant="outline" size="large" disabled={busy} onclick={ondone}>
			{m.plan_done_free()}
		</Button>
		{#if next}<p>{m.plan_next_hint({ next })}</p>{/if}
	{:else if entersItself(plan) && plan.due_date && !ended && !archived}
		<p>{m.plan_enters_on({ date: formatDate(plan.due_date) })}</p>
	{/if}
	{#if !ended && !archived}
		<Button variant="tinted" size="large" disabled={busy} onclick={onlater}>
			{m.plan_later()}
		</Button>
	{/if}
	{#if writable}
		<div class="pair">
			<Button variant="tinted" size="large" disabled={busy} onclick={onedit}>
				{m.detail_edit()}
			</Button>
			<Button variant="danger" size="large" disabled={busy} onclick={ondelete}>
				{m.detail_delete()}
			</Button>
		</div>
	{:else}
		<p>{archived ? m.detail_archived() : m.detail_read_only()}</p>
	{/if}
</div>

<style>
	.state {
		display: flex;
	}
	.state + :global(section) {
		margin-block: 0;
	}
	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	p {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.actions {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	.pair {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 8rem), 1fr));
		gap: var(--space-3);
	}
</style>
