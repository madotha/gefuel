<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { reloadEntries } from '#lib/history/remove.ts';
	import type { Cost, FuelStop, Me, Plan, Vehicle } from '#lib/api/client.ts';
	import AddCost from '#lib/costs/AddCost.svelte';
	import { costSavedText } from '#lib/costs/answers.ts';
	import { costsOffered } from '#lib/costs/offered.ts';
	import { hold } from '#lib/leave.ts';
	import type { OutboxEntry } from '#lib/offline/store.ts';
	import { keptText } from '#lib/offline/texts.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { planTitle } from '#lib/plans/plans.ts';
	import { plansChanged, sayDone } from '#lib/plans/done.ts';
	import { toast, type ToastMessage } from '#lib/toast.svelte.ts';
	import { Button, desktop, Notice, SegmentedControl, Sheet } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle, activeVehicles, canLog, fuelName } from '#lib/vehicles/vehicles.ts';
	import {
		adding,
		addOpened,
		addOpener,
		closeAdd,
		isAdding,
		type AddKind
	} from './adding.svelte.ts';
	import AddStop from './AddStop.svelte';
	import { savedText } from './answers.ts';

	/**
	 * The new stop, or with the switch above the form another cost, in a sheet over the page it was opened from: at the right edge on the desktop, from the bottom on the phone,
	 * almost to the top edge.
	 */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
		offline: boolean;
	}

	let { me, vehicles, offline }: Props = $props();

	const open = $derived(isAdding());
	$effect.pre(() => {
		if (open) untrack(addOpened);
	});
	/** Opened from a plan: only its cost, on its vehicle. */
	const completing = $derived(adding.completing);
	const vehicle = $derived(activeVehicle(vehicles, completing?.vehicle ?? me.default_vehicle_id));

	// The vehicle can disappear while the form is open (deleted, no longer shared): the form stays, with what is typed.
	let last = $state.raw<Vehicle | null>(null);
	$effect(() => {
		if (vehicle || !open) last = vehicle;
	});
	const shown = $derived(vehicle ?? last);

	/** The switch is there; without it the sheet is the form for a stop. */
	const choice = $derived(
		completing === null && costsOffered(me) && shown !== null && canLog(shown)
	);
	const kind = $derived(completing ? 'cost' : choice ? adding.kind : 'fuel');

	let form = $state<AddStop | AddCost>();

	/** What is typed stays as the draft of its form, and is there again with a tap back. */
	let switching = false;
	function choose(next: AddKind) {
		if (!choice || next === adding.kind) return;
		// This device stores no draft: then the question comes first.
		if (form && !form.safe()) {
			form.cancel();
			return;
		}
		switching = true;
		adding.kind = next;
		void tick().then(() => (switching = false));
	}
	$effect(() => {
		adding.choose = choose;
		return () => (adding.choose = null);
	});
	function left() {
		if (!switching)
			toast.show({ text: kind === 'cost' ? m.cost_left_draft() : m.stop_left_draft() });
	}
	let content = $state<HTMLElement>();

	$effect(() => {
		if (!open) return;
		return hold(
			// A link or a row of the page: the form closes, and what is typed stays as a draft, like with "Back".
			(next) => {
				if (form && !form.safe()) form.cancel();
				else void closeAdd().then(next);
			},
			// "Adjust fields": "Back" from there opens the form again, with its draft.
			(link) => content?.contains(link) === true && (form?.safe() ?? true)
		);
	});

	/** On the desktop whoever saves stays on the page behind; on the phone the dashboard shows the new stop, at its top. */
	async function done(message: ToastMessage, stays = desktop.current) {
		await closeAdd();
		toast.show(message);
		if (stays) await reloadEntries();
		else {
			const there = location.pathname === resolve('/');
			await goto(resolve('/'), { replaceState: there, invalidateAll: true });
		}
	}

	const saved = (stop: FuelStop | null) =>
		done({ text: stop ? savedText(stop) : m.sync_done_one() });
	// The dashboard says nothing about a cost: the phone stays where it was, too.
	async function costSaved(cost: Cost, plan: Plan | null) {
		// With a plan done the message says what comes next, and its undo opens the plan again.
		if (plan === null || !shown) {
			await done({ text: costSavedText(cost) }, true);
			return;
		}
		const on = shown.id;
		await closeAdd();
		sayDone(on, plan, cost);
		await plansChanged();
	}
	const kept = (entry: OutboxEntry) => done({ text: keptText(entry), ms: 10_000 });
</script>

{#snippet switcher()}
	<VehicleSwitcher {vehicles} defaultId={me.default_vehicle_id} />
{/snippet}

<!-- On the phone the vehicle stays in view and can be changed: a stop must not end up on the wrong one. -->
<Sheet
	{open}
	beside
	over
	tall
	title={kind === 'cost' ? m.cost_add_title() : m.add_sheet_title()}
	note={shown && completing
		? `${shown.name} · ${planTitle(completing.plan)}`
		: shown && desktop.current
			? `${shown.name} · ${fuelName(shown.fuel_type, shown.fuel_type_other)}`
			: undefined}
	tools={vehicles?.length && !desktop.current && !completing ? switcher : undefined}
	closeLabel={desktop.current ? m.action_close() : m.action_cancel()}
	onclose={() => (form ? form.cancel() : void closeAdd())}
	start={() => form?.firstField()}
	returnFocus={addOpener()}
>
	<div class="content" bind:this={content}>
		{#if choice}
			<div class="kind">
				<SegmentedControl
					label={m.add_kind()}
					quiet
					options={[
						{ value: 'fuel', label: m.add_kind_fuel() },
						{ value: 'cost', label: m.nav_costs() }
					]}
					bind:value={() => kind, (next) => choose(next as AddKind)}
				/>
			</div>
		{/if}
		{#if shown && kind === 'cost'}
			<AddCost
				bind:this={form}
				userId={me.id}
				vehicle={shown}
				plan={completing?.plan}
				gone={vehicle === null}
				{offline}
				onsaved={costSaved}
				oncancel={() => void closeAdd()}
				onleft={left}
			/>
		{:else if shown}
			<AddStop
				bind:this={form}
				userId={me.id}
				vehicle={shown}
				gone={vehicle === null}
				onsaved={saved}
				onkept={kept}
				oncancel={() => void closeAdd()}
				onleft={left}
			/>
		{:else if vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
		{:else if activeVehicles(vehicles).length === 0}
			<NoVehicle {vehicles} />
		{:else}
			<Notice tone="info">{m.stop_choose_vehicle()}</Notice>
			<Button onclick={(event) => vehicleSheet.show(event.currentTarget)}>
				{m.vehicle_choose()}
			</Button>
		{/if}
	</div>
</Sheet>

<style>
	/* No box of its own: the form fills the sheet. */
	.content {
		display: contents;
	}
	/* Close to the form it belongs to. */
	.kind {
		flex: none;
		margin-bottom: calc(-1 * var(--space-3));
	}
</style>
