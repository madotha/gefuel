<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, locales, setLocale } from '#lib/paraglide/runtime.js';
	import { AddButton, Button, Cell, ListGroup, NumberInput, TopBar } from '#lib/ui/index.ts';

	// Placeholder values: real data arrives with the API (no API calls in this step).
	let litres = $state('');
	let price = $state('');
</script>

<main>
	<TopBar title={m.home_title()} carName={m.home_example_car()}>
		{#snippet actions()}
			{#each locales as locale (locale)}
				<Button
					variant="plain"
					aria-pressed={getLocale() === locale}
					lang={locale}
					onclick={() => setLocale(locale)}
				>
					{locale.toUpperCase()}
				</Button>
			{/each}
		{/snippet}
	</TopBar>

	<ListGroup header={m.home_last_stop_title()}>
		<Cell label={m.home_days_since_label()} value={m.unit_days({ count: 12 })} />
		<Cell label={m.home_price_label()} value="CHF 61.50" />
		<Cell label={m.home_litres_label()} value={m.unit_litres({ value: '40.0' })} />
	</ListGroup>

	<ListGroup header={m.fuel_stop_new()} footer={m.home_demo_note()}>
		<Cell>
			<NumberInput label={m.fuel_stop_litres()} bind:value={litres} unit="l" />
		</Cell>
		<Cell>
			<NumberInput label={m.fuel_stop_price_total()} bind:value={price} unit="CHF" />
		</Cell>
	</ListGroup>

	<Button type="button">{m.fuel_stop_save()}</Button>
</main>

<AddButton label={m.fuel_stop_new()} />

<style>
	main {
		max-width: var(--content-max);
		margin-inline: auto;
		padding: 0 max(var(--space-4), var(--safe-left)) calc(6rem + var(--safe-bottom));
	}
</style>
