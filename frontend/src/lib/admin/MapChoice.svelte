<script lang="ts">
	import type { MapPicture } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup } from '#lib/ui/index.ts';

	/** Where the map's picture comes from, with what each choice means: in the administration and in the setup. */
	interface Props {
		picture: MapPicture;
		header?: string;
		footer?: string;
	}

	let { picture = $bindable(), header, footer }: Props = $props();

	const id = $props.id();
	const options: { value: MapPicture; label: () => string; hint: () => string }[] = [
		{ value: 'none', label: m.admin_map_none, hint: m.admin_map_none_hint },
		{ value: 'own', label: m.admin_map_own, hint: m.admin_map_own_hint },
		{ value: 'osm', label: m.admin_map_osm, hint: m.admin_map_osm_hint }
	];
</script>

<div role="radiogroup" aria-label={m.admin_map_header()}>
	<ListGroup id="map-picture" {header} {footer}>
		{#each options as { value, label, hint } (value)}
			<Cell>
				<label>
					<input
						type="radio"
						name="{id}-picture"
						{value}
						aria-labelledby="{id}-{value}-name"
						aria-describedby="{id}-{value}"
						bind:group={picture}
					/>
					<span class="words">
						<span id="{id}-{value}-name">{label()}</span>
						<span class="hint" id="{id}-{value}">{hint()}</span>
					</span>
				</label>
			</Cell>
		{/each}
	</ListGroup>
</div>

<style>
	label {
		display: flex;
		align-items: flex-start;
		gap: var(--space-3);
		width: 100%;
		min-height: var(--tap);
		padding-block: var(--space-1);
		cursor: pointer;
	}
	input {
		flex: none;
		width: 1.375rem;
		height: 1.375rem;
		margin: 0;
		accent-color: var(--accent-text);
	}
	.words {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.hint {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
