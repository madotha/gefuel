<script lang="ts">
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import { Button, Sheet } from '#lib/ui/index.ts';

	/** Fuel stops and costs have different columns, so they are two files: which one is asked where both are meant. */
	type What = 'selected' | 'matching';
	interface Props {
		onchoose: (what: What, costs: boolean) => void;
	}

	let { onchoose }: Props = $props();

	let opener = $state<HTMLElement | null>(null);
	/** What happens once the sheet is closed. */
	let then: (() => void) | null = null;
	let closing = false;

	export function ask(what: What): void {
		opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		void pushState('', { ...page.state, csv: what });
	}

	$effect(() => {
		const open = page.state.csv !== undefined;
		untrack(() => {
			if (open) return;
			closing = false;
			const next = then;
			then = null;
			next?.();
		});
	});

	function close(next: (() => void) | null = null) {
		// Escape and a tap at the same time must not go back twice.
		if (closing) return;
		closing = true;
		then = next;
		history.back();
	}

	function choose(costs: boolean) {
		const what = page.state.csv;
		if (what) close(() => onchoose(what, costs));
	}
</script>

<Sheet
	open={page.state.csv !== undefined}
	title={m.csv_title()}
	closeLabel={m.action_close()}
	onclose={() => close()}
	returnFocus={opener}
>
	<p>{m.csv_text()}</p>
	<Button size="large" onclick={() => choose(false)}>{m.export_csv_hint_short()}</Button>
	<Button size="large" onclick={() => choose(true)}>{m.nav_costs()}</Button>
	<Button variant="tinted" size="large" onclick={() => close()}>{m.action_cancel()}</Button>
</Sheet>
