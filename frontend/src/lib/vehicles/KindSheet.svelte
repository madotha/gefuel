<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { PictureChoice, Sheet } from '#lib/ui/index.ts';
	import { kindSheet } from './sheet.svelte.ts';
	import { vehicleIcon, vehicleKindName, vehicleKinds } from './vehicles.ts';

	let { value = $bindable() }: { value: string } = $props();

	const options = vehicleKinds.map((kind) => ({
		value: kind,
		label: vehicleKindName(kind),
		icon: vehicleIcon(kind)
	}));

	function pick(kind: string) {
		value = kind;
		kindSheet.close();
	}
</script>

<Sheet
	open={kindSheet.open}
	title={m.vehicle_type()}
	closeLabel={m.action_close()}
	onclose={kindSheet.close}
	returnFocus={kindSheet.opener}
>
	<PictureChoice label={m.vehicle_type()} {options} {value} onpick={pick} />
	<p>{m.vehicle_kind_hint()}</p>
</Sheet>

<style>
	p {
		font-size: var(--text-footnote);
		text-align: center;
	}
</style>
