<script lang="ts">
	import { page } from '$app/state';
	import type { Me, TileId, Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, SwitchRow } from '#lib/ui/index.ts';
	import { add, placeOf, remove } from './arrange.ts';
	import { hasBoard, tilesOfPage } from './board.ts';
	import { BoardChoice } from './choice.svelte.ts';
	import { tileName } from './tiles.ts';

	/**
	 * "Show on the overview" at the end of a statistic: one switch for each tile that opens this page, in their own list when there are
	 * several (the page of the fuel costs has four). It changes the list that counts for this vehicle. A switch counts at once and is saved at once, like the list of tiles; a tile that
	 * is switched on goes to the end of the overview.
	 */
	interface Props {
		me: Me;
		vehicle: Vehicle;
		/** The page's address, e.g. `/stats/price`. */
		path: string;
	}

	let { me, vehicle, path }: Props = $props();

	const choice = new BoardChoice(
		() => me,
		() => vehicle
	);
	const tiles = $derived(tilesOfPage(path));
	/** Choosing needs the server. */
	const offline = $derived(page.data.offline === true);
	/** Below the switches: what went wrong, else what is not as everybody expects. */
	const note = $derived(
		choice.failed ||
			[
				choice.own !== null && m.board_own_only({ vehicle: vehicle.name }),
				offline && m.board_needs_connection()
			]
				.filter(Boolean)
				.join(' ')
	);
	let status = $state('');
	const id = $props.id();

	function choose(tile: TileId, on: boolean) {
		const list = choice.list;
		if (list.includes(tile) === on) return;
		const next = on ? add(list, tile) : remove(list, tile);
		choice.set(next);
		status = on
			? m.board_added({
					tile: tileName(tile),
					place: String(placeOf(next, tile)),
					count: String(next.length)
				})
			: m.board_removed({ tile: tileName(tile) });
	}
</script>

<!-- A server that has no tiles has no overview to choose. -->
{#if hasBoard(me) && tiles.length > 0}
	<div
		class="switches"
		role={tiles.length > 1 ? 'group' : undefined}
		aria-labelledby={tiles.length > 1 ? `${id}-title` : undefined}
	>
		{#if tiles.length > 1}<h2 class="title" id="{id}-title">{m.board_switch()}</h2>{/if}
		<ListGroup id="board-switch" footer={note}>
			{#each tiles as tile (tile)}
				<Cell>
					<SwitchRow
						label={tiles.length > 1 ? tileName(tile) : m.board_switch()}
						hint={tiles.length > 1 ? undefined : tileName(tile)}
						disabled={offline}
						bind:checked={() => choice.list.includes(tile), (on) => choose(tile, on)}
					/>
				</Cell>
			{/each}
		</ListGroup>
	</div>
	<p class="visually-hidden" role="status">{choice.failed ? '' : status}</p>
{/if}

<style>
	.title {
		margin: var(--space-5) 0 calc(-1 * var(--space-4));
		padding-inline: var(--space-1);
		font-size: var(--text-callout);
		font-weight: 700;
		overflow-wrap: anywhere;
	}
</style>
