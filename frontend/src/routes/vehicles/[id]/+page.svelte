<script lang="ts">
	import { tick } from 'svelte';
	import { goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { api, failureOf, redirectFor, type Plate } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import ExportRow from '#lib/export/ExportRow.svelte';
	import { costsCsvPath, csvPath } from '#lib/export/download.ts';
	import { costsOffered } from '#lib/costs/offered.ts';
	import ReminderSwitch from '#lib/plans/ReminderSwitch.svelte';
	import Sharing from '#lib/sharing/Sharing.svelte';
	import { ownChange } from '#lib/vehicles/access.ts';
	import VehicleEditor from '#lib/vehicles/VehicleEditor.svelte';
	import VehicleHead from '#lib/vehicles/VehicleHead.svelte';
	import { vehicleChoice, vehicleRow } from '#lib/vehicles/vehicles.ts';
	import { vehicleFields, fieldLabel, shownValue } from '#lib/vehicles/form.ts';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import PlateEditor from '#lib/vehicles/PlateEditor.svelte';
	import PlateList from '#lib/vehicles/PlateList.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo, origin } from '#lib/nav.ts';
	import {
		Button,
		Cell,
		desktop,
		InfoCard,
		ListGroup,
		Notice,
		Sheet,
		TopBar
	} from '#lib/ui/index.ts';

	let { data } = $props();

	const toVehicles = backTo('/vehicles', { from: ['/vehicles'] });

	const vehicle = $derived(data.vehicles?.find((other) => other.id === page.params.id) ?? null);
	const owner = $derived(vehicle?.role === 'owner');
	const choice = $derived(vehicle && vehicleChoice(vehicle, data.me?.default_vehicle_id));
	const isDefault = $derived(vehicle !== null && vehicle.id === data.me?.default_vehicle_id);
	/** On the desktop the teal card has the name, the type and every plate. */
	const wideRow = $derived(
		vehicle !== null && desktop.current ? vehicleRow(vehicle, data.me?.default_vehicle_id) : null
	);
	// An empty optional field is worth a row only to the owner, who can fill it in.
	const rows = $derived(
		vehicle === null
			? []
			: vehicleFields
					.filter((field) => field !== 'name')
					.map((field) => ({ field, value: shownValue(vehicle, field) }))
					.filter(({ value }) => owner || value !== null)
	);

	// What is open lives in the history entry, so "Back" and the back gesture close it.
	const open = $derived(owner ? page.state.vehicle : undefined);
	const plate = $derived(
		open?.view === 'plate' ? (vehicle?.plates.find((p) => p.id === open.plate) ?? null) : null
	);
	const title = $derived(
		vehicle === null
			? m.vehicle_gone_title()
			: open?.view === 'edit'
				? m.vehicle_edit_title()
				: open?.view === 'plate'
					? open.plate === null
						? m.vehicle_plate_new_title()
						: m.vehicle_plate_title()
					: vehicle.name
	);

	let busy = $state(false);
	let notice = $state('');
	let message = $state('');
	let deleteMessage = $state('');
	let deleteButton = $state<HTMLElement | null>(null);

	function show(state: NonNullable<typeof page.state.vehicle>) {
		notice = message = deleteMessage = '';
		pushState('', { vehicle: state });
	}

	/** Closes what is open; resolves when the page's own history entry is the current one again. */
	function closeView(): Promise<void> {
		if (!page.state.vehicle && !page.state.sharing) return Promise.resolve();
		return new Promise((done) => {
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.back();
		});
	}

	// A form takes the place of the page (and the other way round): start at its top, also for screen readers.
	const form = $derived(open?.view === 'edit' || open?.view === 'plate' ? open.view : null);
	let shownForm: string | null = null;
	$effect(() => {
		if (form === shownForm) return;
		shownForm = form;
		void tick().then(() => {
			const heading = document.querySelector<HTMLElement>('main h1');
			if (!heading) return;
			heading.tabIndex = -1;
			heading.focus({ preventScroll: true });
			window.scrollTo(0, 0);
		});
	});

	function back() {
		if (vehicle !== null && page.state.vehicle) void closeView();
		else toVehicles();
	}

	/** Loads the vehicle again (it may be gone), then closes the form. */
	async function finish(text = '') {
		await refreshAll();
		await closeView();
		notice = text;
	}

	/** The server did not find something: the vehicle, or only the plate. */
	async function gone() {
		await finish();
		if (vehicle !== null) message = m.vehicle_plate_gone();
	}

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		notice = message = '';
		try {
			await action();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			if (failure.kind === 'problem' && failure.code === 'not_found') await gone();
			else message = failureMessage(failure);
			// Handed over on another device: the page shows what is left to do.
			if (failure.kind === 'problem' && failure.code === 'forbidden') await refreshAll();
		} finally {
			busy = false;
		}
	}

	const makeDefault = (id: string) =>
		run(async () => {
			await api.setDefaultVehicle(id);
			await refreshAll();
			notice = m.vehicle_is_default_now();
		});

	const movePlate = (moving: Plate, position: number) =>
		run(async () => {
			await api.updatePlate(page.params.id ?? '', moving.id, {
				plate: moving.plate,
				note: moving.note ?? null,
				position
			});
			await refreshAll();
		});

	/** To the list, past the entries of the dialog and of the vehicle, which the user no longer sees. */
	async function leaveFor(text: string) {
		vehicleNotice.leave(text);
		if (origin() === '/vehicles') history.go(-2);
		else {
			await closeView();
			await goto(resolve('/vehicles'));
		}
	}

	async function remove(id: string, name: string) {
		if (busy) return;
		busy = true;
		deleteMessage = '';
		try {
			await ownChange.during(id, () => api.deleteVehicle(id));
			await leaveFor(m.vehicle_deleted({ name }));
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			// Deleted already, on another device: the page says so.
			else if (failure.kind === 'problem' && failure.code === 'not_found') await finish();
			else deleteMessage = failureMessage(failure);
		} finally {
			busy = false;
		}
	}
