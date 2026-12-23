<script lang="ts">
	import { untrack, type ComponentProps } from 'svelte';
	import { afterNavigate, goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { redirectFor, type FuelStop } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { stopHistory } from '#lib/history/history.svelte.ts';
	import {
		byMonth,
		formatDay,
		formatExact,
		formatLitres,
		formatMonth,
		stopCount,
		stopStatus
	} from '#lib/history/stops.ts';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { mergeStops, waitingStops } from '#lib/offline/provisional.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { activeVehicle, canLog } from '#lib/vehicles/vehicles.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, EmptyState, Icon, MonthHeader, Notice, StopRow, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
	const vehicleId = $derived(vehicle?.id);
	const account = $derived(data.me?.id);
	// Rows of the vehicle shown before are never under the name of this one.
	const stops = $derived(stopHistory.vehicle === vehicleId ? stopHistory.stops : null);
	const waiting = $derived(
		waitingStops(
			outbox.entries.filter((entry) => entry.vehicle === vehicleId),
			stops && { stops, more: stopHistory.next !== null }
		)
	);
	/** The stops that wait on this device stand among the others, where they belong in time. */
	const rowsOf = $derived(
		stops === null && waiting.length === 0 ? null : mergeStops(stops ?? [], waiting)
	);
	const months = $derived(byMonth(rowsOf ?? [], stopHistory.months));

	function statusOf(stop: FuelStop): ComponentProps<typeof StopRow>['status'] {
		const entry = waiting.find((other) => other.stop === stop)?.entry;
		if (!entry) return stopStatus(stop);
		return entry.state === 'refused'
			? { kind: 'attention', text: m.waiting_attention() }
			: { kind: 'pending', text: m.waiting_status() };
	}

	$effect(() => {
		const [user, id] = [account, vehicleId];
		if (user !== undefined && id !== undefined) untrack(() => void stopHistory.open(user, id));
	});

	// Coming back finds the list as it was left; opened anew it starts with one page.
	afterNavigate(({ type }) => {
		if (type !== 'popstate') stopHistory.shorten();
	});

	$effect(() => {
		const target = stopHistory.failure && redirectFor(stopHistory.failure);
		if (target) void goto(resolve(target), { invalidateAll: true });
		// Deleted, or no longer shared: ask which vehicles there are now.
		const failure = stopHistory.failure;
		if (failure?.kind === 'problem' && failure.status === 404) void refreshAll();
	});

	/** Loads the next page shortly before its place scrolls into view. After a failure only the button does. */
	function whenNear(element: HTMLElement) {
		if (stopHistory.loading || stopHistory.failure) return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) void stopHistory.more();
			},
			{ rootMargin: '0px 0px 600px' }
		);
		observer.observe(element);
		return () => observer.disconnect();
	}
</script>

{#snippet stale()}
	{#if stopHistory.failure}
		<Notice tone={data.offline ? 'info' : 'error'}>
			{m.history_stale({ reason: failureMessage(stopHistory.failure) })}
		</Notice>
		<div class="actions">
			<Button variant="tinted" onclick={() => stopHistory.refresh()}>{m.action_retry()}</Button>
		</div>
	{/if}
{/snippet}

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void stopHistory.refresh();
	}}
/>

{#if data.me}
	<main class="page">
		<TopBar title={m.nav_history()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>

		{#if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<div class="actions">
				<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
			</div>
		{:else if data.vehicles.length === 0}
			<NoVehicle />
		{:else if vehicle === null}
			<EmptyState title={m.home_choose_title()} text={m.home_choose_text()}>
				{#snippet action()}
					<Button
						variant="light"
						size="large"
						onclick={(event) => vehicleSheet.show(event.currentTarget)}
					>
						{m.vehicle_choose()}
					</Button>
				{/snippet}
			</EmptyState>
		{:else if rowsOf === null}
			{#if stopHistory.failure}
				<Notice>{failureMessage(stopHistory.failure)}</Notice>
				<div class="actions">
					<Button onclick={() => stopHistory.refresh()}>{m.action_retry()}</Button>
				</div>
			{:else}
				<p class="quiet" role="status">{m.history_loading()}</p>
			{/if}
		{:else if rowsOf.length === 0}
			{@render stale()}
			{#if canLog(vehicle)}
				<EmptyState
					title={m.home_first_stop_title()}
					text={m.history_empty_text({ vehicle: vehicle.name })}
				>
					{#snippet action()}
						<Button variant="light" size="large" href={resolve('/add')}>
							<Icon name="plus" size={20} weight={2.6} />
							{m.nav_add()}
						</Button>
					{/snippet}
				</EmptyState>
			{:else}
				<EmptyState
					title={m.home_first_stop_title()}
					text={m.home_first_stop_read_only({ vehicle: vehicle.name })}
				/>
			{/if}
		{:else}
			{@render stale()}
			{#each months as { month, stops: rows, total } (month)}
				<MonthHeader
					title={formatMonth(month)}
					count={total ? stopCount(total.stop_count) : undefined}
					total={total ? `${vehicle.currency} ${formatExact(total.paid_total)}` : undefined}
				/>
				<ul class="card">
					{#each rows as stop (stop.id)}
						<StopRow
							href={resolve('/history/[id]', { id: stop.id })}
							amount={formatExact(stop.paid_total)}
							currency={stop.currency}
							detail={`${formatLitres(stop.volume_l)} ${m.unit_litre()} · ${formatExact(stop.paid_price_per_l)} ${stop.currency}/${m.unit_litre()}`}
							date={formatDay(stop.local_date)}
							status={statusOf(stop)}
						/>
					{/each}
				</ul>
			{/each}
			{#if stopHistory.next !== null}
				<div class="more" {@attach whenNear}>
					<Button variant="tinted" onclick={() => stopHistory.more()}>
						{stopHistory.loading ? m.history_loading() : m.history_more()}
					</Button>
				</div>
			{/if}
		{/if}
	</main>
{/if}

<style>
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
	.more {
		display: flex;
		justify-content: center;
		margin-top: var(--space-4);
	}
	.quiet {
		color: var(--text-secondary);
	}
</style>
