<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';
	import { countryNow } from './choice.svelte.ts';
	import { directService } from './services.ts';
	import { countryName, serviceName } from './texts.ts';

	interface Props {
		/** The currency of the active vehicle; none without one. */
		currency?: string | null;
	}

	let { currency }: Props = $props();

	const guess = $derived(countryNow(currency));
	const direct = $derived(directService(guess?.country ?? null));
	// The line below the label: the service it opens, else the country whose page opens, else the call to choose.
	const line = $derived(
		direct ? serviceName(direct) : guess ? countryName(guess.country) : m.prices_nearby_choose()
	);
</script>

<!-- Both ways end in the same box: the row has the same size whatever it opens, so nothing moves. -->
{#if direct}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- an address of the provider, not of the app -->
	<a class="row card" href={direct.url} target="_blank" rel="noopener noreferrer">
		{@render body(m.prices_open(), 'external')}
		<!-- Read after the visible text, so the name still contains it. -->
		<span class="visually-hidden">{m.prices_opens()}</span>
	</a>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{:else}
	<a class="row card" href={resolve('/prices')}>
		{@render body(undefined, 'right')}
	</a>
{/if}

{#snippet body(action: string | undefined, icon: 'external' | 'right')}
	<span class="text">
		<span class="label"><Icon name="pin" size={16} weight={2.2} />{m.prices_nearby()}</span>
		<span class="line">{line}</span>
	</span>
	<span class="action">
		{#if action}{action}{/if}
		<Icon name={icon} size={icon === 'right' ? 16 : 20} weight={2.4} />
	</span>
{/snippet}

<style>
	.row {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: 4rem;
		padding: var(--space-2) var(--space-4);
		color: var(--text);
		text-decoration: none;
	}
	.row:active {
		background: var(--tint);
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}
	.label {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		color: var(--accent-text);
		font-size: var(--text-footnote);
		font-weight: 600;
	}
	.line {
		font-size: var(--text-body);
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	.action {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 600;
	}
</style>
