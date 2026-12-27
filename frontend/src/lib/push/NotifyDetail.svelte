<script lang="ts">
	import { refreshAll } from '$app/navigation';
	import { api, type Me } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Cell, Notice, SwitchRow } from '#lib/ui/index.ts';

	/** What a reminder says outside of the app, on every way it takes: only that something is due, or what. */
	let { me }: { me: Me } = $props();

	/** As tapped, until it is done. */
	let ahead = $state<boolean | null>(null);
	const action = new ServerAction();
	const detail = $derived(ahead ?? me.notify_detail === 'detail');

	async function choose(next: boolean) {
		ahead = next;
		await action.run(async () => {
			await api.setNotifyDetail(next ? 'detail' : 'hint');
			await refreshAll();
		});
		ahead = null;
	}
</script>

<Cell>
	<SwitchRow
		label={m.push_detail()}
		hint={detail ? m.push_detail_on() : m.push_detail_off()}
		disabled={action.busy}
		bind:checked={() => detail, (next) => void choose(next)}
	/>
	{#if action.message}<Notice>{action.message}</Notice>{/if}
</Cell>
