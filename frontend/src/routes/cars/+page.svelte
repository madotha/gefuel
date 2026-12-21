<script lang="ts">
	import { carChoice } from '#lib/cars/cars.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { Cell, InfoCard, ListGroup, Notice, StatusPill, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');
	const cars = $derived((data.cars ?? []).map((car) => carChoice(car, data.me?.default_car_id)));
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.cars_title()} onback={back} backLabel={m.action_back()} />
		{#if data.cars === null}
			<Notice>{m.cars_load_failed()}</Notice>
		{:else if cars.length > 0}
			<ListGroup>
				{#each cars as car (car.id)}
					<Cell icon="car" label={car.name} hint={car.detail}>
						{#if car.badge}<StatusPill kind="value">{car.badge}</StatusPill>{/if}
					</Cell>
				{/each}
			</ListGroup>
		{/if}
		<InfoCard icon="car" title={m.add_coming_title()} text={m.cars_coming()} />
	</main>
{/if}
