<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type Me } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';

	/** Whether the app offers this person costs besides fuel. It counts at once; what is there stays, and an admin's "off" leaves nothing to choose. */
	let { me }: { me: Me } = $props();

	/** As tapped, until the account has it. */
	let ahead = $state<boolean | null>(null);
	let message = $state('');
	let notice = $state('');
	const on = $derived(ahead ?? !me.costs_hidden);

	async function choose(next: boolean) {
		if (ahead !== null) return;
		ahead = next;
		message = notice = '';
		try {
			await api.setCostsHidden(!next);
			await refreshAll();
			notice = m.sharing_switch_saved();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else message = failureMessage(failure);
		} finally {
			ahead = null;
		}
	}
</script>

{#if me.costs_enabled}
	<ListGroup id="costs">
		<Cell>
			<SwitchRow
				label={m.costs_offer()}
				hint={m.costs_offer_hint()}
				bind:checked={() => on, (next) => void choose(next)}
			/>
		</Cell>
	</ListGroup>
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if message}<Notice>{message}</Notice>{/if}
{/if}
