<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { SegmentedControl } from '#lib/ui/index.ts';
	import { appearance, choose } from './appearance.svelte.ts';
	import { parseMode } from './theme.ts';

	interface Props {
		/** The signed-in account: the choice is saved in it. */
		userId: string;
	}

	let { userId }: Props = $props();

	const options = $derived([
		{ value: 'system', label: m.appearance_system() },
		{ value: 'light', label: m.appearance_light() },
		{ value: 'dark', label: m.appearance_dark() }
	]);
</script>

<!-- At once, no save button: a radio group, so the keyboard works as it does everywhere. -->
<div class="appearance">
	<SegmentedControl
		label={m.appearance_label()}
		name="appearance"
		{options}
		bind:value={() => appearance.mode, (value) => void choose(parseMode(value), userId)}
	/>
</div>

<style>
	.appearance {
		display: flex;
		margin-top: var(--space-5);
	}
</style>
