<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, type FuelStop, type MemberInfo, type Vehicle } from '#lib/api/client.ts';
	import { formatDay, formatExact, formatLitres, stopStatus } from '#lib/history/stops.ts';
	import { savedStops } from '#lib/offline/cache.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { initials, peopleOf } from '#lib/sharing/people.ts';
	import { Avatar, Icon, StopRow } from '#lib/ui/index.ts';

	/**
	 * What the dashboard has room for on the desktop only: the last three stops, and what belongs to the vehicle. Extras: when
	 * they cannot be loaded they are left out, and the numbers above say what is wrong.
	 */
	interface Props {
		vehicle: Vehicle;
		/** No stops yet: only what belongs to the vehicle is shown. */
		empty: boolean;
		/** The rows that lead to stations and prices, when one is on. */
		around?: Snippet;
	}

	let { vehicle, empty, around }: Props = $props();

	const SHOWN = 3;
	let stops = $state.raw<FuelStop[]>([]);
	let members = $state.raw<MemberInfo[] | null>(null);
	/** It cannot be told who has access: the row is left out. */
	let unknown = $state(false);
	let run = 0;

	async function load(id: string) {
		const mine = (run += 1);
		const user = page.data.me?.id as string | undefined;
		const [found, shared] = await Promise.all([
			api
				.fuelStops(id, null, {}, SHOWN)
				.catch(async () => (user === undefined ? null : await savedStops(user, id))),
			api.members(id).catch(() => null)
		]);
		if (mine !== run) return;
		if (found) stops = found.stops.slice(0, SHOWN);
		if (shared) members = shared;
		unknown = members === null;
	}

	// `vehicle` is a new object after every refresh of the page's data, so this also runs then.
	$effect(() => {
		const id = vehicle.id;
		untrack(() => void load(id));
		return () => {
			run += 1;
		};
	});

	const others = $derived(
		members === null ? [] : peopleOf(vehicle, page.data.me, members).filter(({ you }) => !you)
	);
</script>

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void load(vehicle.id);
	}}
/>

<div class="beside">
	<section aria-labelledby="recent-stops">
		{#if !empty && stops.length > 0}
			<div class="line">
				<h2 id="recent-stops">{m.home_recent()}</h2>
				<a class="all" href={resolve('/history')}>
					{m.home_whole_history()}
					<Icon name="right" size={16} weight={2.4} />
				</a>
			</div>
			<ul class="card">
				{#each stops as stop (stop.id)}
					<StopRow
						href={resolve('/history/[id]', { id: stop.id })}
						amount={formatExact(stop.paid_total)}
						currency={stop.currency}
						detail={[
							`${formatLitres(stop.volume_l)} ${m.unit_litre()}`,
							`${formatExact(stop.paid_price_per_l)} ${stop.currency}/${m.unit_litre()}`,
							stop.station_name
						]
							.filter(Boolean)
							.join(' · ')}
						date={formatDay(stop.local_date)}
						status={stopStatus(stop)}
					/>
				{/each}
			</ul>
		{/if}
	</section>
	{#if !unknown || around}
		<section aria-labelledby="around">
			<div class="line"><h2 id="around">{m.home_around()}</h2></div>
			<div class="stack">
				{#if members === null && !unknown}
					<!-- Its place, so the row below does not move. -->
					<div class="card shared"></div>
				{:else if members !== null}
					<a class="card shared" href={resolve('/vehicles/[id]', { id: vehicle.id })}>
						{#if others.length > 0}
							<span class="faces">
								{#each others.slice(0, 3) as person (person.id ?? 'owner')}
									<Avatar text={initials(person.name)} />
								{/each}
							</span>
						{:else}
							<span class="none"><Icon name="users" /></span>
						{/if}
						<span class="text">
							<strong>
								{others.length === 0
									? m.home_shared_nobody()
									: others.length === 1
										? m.home_shared_one()
										: m.home_shared({ count: String(others.length) })}
							</strong>
							<span class="names">
								{others.length === 0
									? m.home_shared_open()
									: others.map(({ name }) => name).join(', ')}
							</span>
						</span>
						<Icon name="right" size={16} weight={2.4} />
					</a>
				{/if}
				{@render around?.()}
			</div>
		</section>
	{/if}
</div>

<style>
	.beside {
		display: grid;
		grid-template-columns: minmax(0, 5fr) minmax(0, 4fr);
		align-items: start;
		gap: 1rem;
		margin-top: var(--space-2);
	}
	.line {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		min-height: var(--tap);
		margin-bottom: var(--space-1);
		padding-inline: var(--space-1);
	}
	h2 {
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	.all {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		min-height: var(--tap);
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 600;
		text-decoration: none;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
	.shared {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: 4rem;
		padding: var(--space-2) var(--space-4);
		color: var(--text);
		text-decoration: none;
	}
	.shared:active {
		background: var(--tint);
	}
	.faces {
		display: flex;
		flex: none;
	}
	.faces > :global(* + *) {
		margin-inline-start: -0.625rem;
	}
	.faces > :global(*) {
		box-shadow: 0 0 0 2px var(--surface);
	}
	.none {
		display: flex;
		color: var(--accent-text);
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
	}
	.names {
		overflow: hidden;
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
