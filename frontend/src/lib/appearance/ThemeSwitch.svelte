<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { SegmentedControl } from '#lib/ui/index.ts';
	import { appearance, choose } from './appearance.svelte.ts';
	import { parseMode } from './theme.ts';

	interface Props {
		/** The signed-in account: the choice is saved in it. */
		userId: string;
		/** Signs instead of words, where there is little room. */
		small?: boolean;
	}

	let { userId, small = false }: Props = $props();

	const all = $derived([
		{ value: 'system', label: m.appearance_system(), icon: 'monitor' as const },
		{ value: 'light', label: m.appearance_light(), icon: 'sun' as const },
		{ value: 'dark', label: m.appearance_dark(), icon: 'moon' as const }
	]);
	const options = $derived(small ? all : all.map(({ value, label }) => ({ value, label })));
</script>

<!-- At once, no save button: a radio group, so the keyboard works as it does everywhere. -->
<div id="appearance" class="appearance">
	<SegmentedControl
		label={m.appearance_label()}
		name="appearance"
		{options}
		quiet={small}
		bind:value={() => appearance.mode, (value) => void choose(parseMode(value), userId)}
	/>
</div>

<style>
	.appearance {
		display: flex;
		margin-top: var(--space-5);
	}
</style>
