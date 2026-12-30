<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, setLocale } from '#lib/paraglide/runtime.js';
	import Button from './Button.svelte';
	import { languages } from './languages.ts';
	import SegmentedControl from './SegmentedControl.svelte';

	/** `segmented`: a few letters each, beside the choice of the theme on the desktop. */
	let { segmented = false }: { segmented?: boolean } = $props();
</script>

{#if segmented}
	<div id="language" class="segmented">
		<SegmentedControl
			label={m.language_label()}
			name="language"
			options={languages.map((language) => ({ ...language, short: language.value.toUpperCase() }))}
			quiet
			bind:value={
				getLocale,
				(value) => {
					const chosen = languages.find((language) => language.value === value);
					if (chosen) void setLocale(chosen.value);
				}
			}
		/>
	</div>
{:else}
	<nav id="language" aria-label={m.language_label()}>
		{#each languages as { value, label, lang } (value)}
			<Button
				variant={getLocale() === value ? 'tinted' : 'plain'}
				aria-pressed={getLocale() === value}
				{lang}
				onclick={() => setLocale(value)}
			>
				{label}
			</Button>
		{/each}
	</nav>
{/if}

<style>
	.segmented {
		display: flex;
	}
	nav {
		display: flex;
		justify-content: center;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
