<script lang="ts">
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ListGroup } from '#lib/ui/index.ts';
	import {
		activeVehicles,
		archivedVehicles,
		isArchived,
		vehicleIcon
	} from '#lib/vehicles/vehicles.ts';
	import { BACKUP_PATH, costsCsvPath, csvPath } from './download.ts';
	import ExportRow from './ExportRow.svelte';

	/** The files a user can take along: in the settings on the phone, a section of "More" on the desktop. The title is theirs. */
	interface Props {
		vehicles: Vehicle[] | null;
		/** On its own page there is room for the icons of the vehicles. */
		page?: boolean;
	}

	let { vehicles, page = false }: Props = $props();

	/** Those in the archive too, at the end. */
	const all = $derived([...(activeVehicles(vehicles) ?? []), ...archivedVehicles(vehicles)]);
	/** Also while costs are switched off: what is recorded can be taken along. */
	const withCosts = $derived(all.filter((vehicle) => vehicle.has_costs));
	const nameOf = (vehicle: Vehicle) =>
		isArchived(vehicle) ? m.vehicle_in_archive({ name: vehicle.name }) : vehicle.name;
</script>

<ListGroup id="export-all" footer={m.export_footer()}>
	<ExportRow
		label={m.export_backup_label()}
		hint={m.export_backup_hint()}
		path={BACKUP_PATH}
		fallbackName="gefuel-backup.json"
	/>
</ListGroup>
{#if all.length > 0}
	<ListGroup id="export-csv" header={m.export_csv_label()} footer={m.export_csv_footer()}>
		{#each all as vehicle (vehicle.id)}
			<ExportRow
				icon={page ? vehicleIcon(vehicle.vehicle_kind) : undefined}
				label={nameOf(vehicle)}
				hint={m.export_csv_hint()}
				path={csvPath(vehicle.id)}
				fallbackName="gefuel-vehicle.csv"
			/>
		{/each}
	</ListGroup>
{/if}
{#if withCosts.length > 0}
	<ListGroup id="export-costs" header={m.export_costs_label()}>
		{#each withCosts as vehicle (vehicle.id)}
			<ExportRow
				icon={page ? vehicleIcon(vehicle.vehicle_kind) : undefined}
				label={nameOf(vehicle)}
				hint={m.export_costs_hint()}
				path={costsCsvPath(vehicle.id)}
				fallbackName="gefuel-costs.csv"
			/>
		{/each}
	</ListGroup>
{/if}
