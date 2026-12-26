<script lang="ts">
	import type { Plan } from '#lib/api/client.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, TextField } from '#lib/ui/index.ts';
	import { addDays, addMonths, daysUntil } from './dates.ts';
	import { isPutOff } from './plans.ts';
	import { dayText } from './texts.ts';

	/** "Remind me later", for oneself: the plan stays due, and nobody else notices. */
	interface Props {
		plan: Plan;
		busy: boolean;
		message: string;
		onchoose: (until: string) => void;
	}

	let { plan, busy, message, onchoose }: Props = $props();

	const today = localDate();
	/** The server allows a year. */
	const last = addDays(today, 365);
	let date = $state('');
	let wrong = $state(false);

	const choices = [
		{ label: m.plan_later_week(), until: addDays(today, 7) },
		{ label: m.plan_later_two_weeks(), until: addDays(today, 14) },
		{ label: m.plan_later_month(), until: addMonths(today, 1) ?? addDays(today, 30) }
	];

	function submit(event: SubmitEvent) {
		event.preventDefault();
		wrong = date === '' || daysUntil(date, today) < 1 || date > last;
		if (!wrong) onchoose(date);
	}
</script>

<p>{m.plan_later_text()}</p>
{#if isPutOff(plan, today) && plan.snoozed_until}
	<p>{m.plan_put_off({ date: dayText(plan.snoozed_until, today) })}</p>
{/if}
<ListGroup>
	{#each choices as { label, until } (until)}
		<Cell
			{label}
			value={dayText(until, today)}
			onclick={() => {
				if (!busy) onchoose(until);
			}}
		/>
	{/each}
</ListGroup>
<form novalidate onsubmit={submit}>
	<ListGroup>
		<Cell>
			<TextField
				label={m.plan_later_date()}
				type="date"
				min={addDays(today, 1)}
				max={last}
				bind:value={date}
				error={wrong ? m.plan_later_range() : undefined}
			/>
		</Cell>
	</ListGroup>
	{#if message}<Notice>{message}</Notice>{/if}
	<Button type="submit" variant="tinted" size="large" disabled={busy}>
		{m.plan_later_until()}
	</Button>
</form>

<style>
	p {
		color: var(--text-secondary);
	}
	form {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	form :global(section),
	p + :global(section) {
		margin-block: 0;
	}
</style>
