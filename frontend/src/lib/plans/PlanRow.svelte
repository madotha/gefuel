<script lang="ts">
	import type { OdometerEstimate, Plan } from '#lib/api/client.ts';
	import { categoryIcon } from '#lib/costs/categories.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { IconSlot, StatusPill } from '#lib/ui/index.ts';
	import { openPlan } from './open.svelte.ts';
	import { isPutOff, planTitle } from './plans.ts';
	import { dayText, whenPill, whenText } from './texts.ts';

	/** A plan in a list: what, when, and how long it still takes. A tap opens its sheet. */
	interface Props {
		vehicle: string;
		plan: Plan;
		odometer: OdometerEstimate | null;
	}

	let { vehicle, plan, odometer }: Props = $props();

	// Asked anew with each loading: the app may stay open over midnight.
	const today = $derived.by(() => {
		void plan;
		return localDate();
	});
	const pill = $derived(whenPill(plan, odometer, today));
	const line = $derived(
		[
			whenText(plan, odometer, today),
			isPutOff(plan, today) && plan.snoozed_until
				? m.plan_put_off_short({ date: dayText(plan.snoozed_until, today) })
				: ''
		]
			.filter(Boolean)
			.join(' · ')
	);
</script>

<li>
	<button
		type="button"
		aria-haspopup="dialog"
		onclick={(event) => openPlan(vehicle, plan.id, event.currentTarget)}
	>
		<span class="icon"><IconSlot name={categoryIcon(plan.category)} /></span>
		<span class="text">
			<span class="title">{planTitle(plan)}</span>
			<span class="line">{line}</span>
		</span>
		{#if pill}<span class="pill-place">
				<StatusPill kind={pill.kind}>{pill.text}</StatusPill>
			</span>{/if}
	</button>
</li>

<style>
	li {
		position: relative;
	}
	li:not(:first-child)::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	button {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1) var(--space-3);
		width: 100%;
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-3);
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: start;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	button:active {
		background: var(--tint);
	}
	button:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	.icon {
		display: flex;
		flex: none;
	}
	.icon > :global(span) {
		width: min(2.25rem, 12vw);
	}
	.text {
		display: flex;
		flex: 1 1 8rem;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.title {
		font-weight: 600;
	}
	.line {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.pill-place {
		display: flex;
		flex: none;
		max-width: 100%;
		margin-inline-start: auto;
	}
</style>
