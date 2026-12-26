<script lang="ts">
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import AllPlans from '#lib/plans/AllPlans.svelte';
	import { mayAdd } from '#lib/plans/offered.ts';
	import { newPlan } from '#lib/plans/open.svelte.ts';
	import SubPage from '#lib/plans/SubPage.svelte';
	import { Button, Icon } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#snippet action(vehicle: Vehicle)}
	{#if mayAdd(data.me, vehicle)}
		<Button
			variant="tinted"
			aria-haspopup="dialog"
			onclick={(event) => newPlan(vehicle.id, 'contract', event.currentTarget)}
		>
			<Icon name="plus" size={18} weight={2.6} />
			{m.contract_word()}
		</Button>
	{/if}
{/snippet}

{#if data.me}
	{const me = $derived(data.me)}
	<SubPage {me} vehicles={data.vehicles} title={m.contracts_title()} {action}>
		{#snippet content(vehicle)}<AllPlans {me} {vehicle} kind="contract" />{/snippet}
	</SubPage>
{/if}
