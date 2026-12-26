<script lang="ts">
	import type { Me, PlanKind, Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, desktop, Disclosure, Icon, Notice } from '#lib/ui/index.ts';
	import { mayAdd } from './offered.ts';
	import { newPlan } from './open.svelte.ts';
	import PlanList from './PlanList.svelte';
	import { planList } from './plans.svelte.ts';
	import { contractsOf, datesOf, isEnded, isPressing } from './plans.ts';

	/** Every date, or every contract, of a vehicle: what is pressing first, what is done for good folded at the end. */
	interface Props {
		me: Me;
		vehicle: Vehicle;
		kind: PlanKind;
	}

	let { me, vehicle, kind }: Props = $props();

	const plans = $derived(planList.of(vehicle.id));
	const failure = $derived(planList.failure(vehicle.id));
	const odometer = $derived(planList.odometer(vehicle.id));

	// `vehicle` is a new object after every refresh of the page's data, so this also runs then.
	$effect(() => void planList.load(vehicle.id));

	const mine = $derived(kind === 'contract' ? contractsOf(plans ?? []) : datesOf(plans ?? []));
	const open = $derived(mine.filter((plan) => !isEnded(plan)));
	const groups = $derived(
		[
			{ title: m.plans_pressing(), plans: open.filter(isPressing) },
			{ title: m.plans_later(), plans: open.filter((plan) => !isPressing(plan)) }
		].filter((group) => group.plans.length > 0)
	);
	const ended = $derived((plans ?? []).filter((plan) => plan.kind === kind && isEnded(plan)));
	const contract = $derived(kind === 'contract');
</script>

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void planList.load(vehicle.id);
	}}
/>

{#if failure}
	<Notice tone={plans ? 'info' : 'error'}>
		{plans
			? m.home_summary_stale({ reason: failureMessage(failure) })
			: m.plans_failed({ reason: failureMessage(failure) })}
	</Notice>
	<div class="retry">
		<Button variant="tinted" onclick={() => planList.load(vehicle.id)}>{m.action_retry()}</Button>
	</div>
{/if}
{#if plans === null}
	{#if !failure}<p role="status">{m.plans_loading()}</p>{/if}
{:else}
	{#each groups as { title, plans: some }, index (title)}
		<section>
			<h2 id="plans-{index}">{title}</h2>
			<div class="card">
				<PlanList vehicle={vehicle.id} plans={some} {odometer} labelledby="plans-{index}" />
			</div>
		</section>
	{:else}
		<p>
			{ended.length > 0
				? contract
					? m.contracts_none_open()
					: m.plans_none_open()
				: contract
					? m.contracts_first()
					: m.plans_first()}
		</p>
	{/each}
	{#if mayAdd(me, vehicle) && !desktop.current}
		<Button
			size="large"
			aria-haspopup="dialog"
			onclick={(event) => newPlan(vehicle.id, kind, event.currentTarget)}
		>
			<Icon name="plus" size={20} weight={2.6} />
			{contract ? m.plan_new_contract() : m.plan_new()}
		</Button>
	{/if}
	{#if ended.length > 0}
		<div class="ended">
			<Disclosure label={contract ? m.contracts_ended() : m.plans_done()}>
				<div class="card">
					<PlanList vehicle={vehicle.id} plans={ended} {odometer} />
				</div>
			</Disclosure>
		</div>
	{/if}
{/if}

<style>
	section,
	.retry {
		margin-bottom: var(--space-4);
	}
	h2 {
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	.card {
		overflow: hidden;
	}
	p {
		margin-bottom: var(--space-4);
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.ended {
		margin-top: var(--space-5);
	}
</style>
