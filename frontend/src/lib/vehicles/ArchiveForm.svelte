<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { localDate } from '#lib/stops/form.ts';
	import {
		Button,
		Cell,
		ListGroup,
		Notice,
		NumberInput,
		SegmentedControl,
		TextField
	} from '#lib/ui/index.ts';
	import { ownChange } from './access.ts';
	import {
		archiveFieldText,
		archiveReasons,
		checkArchive,
		openText,
		reasonName,
		type ArchiveReason,
		type ArchiveValues
	} from './archive.ts';

	/** Inside its sheet on the vehicle's page: why and when it goes into the archive, and what is still open then. */
	interface Props {
		vehicle: Vehicle;
		/** It is in the archive, or the page has nothing to archive any more. */
		ondone: (notice?: string) => void | Promise<void>;
		oncancel: () => void;
	}

	let { vehicle, ondone, oncancel }: Props = $props();

	const today = localDate(new Date());
	const values = $state<ArchiveValues>({
		reason: 'sold',
		date: today,
		odometer_km: '',
		sale_price: ''
	});
	let errors = $state<Record<string, string>>({});
	let message = $state('');
	let busy = $state(false);

	const error = (field: string) =>
		errors[field] ? archiveFieldText(field, errors[field]) : undefined;

	/** Null: nobody can tell right now, which is no reason to wait. */
	let open = $state.raw<string | null>('');
	$effect(() => {
		void api.plans(vehicle.id).then(
			({ plans }) => (open = openText(plans)),
			() => (open = null)
		);
	});

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		message = '';
		const checked = checkArchive(values);
		errors = checked.errors ?? {};
		if (checked.errors) {
			message = m.error_check_fields();
			return;
		}
		busy = true;
		const { id, version } = vehicle;
		try {
			await ownChange.during(id, () => api.archiveVehicle(id, { ...checked.body, version }));
			await ondone();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			const code = failure.kind === 'problem' ? failure.code : '';
			// Archived already with other values (with the same ones it is no refusal); or gone, or somebody else's.
			if (['vehicle_archived', 'not_found', 'forbidden'].includes(code)) {
				await ondone(code === 'vehicle_archived' ? m.archive_already() : '');
				return;
			}
			errors = fieldErrors(failure);
			message = failureMessage(failure);
			if (code === 'version_conflict') {
				// With the vehicle as it is now, the next tap counts.
				await refreshAll();
				message = m.archive_changed();
			}
		} finally {
			busy = false;
		}
	}
</script>

<p>{m.vehicle_archive_text()}</p>
{#if open}
	<div class="open"><Notice tone="warning">{open}</Notice></div>
{:else if open === null}
	<div class="open"><Notice tone="info">{m.archive_open_failed()}</Notice></div>
{/if}
<form novalidate onsubmit={save}>
	<ListGroup>
		<Cell>
			<SegmentedControl
				label={m.archive_reason()}
				options={archiveReasons.map((reason) => ({ value: reason, label: reasonName(reason) }))}
				bind:value={() => values.reason, (reason) => (values.reason = reason as ArchiveReason)}
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.archive_date()}
				type="date"
				max={today}
				bind:value={values.date}
				error={error('date')}
			/>
		</Cell>
		<Cell>
			<NumberInput
				label={m.archive_odometer_optional()}
				unit="km"
				decimals={1}
				grouped
				enterkeyhint="done"
				bind:value={values.odometer_km}
				error={error('odometer_km')}
			/>
		</Cell>
		{#if values.reason === 'sold'}
			<Cell>
				<NumberInput
					label={m.archive_price_optional()}
					unit={vehicle.currency}
					decimals={currencyDecimals(vehicle.currency)}
					grouped
					enterkeyhint="done"
					bind:value={values.sale_price}
					error={error('sale_price')}
				/>
			</Cell>
		{/if}
	</ListGroup>
	{#if message}<Notice>{message}</Notice>{/if}
	<Button type="submit" size="large" disabled={busy}>{m.archive_submit()}</Button>
	<Button variant="tinted" size="large" onclick={oncancel}>{m.action_cancel()}</Button>
</form>

<style>
	form {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	form :global(section),
	form :global(.notice),
	.open :global(.notice) {
		margin-block: 0;
	}
</style>
