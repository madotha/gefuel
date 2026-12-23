<script lang="ts">
	import { tick } from 'svelte';
	import type { Plate } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, desktop, Icon, ListGroup, PlateBadge } from '#lib/ui/index.ts';

	interface Props {
		plates: Plate[];
		/** The owner's controls. */
		editable: boolean;
		busy: boolean;
		onopen: (id: string | null) => void;
		/** Moves a plate to a place (0 first); the new order arrives in `plates`. */
		onmove: (plate: Plate, position: number) => Promise<void>;
	}

	let { plates, editable, busy, onopen, onmove }: Props = $props();

	/** As the server allows. */
	const MAX = 10;
	let list: HTMLElement;
	let moved = $state('');

	async function move(plate: Plate, by: -1 | 1) {
		const from = plates.indexOf(plate);
		await onmove(plate, from + by);
		await tick();
		const at = plates.findIndex((other) => other.id === plate.id);
		if (at === -1 || at === from) return;
		moved = m.vehicle_plate_moved({ plate: plate.plate, position: String(at + 1) });
		// The row went elsewhere: the focus follows it, to the other arrow at the end of the list.
		const buttons = list.querySelectorAll<HTMLButtonElement>(`[data-plate="${plate.id}"]`);
		const wanted = by === -1 ? [buttons[0], buttons[1]] : [buttons[1], buttons[0]];
		wanted.find((button) => button && !button.disabled)?.focus();
	}
</script>

{#snippet add()}
	<Button variant="tinted" onclick={() => onopen(null)}>
		<Icon name="plus" size={18} weight={2.4} />
		{m.vehicle_plate_add()}
	</Button>
{/snippet}

<div bind:this={list}>
	<ListGroup
		actions={desktop.current && editable && plates.length < MAX ? add : undefined}
		header={m.vehicle_plates()}
		footer={editable && plates.length >= MAX ? m.error_too_many_plates() : undefined}
	>
		{#each plates as plate, index (plate.id)}
			{#if editable}
				<Cell>
					<button
						type="button"
						class="plate"
						aria-label={m.vehicle_plate_edit({
							plate: plate.note ? `${plate.plate} ${plate.note}` : plate.plate
						})}
						onclick={() => onopen(plate.id)}
					>
						<PlateBadge plate={plate.plate} large whole />
						{#if plate.note}<span class="note">{plate.note}</span>{/if}
					</button>
					{#if plates.length > 1}
						<span class="arrows">
							<button
								type="button"
								data-plate={plate.id}
								aria-label={m.vehicle_plate_up({ plate: plate.plate })}
								disabled={busy || index === 0}
								onclick={() => move(plate, -1)}
							>
								<Icon name="up" size={20} weight={2.4} />
							</button>
							<button
								type="button"
								data-plate={plate.id}
								aria-label={m.vehicle_plate_down({ plate: plate.plate })}
								disabled={busy || index === plates.length - 1}
								onclick={() => move(plate, 1)}
							>
								<Icon name="down" size={20} weight={2.4} />
							</button>
						</span>
					{/if}
				</Cell>
			{:else}
				<Cell>
					<span class="plate">
						<PlateBadge plate={plate.plate} large whole />
						{#if plate.note}<span class="note">{plate.note}</span>{/if}
					</span>
				</Cell>
			{/if}
		{:else}
			<Cell label={m.vehicle_plates_none()} />
		{/each}
	</ListGroup>
	<p class="visually-hidden" role="status">{moved}</p>
	{#if !desktop.current && editable && plates.length < MAX}{@render add()}{/if}
</div>

<style>
	button {
		border: 0;
		background: transparent;
		color: var(--accent-text);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.plate {
		display: flex;
		flex: 1 1 6rem;
		flex-direction: column;
		align-items: flex-start;
		justify-content: center;
		gap: var(--space-1);
		min-width: 0;
		min-height: var(--tap);
		padding: 0;
		text-align: start;
		overflow-wrap: anywhere;
	}
	.note {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.arrows {
		display: flex;
		margin-inline-start: auto;
	}
	.arrows button {
		display: flex;
		align-items: center;
		justify-content: center;
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0;
		border-radius: var(--radius-control);
	}
	button:active:not(:disabled) {
		opacity: 0.7;
	}
	.arrows button:disabled {
		color: var(--text-secondary);
		opacity: 0.45;
		cursor: default;
	}
</style>
