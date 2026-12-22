<script lang="ts">
	import type { Snippet } from 'svelte';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { FormFooter } from '#lib/ui/index.ts';
	import { currencyOf, preview, type StopValues } from './form.ts';

	interface Props {
		values: StopValues;
		vehicleCurrency: string;
		/** The save button. */
		children: Snippet;
	}

	let { values, vehicleCurrency, children }: Props = $props();

	const currency = $derived(currencyOf(values) || vehicleCurrency);
	const result = $derived(preview(values, vehicleCurrency));
	const money = (value: string | null | undefined) =>
		value ? formatDecimals(value, currencyDecimals(currency)) : '–';
</script>

<!-- What follows from the typed values, as the server will calculate it. -->
<FormFooter
	main={values.price_entry === 'total'
		? {
				label: m.stop_price_per_l(),
				value: result ? formatDecimals(result.pricePerL, 3) : '–',
				unit: `${currency}/${m.unit_litre()}`
			}
		: { label: m.stop_total(), value: money(result?.pumpTotal), unit: currency }}
	side={{ label: m.stop_paid(), value: money(result?.paid), unit: currency }}
	{children}
/>
