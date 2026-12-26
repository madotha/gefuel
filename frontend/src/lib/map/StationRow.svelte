<script lang="ts">
	import { Icon } from '#lib/ui/index.ts';

	/** A station or a place in a list. The vehicle's own ones are told by their shape, as on the map. */
	interface Props {
		kind: 'own' | 'other' | 'place';
		name: string;
		/** Below the name; empty ones are left out. */
		lines?: (string | null)[];
		/** At the end, e.g. the distance; without it an arrow, unless the row answers a question. */
		end?: string;
		answer?: boolean;
		/** It is open beside the list. */
		current?: boolean;
		onclick: (event: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
	}

	let { kind, name, lines = [], end, answer = false, current = false, onclick }: Props = $props();
</script>

<li>
	<button type="button" class={{ current }} aria-current={current || undefined} {onclick}>
		{#if kind === 'place'}
			<Icon name="pin" size={22} />
		{:else}
			<span class={['shape', { own: kind === 'own' }]}>
				<Icon name={kind === 'own' ? 'check' : 'fuel'} size={16} weight={kind === 'own' ? 3 : 2} />
			</span>
		{/if}
		<span class="words">
			<span class="name">{name}</span>
			{#each lines.filter(Boolean) as line, index (index)}<span class="meta">{line}</span>{/each}
		</span>
		{#if end}
			<span class="end">{end}</span>
		{:else if !answer}
			<Icon name="right" size={16} weight={2.4} />
		{/if}
	</button>
</li>

<style>
	li:not(:first-child) {
		border-top: 0.5px solid var(--separator);
	}
	button {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		width: 100%;
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-3);
		border: 0;
		background: none;
		color: var(--text);
		text-align: start;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	button:active,
	.current {
		background: var(--tint);
	}
	button:focus-visible {
		outline-offset: -3px;
	}
	button > :global(svg) {
		flex: none;
		color: var(--text-secondary);
	}
	.words {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 600;
	}
	.meta {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		overflow-wrap: anywhere;
	}
	.end {
		flex: none;
		font-family: var(--font-number);
		font-size: var(--text-callout);
		font-weight: 700;
		white-space: nowrap;
	}
	/* The vehicle's own ones have the form of a drop, the others that of a sign: not the colour alone. */
	.shape {
		display: grid;
		flex: none;
		place-items: center;
		width: 1.75rem;
		height: 1.75rem;
		border: 2px solid var(--text);
		border-radius: 0.375rem;
		background: var(--surface);
	}
	.own {
		border-color: var(--accent);
		border-radius: 50% 50% 50% 0;
		background: var(--accent);
		color: var(--on-accent);
		transform: rotate(-45deg);
	}
	.own > :global(svg) {
		transform: rotate(45deg);
	}
</style>
