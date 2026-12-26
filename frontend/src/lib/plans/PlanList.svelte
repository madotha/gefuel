<script lang="ts">
	import type { OdometerEstimate, Plan } from '#lib/api/client.ts';
	import PlanRow from './PlanRow.svelte';

	/** Rows of plans in one card. */
	interface Props {
		vehicle: string;
		plans: Plan[];
		odometer: OdometerEstimate | null;
		/** The ID of the heading. */
		labelledby?: string;
	}

	let { vehicle, plans, odometer, labelledby }: Props = $props();
</script>

<ul aria-labelledby={labelledby}>
	{#each plans as plan (plan.id)}<PlanRow {vehicle} {plan} {odometer} />{/each}
</ul>

<style>
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
</style>
