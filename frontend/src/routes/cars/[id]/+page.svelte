<script lang="ts">
	import { tick } from 'svelte';
	import { goto, invalidateAll, pushState, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, failureOf, redirectFor, type Plate } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import CarEditor from '#lib/cars/CarEditor.svelte';
	import CarHead from '#lib/cars/CarHead.svelte';
	import { carChoice } from '#lib/cars/cars.ts';
	import { carFields, fieldLabel, shownValue } from '#lib/cars/form.ts';
	import { carNotice } from '#lib/cars/notice.ts';
	import PlateEditor from '#lib/cars/PlateEditor.svelte';
	import PlateList from '#lib/cars/PlateList.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo, origin } from '#lib/nav.ts';
	import { Button, Cell, InfoCard, ListGroup, Notice, Sheet, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const toCars = backTo('/cars', { from: ['/cars'] });

	const car = $derived(data.cars?.find((other) => other.id === page.params.id) ?? null);
	const owner = $derived(car?.role === 'owner');
	const choice = $derived(car && carChoice(car, data.me?.default_car_id));
	const isDefault = $derived(car !== null && car.id === data.me?.default_car_id);
	// An empty optional field is worth a row only to the owner, who can fill it in.
	const rows = $derived(
		car === null
			? []
			: carFields
					.filter((field) => field !== 'name')
					.map((field) => ({ field, value: shownValue(car, field) }))
					.filter(({ value }) => owner || value !== null)
	);

	// What is open lives in the history entry, so "Back" and the back gesture close it.
	const open = $derived(owner ? page.state.car : undefined);
	const plate = $derived(
		open?.view === 'plate' ? (car?.plates.find((p) => p.id === open.plate) ?? null) : null
	);
	const title = $derived(
		car === null
			? m.car_gone_title()
			: open?.view === 'edit'
				? m.car_edit_title()
				: open?.view === 'plate'
					? open.plate === null
						? m.car_plate_new_title()
						: m.car_plate_title()
					: car.name
	);

	let busy = $state(false);
	let notice = $state('');
	let message = $state('');
	let deleteMessage = $state('');
	let deleteButton = $state<HTMLElement | null>(null);

	function show(state: NonNullable<typeof page.state.car>) {
		notice = message = deleteMessage = '';
		pushState('', { car: state });
	}

	/** Closes what is open; resolves when the page's own history entry is the current one again. */
	function closeView(): Promise<void> {
		if (!page.state.car) return Promise.resolve();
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
		if (car !== null && page.state.car) void closeView();
		else toCars();
	}

	/** Loads the car again (it may be gone), then closes the form. */
	async function finish(text = '') {
		await refreshAll();
		await closeView();
		notice = text;
	}

	/** The server did not find something: the car, or only the plate. */
	async function gone() {
		await finish();
		if (car !== null) message = m.car_plate_gone();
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
		} finally {
			busy = false;
		}
	}

	const makeDefault = (id: string) =>
		run(async () => {
			await api.setDefaultCar(id);
			await refreshAll();
			notice = m.car_is_default_now();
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

	/** To the list, past the entries of the dialog and of the car, which no longer exists. */
	async function leaveDeleted(name: string) {
		carNotice.leave(m.car_deleted({ name }));
		if (origin() === '/cars') history.go(-2);
		else {
			await closeView();
			await goto(resolve('/cars'));
		}
	}

	async function remove(id: string, name: string) {
		if (busy) return;
		busy = true;
		deleteMessage = '';
		try {
			await api.deleteCar(id);
			await leaveDeleted(name);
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
	<main class="page">
		<TopBar
			{title}
			onback={back}
			backLabel={car !== null && form ? m.action_cancel() : m.action_back()}
		/>
		{#if data.cars === null}
			<Notice>{m.cars_load_failed()}</Notice>
			<div class="actions">
				<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
			</div>
		{:else if car === null}
			<div class="stack">
				<InfoCard icon="car" title={m.car_gone_card()} text={m.car_gone_text()} />
				<Button size="large" href={resolve('/cars')}>{m.car_gone_action()}</Button>
			</div>
		{:else if open?.view === 'edit'}
			<CarEditor {car} onsaved={() => finish(m.car_saved())} onstale={refreshAll} ongone={gone} />
		{:else if open?.view === 'plate'}
			<PlateEditor carId={car.id} {plate} ondone={finish} ongone={gone} />
		{:else}
			<CarHead detail={choice?.detail ?? ''} badge={choice?.badge} />
			{#if notice}<Notice tone="info">{notice}</Notice>{/if}
			{#if message}<Notice>{message}</Notice>{/if}

			<ListGroup
				header={m.car_details()}
				footer={owner ? undefined : m.car_only_owner({ name: car.owner_display_name })}
			>
				{#each rows as { field, value } (field)}
					<Cell label={fieldLabel[field]()} value={value ?? m.car_value_none()} />
				{/each}
			</ListGroup>
			{#if owner}
				<Button variant="tinted" onclick={() => show({ view: 'edit' })}>{m.car_edit()}</Button>
			{/if}

			{#if owner || car.plates.length > 0}
				<PlateList
					plates={car.plates}
					editable={owner}
					{busy}
					onopen={(id) => show({ view: 'plate', plate: id })}
					onmove={movePlate}
				/>
			{/if}

			<div class="end">
				{#if !isDefault}
					<Button variant="tinted" size="large" disabled={busy} onclick={() => makeDefault(car.id)}>
						{m.car_make_default()}
					</Button>
				{/if}
				{#if owner}
					<Button
						variant="danger"
						size="large"
						onclick={(event) => {
							deleteButton = event.currentTarget;
							show({ view: 'delete' });
						}}
					>
						{m.car_delete()}
					</Button>
				{/if}
			</div>

			<Sheet
				open={open?.view === 'delete'}
				title={m.car_delete_title({ name: car.name })}
				closeLabel={m.action_close()}
				onclose={() => void closeView()}
				returnFocus={deleteButton}
			>
				<p>{m.car_delete_text()}</p>
				{#if deleteMessage}<Notice>{deleteMessage}</Notice>{/if}
				<Button
					variant="danger"
					size="large"
					disabled={busy}
					onclick={() => remove(car.id, car.name)}
				>
					{m.car_delete()}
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
</style>
