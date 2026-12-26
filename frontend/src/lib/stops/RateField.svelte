<script lang="ts">
	import { page } from '$app/state';
	import { api, type ExchangeRate } from '#lib/api/client.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDate, formatDecimals } from '#lib/number.ts';
	import { savedRate, saveRate } from '#lib/offline/cache.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, NumberInput } from '#lib/ui/index.ts';
	import { currencyOf } from './form.ts';
	import {
		isApproximate,
		newerRateDay,
		rateHint,
		rateInUse,
		type KeptRate,
		type RateLookup,
		type RateValues
	} from './rate.ts';

	/**
	 * The exchange rate of a stop or a cost in another currency than its vehicle's. It may stay empty where the server finds the
	 * ECB's rate; the text below says which rate counts and of which day, or why one has to be typed.
	 */
	interface Props {
		values: RateValues;
		vehicleCurrency: string;
		/** The date the rate is for, `YYYY-MM-DD`. */
		day: string;
		/** The amount in the vehicle's currency with this rate; null: not known yet. */
		converted: (rate: string) => string | null | undefined;
		/** Editing: the rate as it is stored. */
		kept?: KeptRate | null;
		error?: string;
	}

	let {
		values = $bindable(),
		vehicleCurrency,
		day,
		converted,
		kept = null,
		error
	}: Props = $props();

	/** So the server is not asked at every key and turn of the date. */
	const WAIT_MS = 300;
	/** The server is fetching the rates of older days: the answer is there soon. */
	const AGAIN_MS = 3000;

	let lookup = $state.raw<RateLookup>('idle');
	const from = $derived(currencyOf(values));

	const user = $derived(page.data.me?.id as string | undefined);

	async function ask(currency: string, vehicle: string, date: string): Promise<RateLookup> {
		let answer: ExchangeRate;
		try {
			answer = await api.exchangeRate(currency, vehicle, date);
		} catch {
			// A currency or date the server refuses is said when saving, at its own field.
			const last = user === undefined ? null : await savedRate(user, currency, vehicle);
			if (last === null) return 'failed';
			// Without automatic rates there is none later either.
			return last.reason === 'off' ? last : last.rate ? { last } : 'failed';
		}
		// "Not now" is no reason to forget the last rate.
		const passing = answer.reason === 'loading' || answer.reason === 'unavailable';
		if (user !== undefined && !passing) void saveRate(user, currency, vehicle, answer);
		return answer;
	}

	$effect(() => {
		const [currency, vehicle, date] = [from, vehicleCurrency, day];
		if (currency.length !== 3 || date === '') {
			lookup = 'idle';
			return;
		}
		lookup = 'asking';
		let current = true;
		let timer: ReturnType<typeof setTimeout>;
		const look = async () => {
			const answer = await ask(currency, vehicle, date);
			if (!current) return;
			lookup = answer;
			if (typeof answer === 'object' && 'reason' in answer && answer.reason === 'loading') {
				timer = setTimeout(look, AGAIN_MS);
			}
		};
		timer = setTimeout(look, WAIT_MS);
		return () => {
			current = false;
			clearTimeout(timer);
		};
	});

	const paid = $derived(converted(rateInUse(values, kept, lookup) ?? ''));
	const other = $derived(newerRateDay(values, kept, lookup));
</script>

<div class="rate">
	<NumberInput
		label={m.stop_fx_rate({ from, to: vehicleCurrency })}
		decimals={8}
		enterkeyhint="done"
		bind:value={values.fx_rate}
		hint={rateHint(values, kept, lookup)}
		note={paid
			? (isApproximate(values, kept, lookup) ? m.stop_fx_paid_about : m.stop_fx_paid)({
					amount: formatDecimals(paid, currencyDecimals(vehicleCurrency)),
					currency: vehicleCurrency
				})
			: undefined}
		{error}
	/>
	{#if other}
		<Button variant="tinted" onclick={() => (values.fx_refresh = true)}>
			{m.stop_fx_take({ date: formatDate(other) })}
		</Button>
	{/if}
</div>

<style>
	.rate {
		display: flex;
		flex: 1;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--space-2);
		min-width: 0;
	}
	.rate > :global(.field) {
		width: 100%;
	}
</style>
