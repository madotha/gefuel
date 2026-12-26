<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { RowCard } from '#lib/ui/index.ts';
	import { countryNow } from './choice.svelte.ts';
	import { directService } from './services.ts';
	import { countryName, serviceName } from './texts.ts';

	interface Props {
		/** The currency of the active vehicle; none without one. */
		currency?: string | null;
	}

	let { currency }: Props = $props();

	const guess = $derived(countryNow(currency));
	const direct = $derived(directService(guess?.country ?? null));
	// The line below the label: the service it opens, else the country whose page opens, else the call to choose.
	const line = $derived(
		direct ? serviceName(direct) : guess ? countryName(guess.country) : m.prices_nearby_choose()
	);
</script>

<!-- Both ways end in the same box, so nothing moves. -->
<RowCard
	icon="pin"
	label={m.prices_nearby()}
	{line}
	href={direct ? direct.url : resolve('/prices')}
	external={direct ? { action: m.prices_open(), opens: m.prices_opens() } : undefined}
/>
