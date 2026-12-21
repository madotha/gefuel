<script lang="ts">
	import type { Car } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { CarPill } from '#lib/ui/index.ts';
	import { activeCar } from './cars.ts';
	import { carSheet } from './sheet.svelte.ts';

	interface Props {
		cars: Car[] | null;
		defaultId: string | null | undefined;
	}

	let { cars, defaultId }: Props = $props();

	const name = $derived(
		activeCar(cars, defaultId)?.name ?? (cars?.length === 0 ? m.car_none() : m.car_choose())
	);
</script>

<CarPill
	{name}
	label={m.car_switcher_label()}
	onclick={(event) => carSheet.show(event.currentTarget)}
/>
