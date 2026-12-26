<script lang="ts">
	import type { Point } from '#lib/map/spots.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { copyText } from '#lib/prices/copy.ts';
	import { thisDevice } from '#lib/pwa/device.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Cell, ListGroup, Sheet } from '#lib/ui/index.ts';
	import { remembered } from './remembered.svelte.ts';
	import { appsOf, routeTo } from './routes.ts';
	import { appName } from './texts.ts';

	/** Which map app guides to the station: asked once per device. The links are ordinary ones, a tap opens the app at once. */
	interface Props {
		open: boolean;
		at: Point;
		onclose: () => void;
	}

	let { open, at, onclose }: Props = $props();

	const apps = appsOf(thisDevice());

	async function copy() {
		const ok = await copyText(`${at.lat}, ${at.lon}`);
		toast.show({ text: ok ? m.finder_copied() : m.finder_copy_failed() });
		onclose();
	}
</script>

<Sheet {open} title={m.finder_route_with()} closeLabel={m.action_close()} {onclose}>
	<p>{m.finder_route_text()}</p>
	<ListGroup footer={m.finder_route_remembered()}>
		{#each apps as app (app)}
			<Cell
				icon={app === 'other' ? 'map' : 'pin'}
				label={appName(app)}
				hint={app === 'other' ? m.finder_app_other_hint() : undefined}
				href={routeTo(app, at)}
				external={m.finder_opens_app()}
				onfollow={() => {
					remembered.app = app;
					onclose();
				}}
			/>
		{/each}
		<Cell icon="copy" label={m.finder_copy()} onclick={copy} />
	</ListGroup>
</Sheet>
