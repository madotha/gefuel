<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';

	/** One's own reminders for a vehicle: on for the owner, off for everybody else, until chosen. It counts at once. */
	let { vehicle }: { vehicle: Vehicle } = $props();

	/** As tapped, until the server has it. */
	let ahead = $state<boolean | null>(null);
	let message = $state('');
	let notice = $state('');

	async function choose(next: boolean) {
		if (ahead !== null) return;
		ahead = next;
		message = notice = '';
		try {
			await api.setReminders(vehicle.id, next);
			await refreshAll();
			notice = m.sharing_switch_saved();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else message = failureMessage(failure);
			// No longer shared: the page says so.
			if (failure.kind === 'problem' && failure.status === 404) await refreshAll();
		} finally {
			ahead = null;
		}
	}
</script>

<ListGroup id="reminders" header={m.reminders_title()}>
	<Cell>
		<SwitchRow
			label={m.reminders_switch()}
			hint={m.reminders_switch_hint()}
			bind:checked={() => ahead ?? vehicle.reminders, (next) => void choose(next)}
		/>
	</Cell>
</ListGroup>
{#if notice}<Notice tone="info">{notice}</Notice>{/if}
{#if message}<Notice>{message}</Notice>{/if}
