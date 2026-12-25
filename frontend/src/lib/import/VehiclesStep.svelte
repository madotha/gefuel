<script lang="ts">
	import { api, type Vehicle } from '#lib/api/client.ts';
	import { fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import type { VehicleValues } from '#lib/vehicles/form.ts';
	import {
		canLog,
		fuelName,
		fuelTypes,
		vehicleKindName,
		vehicleKinds
	} from '#lib/vehicles/vehicles.ts';
	import { Cell, ListGroup, SelectField, StatusPill, TextField } from '#lib/ui/index.ts';
	import {
		setGoal,
		setVehicle,
		usable,
		type Flow,
		type SheetFlow,
		type VehicleErrors
	} from './flow.ts';
	import { sheetTitle, stops } from './texts.ts';

	/** Step 2: which vehicle each sheet goes to. */
	interface Props {
		flow: Flow;
		vehicles: readonly Vehicle[];
		errors: Map<number, VehicleErrors>;
		onchange: (flow: Flow) => void;
	}

	let { flow, vehicles, errors, onchange }: Props = $props();

	const goals = $derived([
		{ value: 'new', label: m.import_goal_new() },
		...vehicles.map((vehicle) => ({
			value: vehicle.id,
			label: canLog(vehicle) ? vehicle.name : m.import_goal_read_only({ name: vehicle.name }),
			disabled: !canLog(vehicle)
		})),
		{ value: 'none', label: m.import_goal_none() }
	]);
	const kinds = vehicleKinds.map((value) => ({ value, label: vehicleKindName(value) }));
	const fuels = fuelTypes.map((value) => ({ value, label: fuelName(value) }));

	const type = (each: SheetFlow, change: Partial<VehicleValues>) =>
		onchange(setVehicle(flow, each.key, { ...each.vehicle, ...change }));

	/** How many people see an own vehicle; nobody has to know it to go on. */
	let members = $state.raw<Record<string, number>>({});
	const asked: string[] = [];
	$effect(() => {
		for (const { target } of flow.sheets) {
			if (target?.role !== 'owner' || asked.includes(target.id)) continue;
			asked.push(target.id);
			const { id } = target;
			api.members(id).then(
				(people) => (members = { ...members, [id]: people.length }),
				() => undefined
			);
		}
	});

	function shared(target: Vehicle | null): string | undefined {
		if (target === null) return undefined;
		if (target.role !== 'owner') return m.import_shared_by({ name: target.owner_display_name });
		const count = members[target.id] ?? 0;
		if (count === 0) return undefined;
		return count === 1 ? m.import_shared_one() : m.import_shared({ count: String(count) });
	}

	function goalError(each: SheetFlow): string | undefined {
		const code = errors.get(each.key)?.goal;
		if (code === undefined) return undefined;
		return code === 'twice'
			? m.import_goal_twice({ name: each.target?.name ?? '' })
			: m.field_choose();
	}
	const error = (each: SheetFlow, field: string) => {
		const code = errors.get(each.key)?.[field];
		return code ? fieldMessage(field, code) : undefined;
	};
	const why = ({ table, sheet }: SheetFlow): string =>
		table.refused
			? m.import_sheet_too_large()
			: sheet.imperial
				? m.import_error_imperial()
				: m.import_sheet_empty();
	const found = ({ found: { stops: count, from, to } }: SheetFlow): string =>
		count === 0
			? m.import_found_none()
			: from === null || to === null
				? stops(count)
				: from === to
					? m.import_found_year({ stops: stops(count), year: from })
					: m.import_found_years({ stops: stops(count), from, to });
</script>

{#each flow.sheets as each (each.key)}
	<ListGroup header={sheetTitle(each)}>
		{#if usable(each)}
			<Cell
				label={found(each)}
				hint={each.found.stops === 0
					? m.import_found_none_hint()
					: each.sheet.own
						? m.import_found_own()
						: undefined}
			>
				{#if each.goal === 'none'}
					<StatusPill kind="partial">{m.import_left_out()}</StatusPill>
				{:else if each.found.stops > 0}
					<StatusPill kind="value">{m.import_recognised()}</StatusPill>
				{/if}
			</Cell>
			<Cell>
				<SelectField
					label={m.import_goal()}
					options={goals}
					placeholder={m.choose_placeholder()}
					hint={shared(each.target)}
					error={goalError(each)}
					bind:value={
						() => each.goal ?? '', (goal) => onchange(setGoal(flow, each.key, goal, vehicles))
					}
				/>
			</Cell>
			{#if each.goal === 'new'}
				<Cell>
					<TextField
						label={m.vehicle_name()}
						maxlength={100}
						autocomplete="off"
						error={error(each, 'name')}
						bind:value={() => each.vehicle.name, (name) => type(each, { name })}
					/>
				</Cell>
				<Cell>
					<SelectField
						label={m.vehicle_type()}
						options={kinds}
						error={error(each, 'vehicle_kind')}
						bind:value={
							() => each.vehicle.vehicle_kind, (vehicle_kind) => type(each, { vehicle_kind })
						}
					/>
				</Cell>
				<Cell>
					<SelectField
						label={m.vehicle_fuel_type()}
						options={fuels}
						placeholder={m.choose_placeholder()}
						error={error(each, 'fuel_type')}
						hint={each.sheet.own ? undefined : m.import_fuel_hint()}
						bind:value={() => each.vehicle.fuel_type, (fuel_type) => type(each, { fuel_type })}
					/>
				</Cell>
				{#if each.vehicle.fuel_type === 'other'}
					<Cell>
						<TextField
							label={m.vehicle_fuel_type_other()}
							maxlength={50}
							autocomplete="off"
							hint={m.vehicle_fuel_type_other_hint()}
							error={error(each, 'fuel_type_other')}
							bind:value={
								() => each.vehicle.fuel_type_other,
								(fuel_type_other) => type(each, { fuel_type_other })
							}
						/>
					</Cell>
				{/if}
				<Cell>
					<CurrencyField
						label={m.vehicle_currency()}
						hint={m.import_currency_hint()}
						error={error(each, 'currency')}
						bind:value={() => each.vehicle.currency, (currency) => type(each, { currency })}
					/>
				</Cell>
			{/if}
		{:else}
			<Cell label={why(each)}>
				<StatusPill kind="partial">{m.import_left_out()}</StatusPill>
			</Cell>
		{/if}
	</ListGroup>
{/each}
