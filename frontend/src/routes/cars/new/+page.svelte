<script lang="ts">
	import type { Car } from '#lib/api/client.ts';
	import AddCar from '#lib/cars/AddCar.svelte';
	import { carNotice } from '#lib/cars/notice.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	// Back to where "add a car" was tapped: the dashboard, the form for a stop, the list of cars. Every page loads the
	// cars again when it opens, so the new one is there.
	const back = backTo('/cars', { from: ['/add', '/cars'], replace: true });

	function added(car: Car) {
		carNotice.leave(m.car_added({ name: car.name }));
		back();
	}
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.car_new_title()} onback={back} backLabel={m.action_cancel()} />
		<AddCar
			currency={data.me.default_currency ?? data.me.instance_currency}
			askDefault={(data.cars?.length ?? 0) > 0}
			onadded={added}
		/>
	</main>
{/if}
