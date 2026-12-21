<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, locales, setLocale } from '#lib/paraglide/runtime.js';
	import Button from './Button.svelte';

	// Language names in their own language, so everyone finds theirs.
	const names: Record<string, string> = { de: 'Deutsch', en: 'English' };
</script>

<nav aria-label={m.language_label()}>
	{#each locales as locale (locale)}
		<Button
			variant={getLocale() === locale ? 'tinted' : 'plain'}
			aria-pressed={getLocale() === locale}
			lang={locale}
			onclick={() => setLocale(locale)}
		>
			{names[locale] ?? locale}
		</Button>
	{/each}
</nav>

<style>
	nav {
		display: flex;
		justify-content: center;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
