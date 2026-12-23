<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';

	interface Props {
		/** The source address of a modified version; none for Gefuel as published, and then nothing is shown. */
		url: string | null | undefined;
	}

	let { url }: Props = $props();
</script>

<!-- Before the sign-in: the licence asks a modified version to offer its source to everyone who uses it. -->
{#if url}
	<p>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
		<a href={url} target="_blank" rel="noopener noreferrer">
			{m.about_source()}
			<span class="visually-hidden">{m.about_opens()}</span>
			<Icon name="external" size={16} weight={2.4} />
		</a>
	</p>
{/if}

<style>
	p {
		margin: var(--space-2) 0 0;
		text-align: center;
	}
	a {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		min-height: var(--tap);
		padding-inline: var(--space-3);
		color: var(--accent-text);
		font-size: var(--text-footnote);
	}
</style>
