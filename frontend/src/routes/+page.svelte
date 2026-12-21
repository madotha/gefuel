<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CarSwitcher from '#lib/cars/CarSwitcher.svelte';
	import NoCar from '#lib/cars/NoCar.svelte';
	import { activeCar, canLog } from '#lib/cars/cars.ts';
	import { carNotice } from '#lib/cars/notice.ts';
	import { carSheet } from '#lib/cars/sheet.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, EmptyState, Icon, Notice, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const notice = carNotice.take();
	const car = $derived(activeCar(data.cars, data.me?.default_car_id));
</script>

<!-- Without an account (server not reachable) the layout says what is wrong. -->
{#if data.me}
	<main class="page">
		<TopBar title={m.home_title()}>
			{#snippet leading()}
				<CarSwitcher cars={data.cars} defaultId={data.me?.default_car_id} />
			{/snippet}
		</TopBar>

		{#if lastLogin.failedCodeAttempts > 0}
			<Notice>
				{m.home_failed_code_attempts({ count: String(lastLogin.failedCodeAttempts) })}
			</Notice>
		{/if}

		{#if notice}<Notice tone="info">{notice}</Notice>{/if}

		<div class="stack">
			{#if data.cars === null}
				<Notice>{m.cars_load_failed()}</Notice>
				<div><Button onclick={() => invalidateAll()}>{m.action_retry()}</Button></div>
			{:else if data.cars.length === 0}
				<NoCar />
			{:else if car === null}
				<EmptyState title={m.home_choose_title()} text={m.home_choose_text()}>
					{#snippet action()}
						<Button
							variant="light"
							size="large"
							onclick={(event) => carSheet.show(event.currentTarget)}
						>
							{m.car_choose()}
						</Button>
					{/snippet}
				</EmptyState>
			{:else if canLog(car)}
				<!-- There is no API for fuel stops yet, so every car is in this state. The labelled
				     button belongs to it: with the first stop only the add button remains. -->
				<EmptyState
					title={m.home_first_stop_title()}
					text={m.home_first_stop_text({ car: car.name })}
				>
					{#snippet action()}
						<Button variant="light" size="large" href={resolve('/add')}>
							<Icon name="plus" size={20} weight={2.6} />
							{m.nav_add()}
						</Button>
					{/snippet}
				</EmptyState>
			{:else}
				<EmptyState
					title={m.home_first_stop_title()}
					text={m.home_first_stop_read_only({ car: car.name })}
				/>
			{/if}
		</div>
	</main>
{/if}
