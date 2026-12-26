<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Me } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { formatDecimal } from '#lib/calc/index.ts';
	import { checkKm } from '#lib/costs/form.ts';
	import { costsOffered } from '#lib/costs/offered.ts';
	import { editableNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, NumberInput } from '#lib/ui/index.ts';
	import { planFieldTexts } from './answers.ts';
	import { deviceZone } from './zone.ts';

	/**
	 * How early the app reminds this person, where a plan says nothing of its own. Empty: the app's default. The time zone is only shown: it is
	 * the device's.
	 */
	let { me }: { me: Me } = $props();

	const text = (value: string | number | null | undefined) =>
		value == null ? '' : editableNumber(String(value));
	let days = $state(untrack(() => text(me.lead_days)));
	let km = $state(untrack(() => text(me.lead_km)));
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');
	let errors = $state.raw<Record<string, string>>({});

	const zone = $derived(deviceZone() ?? me.time_zone ?? 'UTC');

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		message = notice = '';
		const wrong: Record<string, string> = {};
		const typed = days.trim();
		if (typed !== '' && !/^\d{1,4}$/.test(typed)) wrong.lead_days = 'invalid_number';
		else if (Number(typed) > 366) wrong.lead_days = 'out_of_range';
		const distance = checkKm(km);
		if (distance.error) wrong.lead_km = distance.error;
		errors = planFieldTexts(wrong);
		if (Object.keys(wrong).length > 0) return;
		busy = true;
		try {
			const saved = await api.setLead({
				lead_days: typed === '' ? null : Number(typed),
				lead_km: distance.value && formatDecimal(distance.value)
			});
			days = text(saved.lead_days);
			km = text(saved.lead_km);
			notice = m.sharing_switch_saved();
			await refreshAll();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			errors = planFieldTexts(fieldErrors(failure));
			message = failureMessage(failure);
		} finally {
			busy = false;
		}
	}
</script>

{#if costsOffered(me)}
	<form novalidate onsubmit={save}>
		<ListGroup id="reminders" header={m.reminders_title()} footer={m.reminders_hint()}>
			<Cell icon="calendar" label={m.plans_title()} href={resolve('/costs/plans')} />
			<Cell>
				<NumberInput
					label={m.reminders_days()}
					unit={m.plan_days()}
					mode="numeric"
					decimals={0}
					enterkeyhint="done"
					bind:value={days}
					hint={m.reminders_days_hint()}
					error={errors.lead_days}
				/>
			</Cell>
			<Cell>
				<NumberInput
					label={m.reminders_km()}
					unit="km"
					mode="numeric"
					decimals={3}
					enterkeyhint="done"
					bind:value={km}
					hint={m.reminders_km_hint()}
					error={errors.lead_km}
				/>
			</Cell>
			<Cell label={m.reminders_zone()} hint={m.reminders_zone_hint()} value={zone} />
		</ListGroup>
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.reminders_save()}</Button>
		</div>
	</form>
{/if}

<style>
	.actions {
		margin-bottom: var(--space-4);
	}
</style>
