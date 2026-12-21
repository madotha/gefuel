<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { activeCar, carChoice } from '#lib/cars/cars.ts';
	import NoCar from '#lib/cars/NoCar.svelte';
	import { carNotice } from '#lib/cars/notice.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { Button, Cell, Icon, ListGroup, Notice, StatusPill, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');
	const notice = carNotice.take();
	// A plate stays on one line.
	const NBSP = '\u00a0';

	const defaultId = $derived(data.me?.default_car_id);
	const rows = $derived(
		(data.cars ?? []).map((car) => ({
			...carChoice(car, defaultId),
			plates: car.plates.map((plate) => plate.plate.replaceAll(' ', NBSP)).join(', ')
		}))
	);
	const undecided = $derived((data.cars?.length ?? 0) > 1 && !activeCar(data.cars, defaultId));
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.cars_title()} onback={back} backLabel={m.action_back()} />
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if data.cars === null}
			<Notice>{m.cars_load_failed()}</Notice>
			<div class="actions">
				<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
			</div>
		{:else if data.cars.length === 0}
			<NoCar />
		{:else}
			<ListGroup footer={undecided ? m.cars_no_default() : undefined}>
				{#each rows as car (car.id)}
					<Cell
						icon="car"
						label={car.name}
						hint={car.detail}
						note={car.plates || undefined}
						href={resolve('/cars/[id]', { id: car.id })}
					>
						{#if car.badge}<StatusPill kind="value">{car.badge}</StatusPill>{/if}
					</Cell>
				{/each}
			</ListGroup>
			<Button size="large" href={resolve('/cars/new')}>
				<Icon name="plus" size={20} weight={2.6} />
				{m.car_add()}
			</Button>
		{/if}
	</main>
{/if}
