<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Avatar, Icon } from '#lib/ui/index.ts';
	import { initials, type Person } from './people.ts';
	import RolePill from './RolePill.svelte';

	interface Props {
		person: Person;
		/** Only for the owner, on the others: opens what can be changed. */
		onclick?: (event: MouseEvent & { currentTarget: HTMLElement }) => void;
	}

	let { person, onclick }: Props = $props();
</script>

{#snippet content()}
	<Avatar text={initials(person.name)} />
	<span class="name">
		{person.name}
		{#if person.you}<span class="you">{m.sharing_you()}</span>{/if}
	</span>
	<RolePill role={person.role} />
{/snippet}

<li>
	{#if onclick}
		<button type="button" class="row" aria-haspopup="dialog" {onclick}>
			{@render content()}
			<span class="chevron"><Icon name="right" size={16} weight={2.4} /></span>
		</button>
	{:else}
		<div class="row">{@render content()}</div>
	{/if}
</li>

<style>
	li {
		position: relative;
	}
	/* The same hairline as between the cells of a list group. */
	li:not(:first-child)::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1) var(--space-3);
		width: 100%;
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-4);
	}
	button {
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
	.name {
		flex: 1 1 6rem;
		min-width: 0;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.you {
		font-weight: 400;
		color: var(--text-secondary);
	}
	.chevron {
		display: flex;
		color: var(--text-secondary);
	}
</style>
