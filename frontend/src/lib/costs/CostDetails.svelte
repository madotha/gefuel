<script lang="ts">
	import type { Cost, Vehicle } from '#lib/api/client.ts';
	import { openPlan } from '#lib/plans/open.svelte.ts';
	import { planTitle } from '#lib/plans/plans.ts';
	import { formatDay, formatExact } from '#lib/history/stops.ts';
	import { formatDate, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { localDate } from '#lib/stops/form.ts';
	import { Cell, HeroCard, ListGroup } from '#lib/ui/index.ts';
	import { categoryIcon, categoryName } from './categories.ts';
	import { periodText, warrantyText } from './texts.ts';

	/** A cost, read like a fuel stop: the amount on the card, the rest in groups. */
	interface Props {
		cost: Cost;
		vehicle: Pick<Vehicle, 'id' | 'name' | 'currency'>;
	}

	let { cost, vehicle }: Props = $props();

	const foreign = $derived(cost.currency != null && cost.currency !== vehicle.currency);
	const period = $derived(periodText(cost));
	const warranty = $derived(warrantyText(cost));
	// The last change matters only when it was on another day than the entry.
	const day = (instant: string) => localDate(new Date(instant));
	const logged = $derived.by(() => {
		const [created, changed] = [day(cost.created_at), day(cost.updated_at)];
		return created === changed
			? m.detail_logged({ date: formatDate(created) })
			: m.detail_logged_changed({ created: formatDate(created), changed: formatDate(changed) });
	});
</script>

<HeroCard
	icon={categoryIcon(cost.category)}
	title={categoryName(cost.category)}
	meta={formatDay(cost.local_date)}
	value={cost.amount ? formatExact(cost.amount) : '–'}
	unit={cost.amount ? (cost.currency ?? '') : m.cost_no_amount()}
/>

<ListGroup>
	{#if cost.title}<Cell label={m.cost_title_plain()} value={cost.title} />{/if}
	<Cell label={m.cost_date()} value={formatDate(cost.local_date)} />
	<Cell label={m.detail_vehicle()} value={vehicle.name} />
	{#if cost.vendor}<Cell label={m.cost_vendor()} value={cost.vendor} />{/if}
	{#if cost.odometer_km}
		<Cell
			label={m.stop_odometer()}
			hint={cost.odometer_fits === false ? m.cost_odometer_apart() : undefined}
			value={`${formatNumber(cost.odometer_km)} km`}
		/>
	{/if}
	{#if warranty}<Cell label={m.cost_warranty()} value={warranty} />{/if}
	{#if period}<Cell label={m.cost_period()} value={period} />{/if}
	{#if cost.automatic}
		<Cell
			label={m.cost_automatic_label()}
			hint={m.cost_automatic_hint()}
			value={m.cost_automatic()}
		/>
	{/if}
	{#if cost.plan}
		{const plan = $derived(cost.plan)}
		<Cell
			label={m.cost_completed()}
			value={planTitle(plan)}
			popup
			onclick={(event) => openPlan(vehicle.id, plan.id, event.currentTarget)}
		/>
	{/if}
</ListGroup>

{#if foreign && cost.fx_rate && cost.amount_vehicle}
	<ListGroup header={m.detail_section_price()}>
		<Cell
			label={m.detail_rate()}
			hint={cost.fx_source === 'ecb' && cost.fx_rate_date
				? m.detail_rate_ecb({ date: formatDate(cost.fx_rate_date) })
				: m.detail_rate_manual()}
			value={m.detail_rate_value({
				from: cost.currency ?? '',
				rate: formatNumber(cost.fx_rate),
				to: vehicle.currency
			})}
		/>
		<Cell
			label={m.detail_paid_in({ currency: vehicle.currency })}
			hint={m.detail_calculated()}
			value={`${formatExact(cost.amount_vehicle)} ${vehicle.currency}`}
		/>
	</ListGroup>
{/if}

{#if cost.tags.length > 0 || cost.note}
	<ListGroup header={m.detail_section_more()}>
		{#if cost.tags.length > 0}<Cell label={m.stop_tags()} value={cost.tags.join(', ')} />{/if}
		{#if cost.note}
			<Cell label={m.stop_note()}><span class="note">{cost.note}</span></Cell>
		{/if}
	</ListGroup>
{/if}
<p>{logged}</p>

<style>
	.note {
		flex: 1 0 100%;
		min-width: 0;
		color: var(--text-secondary);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	p {
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
