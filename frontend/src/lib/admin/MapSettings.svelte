<script lang="ts">
	import { onMount } from 'svelte';
	import { api, type InstanceSettings, type MapPicture } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { reloadFresh } from '#lib/pwa/shell.ts';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, ListGroup, Notice } from '#lib/ui/index.ts';
	import MapChoice from './MapChoice.svelte';
	import MapCountries from './MapCountries.svelte';

	/** Where the map's picture comes from, and the countries of the own map. */

	let saved = $state.raw<InstanceSettings | null>(null);
	let picture = $state<MapPicture>('none');
	let notice = $state('');
	const loading = new ServerAction();
	const action = new ServerAction();

	const names: Record<MapPicture, () => string> = {
		none: m.admin_map_none,
		own: m.admin_map_own,
		osm: m.admin_map_osm
	};
	const hints: Record<MapPicture, () => string> = {
		none: m.admin_map_none_hint,
		own: m.admin_map_own_hint,
		osm: m.admin_map_osm_hint
	};

	const load = () =>
		loading.run(async () => {
			saved = await api.instanceSettings();
			picture = saved.map_picture;
		});
	onMount(load);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		notice = '';
		await action.run(async () => {
			// The rest of the settings is sent back as it is now.
			const now = await api.instanceSettings();
			const { instance_name, default_language, default_currency } = now;
			saved = await api.updateInstanceSettings({
				instance_name,
				default_language,
				default_currency,
				map_picture: picture
			});
			// Whether the browser may ask OpenStreetMap is decided when the page is loaded.
			if ((now.map_picture === 'osm') !== (saved.map_picture === 'osm')) await reloadFresh();
			else notice = m.admin_map_saved();
		});
	}
</script>

{#if saved?.map_picture_fixed}
	<ListGroup
		id="map-picture"
		header={m.admin_map_header()}
		footer={`${m.admin_map_fixed()} ${m.admin_map_hint()}`}
	>
		<Cell icon="lock" label={names[saved.map_picture]()} hint={hints[saved.map_picture]()} />
	</ListGroup>
{:else if saved}
	<form onsubmit={save}>
		<MapChoice bind:picture header={m.admin_map_header()} footer={m.admin_map_hint()} />
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if action.message}<Notice>{action.message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={action.busy}>{m.admin_map_save()}</Button>
		</div>
	</form>
{/if}
{#if saved?.map_picture === 'own'}<MapCountries />{/if}
{#if loading.message}
	<Notice>{loading.message}</Notice>
	<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>
{/if}
