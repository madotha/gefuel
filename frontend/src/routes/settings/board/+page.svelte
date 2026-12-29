<script lang="ts">
	import { tick } from 'svelte';
	import { page } from '$app/state';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import {
		add,
		canMove,
		focusAfter,
		move,
		placeOf,
		remove,
		type Way
	} from '#lib/dashboard/arrange.ts';
	import { hasBoard, otherTiles } from '#lib/dashboard/board.ts';
	import { BoardChoice } from '#lib/dashboard/choice.svelte.ts';
	import { tileHint, tileName } from '#lib/dashboard/tiles.ts';
	import type { TileId } from '#lib/api/client.ts';
	import { Button, Icon, Notice, TopBar } from '#lib/ui/index.ts';

	/**
	 * Which tiles stand on the overview, and in which order: one list "On the overview" and one "More tiles". A change counts at once
	 * and is saved at once. The buttons are ordinary buttons; after a move the focus stays on the button of the moved row, and a line
	 * says where the tile is now.
	 */
	let { data } = $props();

	const id = $props.id();
	const choice = new BoardChoice(() => data.me ?? { board: { tiles: null } });
	const list = $derived(choice.list);
	const others = $derived(otherTiles(list));
	/** Choosing needs the server. */
	const offline = $derived(page.data.offline === true);
	/** What was done last, in words, for the screen reader and the eye. */
	let status = $state('');

	const back = backTo('/settings', { from: 'any', replace: true });

	async function change(next: TileId[], tile: TileId, button: string, said: string) {
		if (offline) return;
		choice.set(next);
		status = said;
		await tick();
		document.querySelector<HTMLElement>(`[data-tile="${tile}"] [data-do="${button}"]`)?.focus();
	}

	function shift(tile: TileId, way: Way) {
		const next = move(list, tile, way);
		const place = String(placeOf(next, tile));
		void change(
			next,
			tile,
			focusAfter(next, tile, way),
			m.board_place({ tile: tileName(tile), place, count: String(next.length) })
		);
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
		status = m.board_reset_done();
	}
</script>

{#if data.me}
	<main class="page stack">
		<TopBar title={m.board_title()} onback={back} backLabel={m.action_back()} section />
		{#if !hasBoard(data.me)}
			<!-- The app is newer than the server for a while after a way back. -->
			<Notice>{m.board_needs_server()}</Notice>
		{:else}
			<p class="intro">{m.board_intro()}</p>
			{#if offline}<Notice>{m.board_needs_connection()}</Notice>{/if}
			{#if choice.failed}<Notice>{m.board_failed()}</Notice>{/if}
			{#if choice.standard}<p class="intro">{m.board_standard()}</p>{/if}

			<section aria-labelledby="{id}-on">
				<h2 class="title" id="{id}-on">{m.board_on()}</h2>
				{#if list.length === 0}
					<p class="none">{m.board_none_on()}</p>
				{:else}
					<ul class="card rows">
						{#each list as tile (tile)}
							<li data-tile={tile}>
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
									{@render control(
										tile,
										'add',
										'plus',
										m.board_add({ tile: tileName(tile) }),
										false
									)}
								</span>
							</li>
						{/each}
					</ul>
				{/if}
			</section>

			<Button variant="tinted" size="large" disabled={offline} onclick={reset}>
				{m.board_reset()}
			</Button>
		{/if}
	</main>
{/if}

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
