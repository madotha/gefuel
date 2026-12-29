<script lang="ts">
	import { tick } from 'svelte';
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { add, canMove, focusAfter, move, moveTo, placeOf, remove, type Way } from './arrange.ts';
	import { chosenTiles, keepsOwn, otherTiles } from './board.ts';
	import { BoardChoice } from './choice.svelte.ts';
	import { RowDrag } from './drag.svelte.ts';
	import { tileHint, tileName } from './tiles.ts';
	import type { Me, TileId, Vehicle } from '#lib/api/client.ts';
	import { Button, Cell, Icon, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';

	/**
	 * Which tiles stand on the overview, and in which order: one list "On the overview" and one "More tiles". A change counts at once
	 * and is saved at once. The buttons are ordinary buttons; after a move the focus stays on the button of the moved row, and a line
	 * says where the tile is now. With a mouse a row can also be taken at its handle.
	 *
	 * The lists are those of the vehicle that is shown: its own choice when it has one, else the one for all vehicles.
	 */
	interface Props {
		me: Me;
		/** The one that is shown. Another one needs another instance ({#key}). */
		vehicle: Vehicle | null;
		vehicles: Vehicle[];
	}

	let { me, vehicle, vehicles }: Props = $props();

	const id = $props.id();
	const choice = new BoardChoice(
		() => me,
		() => vehicle
	);
	const list = $derived(choice.list);
	const others = $derived(otherTiles(list));
	/** With one vehicle there is nothing to tell apart, unless it has a choice of its own from the time of a second one. */
	const canDiffer = $derived(
		vehicle !== null && keepsOwn(vehicle) && (vehicles.length > 1 || choice.own !== null)
	);
	const differing = $derived(
		vehicles
			.filter((other) => other.id !== vehicle?.id && chosenTiles(other) !== null)
			.map(({ name }) => name)
	);
	/**
	 * The vehicle's choice that was switched off last: it can be taken back while this page is open. It is kept when it is taken back, because
	 * that may fail; the next one that is switched off takes its place.
	 */
	let ended = $state.raw<TileId[] | null>(null);
	/** Choosing needs the server. */
	const offline = $derived(page.data.offline === true);
	/** What was done last, in words, for the screen reader and the eye. */
	let status = $state('');

	function differ(on: boolean) {
		if (offline || on === (choice.own !== null)) return;
		if (!on) ended = choice.own;
		status = '';
		choice.setOwn(on ? list : null);
	}

	function takeBack() {
		if (offline || ended === null) return;
		choice.setOwn(ended);
	}

	let rows = $state<HTMLElement>();
	const drag = new RowDrag(
		() => rows,
		(tile, to) => {
			if (offline) return;
			const next = moveTo(list, tile, to);
			choice.set(next);
			status = placed(next, tile);
		}
	);
	/** As text: the same list read again is no other one. */
	const order = $derived(list.join());
	// What is held belongs to the list it was taken from.
	$effect(() => {
		void order;
		void offline;
		return () => drag.giveUp();
	});

	const placed = (next: TileId[], tile: TileId) =>
		m.board_place({
			tile: tileName(tile),
			place: String(placeOf(next, tile)),
			count: String(next.length)
		});

	async function change(next: TileId[], tile: TileId, button: string, said: string) {
		if (offline) return;
		choice.set(next);
		status = said;
		await tick();
		document.querySelector<HTMLElement>(`[data-tile="${tile}"] [data-do="${button}"]`)?.focus();
	}

	function shift(tile: TileId, way: Way) {
		const next = move(list, tile, way);
		void change(next, tile, focusAfter(next, tile, way), placed(next, tile));
	}

	const take = (tile: TileId) =>
		void change(remove(list, tile), tile, 'add', m.board_removed({ tile: tileName(tile) }));

	function put(tile: TileId) {
		const next = add(list, tile);
		const place = String(placeOf(next, tile));
		void change(
			next,
			tile,
			'remove',
			m.board_added({ tile: tileName(tile), place, count: String(next.length) })
		);
	}

	function reset() {
		if (offline) return;
		choice.reset();
		status =
			vehicle && choice.own !== null
				? m.board_own_reset({ vehicle: vehicle.name })
				: m.board_reset_done();
	}
</script>

<p class="intro">
	{vehicle && choice.own !== null ? m.board_intro_own({ vehicle: vehicle.name }) : m.board_intro()}
	{#if choice.own === null && differing.length > 0}
		{m.board_differing({ vehicles: differing.join(', ') })}
	{/if}
</p>
{#if offline}<Notice>{m.board_needs_connection()}</Notice>{/if}
{#if choice.failed}<Notice>{choice.failed}</Notice>{/if}
{#if vehicle && canDiffer}
	<ListGroup footer={choice.own === null ? m.board_own_starts() : m.board_own_ends()}>
		<Cell>
			<SwitchRow
				label={m.board_own({ vehicle: vehicle.name })}
				disabled={offline}
				bind:checked={() => choice.own !== null, differ}
			/>
		</Cell>
	</ListGroup>
	{#if ended !== null && choice.own === null}
		<div>
			<Notice tone="info">{m.board_own_ended({ vehicle: vehicle.name })}</Notice>
			<Button variant="tinted" disabled={offline} onclick={takeBack}>
				{m.board_own_back()}
			</Button>
		</div>
	{/if}
{/if}
{#if choice.standard}<p class="intro">{m.board_standard()}</p>{/if}

<section aria-labelledby="{id}-on">
	<h2 class="title" id="{id}-on">{m.board_on()}</h2>
	{#if list.length === 0}
		<p class="none">{m.board_none_on()}</p>
	{:else}
		<ul class={['card rows', { dragging: drag.held !== null }]} bind:this={rows}>
			{#each list as tile, index (tile)}
				<li
					data-tile={tile}
					class={{ held: drag.held?.tile === tile }}
					style:transform={drag.shift(index)}
				>
					{#if list.length > 1 && !offline}
						<!-- Only for a mouse: the buttons do the same. -->
						<span
							class="handle"
							aria-hidden="true"
							data-handle
							onpointerdown={(event) => drag.take(event, tile)}
						>
							<Icon name="grip" size={20} weight={2.6} />
						</span>
					{/if}
					<span class="name">{tileName(tile)}</span>
					<span class="buttons">
						{@render control(
							tile,
							'up',
							'up',
							m.board_up({ tile: tileName(tile) }),
							!canMove(list, tile, 'up')
						)}
						{@render control(
							tile,
							'down',
							'down',
							m.board_down({ tile: tileName(tile) }),
							!canMove(list, tile, 'down')
						)}
						{@render control(
							tile,
							'remove',
							'minus',
							m.board_remove({ tile: tileName(tile) }),
							false
						)}
					</span>
				</li>
			{/each}
		</ul>
	{/if}
</section>

<p class="status" role="status" data-status>{choice.failed ? '' : status}</p>

<section aria-labelledby="{id}-off">
	<h2 class="title" id="{id}-off">{m.board_off()}</h2>
	{#if others.length === 0}
		<p class="none">{m.board_none_off()}</p>
	{:else}
		<ul class="card rows">
			{#each others as tile (tile)}
				<li data-tile={tile}>
					<span class="name">
						{tileName(tile)}
						<span class="hint">{tileHint(tile)}</span>
					</span>
					<span class="buttons">
						{@render control(tile, 'add', 'plus', m.board_add({ tile: tileName(tile) }), false)}
					</span>
				</li>
			{/each}
		</ul>
	{/if}
</section>

<Button variant="tinted" size="large" disabled={offline} onclick={reset}>
	{m.board_reset()}
</Button>

{#snippet control(
	tile: TileId,
	action: string,
	icon: 'up' | 'down' | 'minus' | 'plus',
	label: string,
	disabled: boolean
)}
	<button
		type="button"
		class="round"
		data-do={action}
		aria-label={label}
		disabled={disabled || offline}
		onclick={() => {
			if (action === 'up' || action === 'down') shift(tile, action);
			else if (action === 'remove') take(tile);
			else put(tile);
		}}
	>
		<Icon name={icon} size={20} weight={2.4} />
	</button>
{/snippet}

<style>
	.intro,
	.none {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.title {
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		font-weight: 600;
		text-transform: uppercase;
		color: var(--text-secondary);
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		overflow: hidden;
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-height: 3.5rem;
		padding: var(--space-1) var(--space-2) var(--space-1) var(--space-4);
	}
	li + li {
		border-top: 0.5px solid var(--separator);
	}
	.handle {
		display: none;
	}
	@media (hover: hover) and (pointer: fine) {
		.handle {
			display: inline-flex;
			align-items: center;
			justify-content: center;
			flex: none;
			width: 2rem;
			height: var(--tap);
			margin-left: calc(-1 * var(--space-2));
			color: var(--text-secondary);
			cursor: grab;
			user-select: none;
			-webkit-user-select: none;
		}
	}
	/* The others make room; the held one follows the pointer at once. */
	.dragging li {
		transition: transform 0.15s;
	}
	.dragging .held {
		position: relative;
		z-index: 1;
		border-radius: var(--radius-button);
		background: var(--tint);
		box-shadow: var(--shadow-card);
		transition: none;
	}
	.dragging,
	.dragging .handle {
		cursor: grabbing;
	}
	.name {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 600;
	}
	.hint {
		font-size: var(--text-footnote);
		font-weight: 400;
		color: var(--text-secondary);
	}
	.buttons {
		display: flex;
		flex: none;
		flex-wrap: wrap;
		justify-content: flex-end;
	}
	.round {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		border-radius: var(--radius-button);
		background: none;
		color: var(--accent-text);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.round:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.round:focus-visible {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
	}
	.status {
		min-height: 1.25rem;
		margin: 0;
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
