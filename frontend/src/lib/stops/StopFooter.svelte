<script lang="ts">
	import type { Snippet } from 'svelte';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { formatConsumption } from '#lib/history/stops.ts';
	import { FormFooter } from '#lib/ui/index.ts';
	import { currencyOf, isFreeStop, preview, type StopValues } from './form.ts';

	interface Props {
		values: StopValues;
		vehicleCurrency: string;
		/** L/100 km once it can be calculated; its place is left out before. */
		consumption?: string | null;
		/** The save button. */
		children: Snippet;
	}

	let { values, vehicleCurrency, consumption = null, children }: Props = $props();

	const currency = $derived(currencyOf(values) || vehicleCurrency);
	const result = $derived(preview(values, vehicleCurrency));
	const free = $derived(isFreeStop(values));
	const money = (value: string | null | undefined) =>
		value ? formatDecimals(value, currencyDecimals(currency)) : '–';
</script>

<!-- What follows from the typed values, as the server will calculate it. -->
<FormFooter
	main={values.price_entry === 'total'
		? {
				label: m.stop_price_per_l(),
				value: result && !free ? formatDecimals(result.pricePerL, 3) : '–',
				unit: `${currency}/${m.unit_litre()}`
			}
		: { label: m.detail_pump_total(), value: money(result?.pumpTotal), unit: currency }}
	middle={consumption === null
		? undefined
		: {
				label: m.detail_consumption(),
				value: formatConsumption(consumption),
				unit: 'L/100 km'
			}}
	side={free
		? { label: m.stop_paid(), value: m.stop_free() }
		: { label: m.stop_paid(), value: money(result?.paid), unit: currency }}
	{children}
/>
