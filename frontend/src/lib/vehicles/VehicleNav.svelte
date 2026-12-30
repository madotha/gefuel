<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Vehicle } from '#lib/api/client.ts';
	import { closeEntry } from '#lib/history/open.ts';
	import { leaveThen } from '#lib/leave.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { COST_QUERY, isAdding } from '#lib/stops/adding.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Sidebar, type Tab } from '#lib/ui/index.ts';
	import { vehiclePick } from './pick.svelte.ts';
	import { activeVehicle, activeVehicles, canLog, sidebarVehicle } from './vehicles.ts';

	/** The navigation of the desktop, with the vehicles as the switcher: one click shows another one. */
	interface Props {
		tabs: Tab[];
		vehicles: Vehicle[] | null;
		/** What the app shows: the default vehicle, or an archived one that is not in the list. */
		shownId: string | null | undefined;
		defaultId: string | null;
		/** Offers a second button for costs. */
		costs: boolean;
		/** The way to the inbox, beside the app's name. */
		bell?: Snippet;
	}

	let { tabs, vehicles, shownId, defaultId, costs, bell }: Props = $props();

	const active = $derived(activeVehicle(vehicles, shownId));

	/** What is open beside the page closes first; the form for a new stop goes along to the other vehicle. */
	function choose(id: string) {
		if (isAdding() || id === active?.id) void pick(id);
		else leaveThen(() => void pick(id));
	}

	async function pick(id: string) {
		const another = id !== active?.id;
		if (another) {
			const problem = await vehiclePick.choose(id);
			if (problem !== null) {
				toast.show({ text: problem });
				return;
			}
		}
		if (isAdding()) return;
		// A page about one vehicle, or about one of its stops, would still show the one before.
		if (page.route.id === '/vehicles/[id]' && page.params.id !== id)
			await goto(resolve('/vehicles/[id]', { id }));
		else if (page.route.id === '/history/[id]' && another) closeEntry();
	}
</script>

<Sidebar
	label={m.nav_label()}
	appName={m.app_name()}
	{bell}
	{tabs}
	vehicles={(activeVehicles(vehicles) ?? []).map((vehicle) => sidebarVehicle(vehicle, defaultId))}
	activeId={active?.id ?? null}
	busy={vehiclePick.busy}
	onpick={choose}
	texts={{
		vehicles: m.vehicles_title(),
		addVehicle: m.vehicle_add(),
		fold: m.nav_fold(),
		unfold: m.nav_unfold(),
		edge: m.nav_edge()
	}}
	addVehicleHref={resolve('/vehicles/new')}
	add={{ label: m.nav_add(), href: canLog(active) ? resolve('/add') : null }}
	addMore={costs && canLog(active)
		? { label: m.nav_costs(), spoken: m.nav_add_cost(), href: resolve('/add') + COST_QUERY }
		: undefined}
/>