</script>

{#if data.me}
	{#snippet editButton()}
		<Button variant="light" onclick={() => show({ view: 'edit' })}>{m.vehicle_edit()}</Button>
	{/snippet}
	<!-- The forms keep one column. -->
	<main class={['page', { wide: !form }]}>
		<TopBar
			{title}
			onback={back}
			backLabel={vehicle !== null && form ? m.action_cancel() : m.action_back()}
			titleElsewhere={vehicle !== null && !form}
		/>
		{#if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<div class="actions">
				<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
			</div>
		{:else if vehicle === null}
			<div class="stack">
				<InfoCard icon="vehicle" title={m.vehicle_gone_card()} text={m.vehicle_gone_text()} />
				<Button size="large" href={resolve('/vehicles')}>{m.vehicle_gone_action()}</Button>
			</div>
		{:else if open?.view === 'edit'}
			<VehicleEditor
				{vehicle}
				onsaved={() => finish(m.vehicle_saved())}
				onstale={refreshAll}
				ongone={gone}
			/>
		{:else if open?.view === 'plate'}
			<PlateEditor vehicleId={vehicle.id} {plate} ondone={finish} ongone={gone} />
		{:else}
			<VehicleHead
				icon={choice?.icon ?? 'vehicle'}
				detail={wideRow
					? [wideRow.detail, wideRow.isDefault ? m.vehicle_default() : '']
							.filter(Boolean)
							.join(' · ')
					: (choice?.detail ?? '')}
				plate={choice?.plate}
				badge={choice?.badge}
				wide={wideRow
					? {
							name: vehicle.name,
							plates: vehicle.plates.map((other) => other.plate),
							action: owner ? editButton : undefined
						}
					: undefined}
			/>
			{#if notice}<Notice tone="info">{notice}</Notice>{/if}
			{#if message}<Notice>{message}</Notice>{/if}

			<div class="columns level">
				<div>
					<ListGroup
						header={m.vehicle_details()}
						footer={owner ? undefined : m.vehicle_only_owner({ name: vehicle.owner_display_name })}
					>
						{#each rows as { field, value } (field)}
							<Cell label={fieldLabel[field]()} value={value ?? m.vehicle_value_none()} />
						{/each}
					</ListGroup>
					{#if owner && !desktop.current}
						<Button variant="tinted" onclick={() => show({ view: 'edit' })}>
							{m.vehicle_edit()}
						</Button>
					{/if}

					{#if owner || vehicle.plates.length > 0}
						<PlateList
							plates={vehicle.plates}
							editable={owner}
							{busy}
							onopen={(id) => show({ view: 'plate', plate: id })}
							onmove={movePlate}
						/>
					{/if}
				</div>
				<div>
					<Sharing {vehicle} me={data.me} onleft={leaveFor} />
					{#if costsOffered(data.me)}<ReminderSwitch {vehicle} />{/if}

					<ListGroup header={m.export_section()} footer={m.export_csv_footer()}>
						<ExportRow
							label={m.export_csv_label()}
							hint={m.export_csv_hint()}
							path={csvPath(vehicle.id)}
							fallbackName="gefuel-vehicle.csv"
						/>
						{#if vehicle.has_costs}
							<ExportRow
								label={m.export_costs_label()}
								hint={m.export_costs_hint()}
								path={costsCsvPath(vehicle.id)}
								fallbackName="gefuel-costs.csv"
							/>
						{/if}
					</ListGroup>

					<div class="end">
						{#if !isDefault}
							<Button
								variant="tinted"
								size={desktop.current ? 'normal' : 'large'}
								disabled={busy}
								onclick={() => makeDefault(vehicle.id)}
							>
								{m.vehicle_make_default()}
							</Button>
						{/if}
						{#if owner}
							{#if desktop.current}<p>{m.vehicle_delete_text()}</p>{/if}
							<Button
								variant="danger"
								size={desktop.current ? 'normal' : 'large'}
								onclick={(event) => {
									deleteButton = event.currentTarget;
									show({ view: 'delete' });
								}}
							>
								{m.vehicle_delete()}
							</Button>
						{/if}
					</div>
				</div>
			</div>

			<Sheet
				open={open?.view === 'delete'}
				title={m.vehicle_delete_title({ name: vehicle.name })}
				closeLabel={m.action_close()}
				onclose={() => void closeView()}
				returnFocus={deleteButton}
			>
				<p>{m.vehicle_delete_text()}</p>
				{#if deleteMessage}<Notice>{deleteMessage}</Notice>{/if}
				<Button
					variant="danger"
					size="large"
					disabled={busy}
					onclick={() => remove(vehicle.id, vehicle.name)}
				>
					{m.vehicle_delete()}
				</Button>
				<Button variant="tinted" size="large" onclick={() => void closeView()}>
					{m.action_cancel()}
				</Button>
			</Sheet>
		{/if}
	</main>
{/if}

<style>
	.end {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin-top: var(--space-6);
	}
	@media (min-width: 1100px) {
		/* The first titles stand on one line, also with buttons beside one of them. */
		.level > :global(div > section:first-child > h2),
		.level > :global(div > div:first-child > section > h2),
		.level > :global(div > div:first-child > section > .line) {
			display: flex;
			align-items: center;
			min-height: 3rem;
		}
		.end {
			align-items: flex-start;
			padding-inline: var(--space-1);
		}
		.end p {
			font-size: var(--text-footnote);
			color: var(--text-secondary);
		}
	}
</style>
