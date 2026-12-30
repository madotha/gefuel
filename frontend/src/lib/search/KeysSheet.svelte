<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, Sheet, SwitchRow } from '#lib/ui/index.ts';
	import { apple, search, shortcuts } from './search.svelte.ts';

	/** Every key the app knows, and the switch for the two shortcuts. */

	/** As printed on the key, and its name for a screen reader. */
	type Key = [print: string, name: string];
	const command: Key = apple
		? ['⌘', m.keys_name_command()]
		: [m.keys_print_ctrl(), m.keys_name_ctrl()];
	const enter: Key = ['↵', m.keys_name_enter()];
	const up: Key = ['↑', m.keys_name_up()];
	const down: Key = ['↓', m.keys_name_down()];
	const k: Key = ['K', 'K'];
	const escape: Key = ['Esc', 'Escape'];
	const space: Key = [m.keys_print_space(), m.keys_name_space()];
</script>

{#snippet line(label: string, keys: Key[], then: Key[] = [])}
	<Cell {label}>
		<span class="keys">
			{#each keys as key (key[0])}{@render cap(key)}{/each}
			{#if then.length > 0}
				<span class="then">{m.keys_then()}</span>
				{#each then as key (key[0])}{@render cap(key)}{/each}
			{/if}
		</span>
	</Cell>
{/snippet}
{#snippet cap([print, name]: Key)}
	<kbd><span aria-hidden="true">{print}</span><span class="visually-hidden">{name}</span></kbd>
{/snippet}

<Sheet
	open={search.keys}
	title={m.keys_title()}
	closeLabel={m.action_close()}
	onclose={() => (search.keys = false)}
>
	<ListGroup footer={m.keys_use_hint()}>
		<Cell><SwitchRow label={m.keys_use()} bind:checked={shortcuts.on} /></Cell>
	</ListGroup>
	{#if shortcuts.on}
		<ListGroup header={m.keys_everywhere()}>
			{@render line(m.keys_search(), [command, k])}
			{@render line(m.nav_add(), [command, k], [enter])}
			{@render line(m.keys_save(), [command, enter])}
		</ListGroup>
	{/if}
	<ListGroup header={m.keys_lists()}>
		{@render line(m.keys_row(), [up, down])}
		{@render line(m.keys_open(), [enter])}
		{@render line(m.keys_select(), [space])}
		{@render line(m.keys_close(), [escape])}
	</ListGroup>
</Sheet>

<style>
	.keys {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--space-1);
		margin-inline-start: auto;
	}
	.then {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
