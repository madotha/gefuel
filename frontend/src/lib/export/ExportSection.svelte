<script lang="ts">
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ListGroup } from '#lib/ui/index.ts';
	import { vehicleIcon } from '#lib/vehicles/vehicles.ts';
	import { BACKUP_PATH, csvPath } from './download.ts';
	import ExportRow from './ExportRow.svelte';

	/** The files a user can take along: in the settings on the phone, a section of "More" on the desktop. */
	interface Props {
		vehicles: Vehicle[] | null;
		/** The page has the title already, and there is room for the icons of the vehicles. */
		page?: boolean;
	}

	let { vehicles, page = false }: Props = $props();
</script>

<ListGroup header={page ? undefined : m.export_section()} footer={m.export_footer()}>
	<ExportRow
		label={m.export_backup_label()}
		hint={m.export_backup_hint()}
		path={BACKUP_PATH}
		fallbackName="gefuel-backup.json"
	/>
</ListGroup>
{#if vehicles && vehicles.length > 0}
	<ListGroup header={m.export_csv_label()} footer={m.export_csv_footer()}>
		{#each vehicles as vehicle (vehicle.id)}
			<ExportRow
				icon={page ? vehicleIcon(vehicle.vehicle_kind) : undefined}
				label={vehicle.name}
				hint={m.export_csv_hint()}
				path={csvPath(vehicle.id)}
				fallbackName="gefuel-vehicle.csv"
			/>
		{/each}
	</ListGroup>
{/if}
