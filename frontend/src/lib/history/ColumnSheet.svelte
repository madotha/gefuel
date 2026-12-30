<script lang="ts">
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import { Button, Cell, ListGroup, Notice, Sheet, SwitchRow } from '#lib/ui/index.ts';
	import { allColumns, columnsFor, type Choice, type ColumnId } from './columns.ts';

	/** Which columns the table has. Each switch counts at once, and the table beside the sheet shows it. */
	interface Props {
		choice: Choice;
		message: string;
		onchoose: (key: ColumnId, on: boolean) => void;
		/** Columns and widths as they were at first. */
		onreset: () => void;
	}

	let { choice, message, onchoose, onreset }: Props = $props();

	let opener = $state<HTMLElement | null>(null);
	let closing = false;

	export function show(): void {
		opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		closing = false;
		void pushState('', { ...page.state, columns: true });
	}

	function close() {
		// Escape and a tap at the same time must not go back twice.
		if (closing) return;
		closing = true;
		history.back();
	}

	const on = $derived(columnsFor('fuel', false, choice).map(({ key }) => key));
</script>

<Sheet
	open={page.state.columns === true}
	title={m.columns_title()}
	closeLabel={m.action_close()}
	onclose={close}
	returnFocus={opener}
	beside
>
	<p>{m.columns_text()}</p>
	{#if message}<Notice>{message}</Notice>{/if}
	<ListGroup footer={m.columns_widths()}>
		{#each allColumns as { key, title } (key)}
			{#if key !== 'day'}
				<Cell>
					<SwitchRow
						label={title()}
						bind:checked={() => on.includes(key), (checked) => onchoose(key, checked)}
					/>
				</Cell>
			{/if}
		{/each}
	</ListGroup>
	<Button variant="tinted" size="large" onclick={onreset}>{m.fields_reset()}</Button>
</Sheet>
