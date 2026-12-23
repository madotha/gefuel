<script lang="ts">
	import { releaseNotes } from '#lib/about/links.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';

	/** The release notes on GitHub, in a new tab. */
	let { release, running }: { release: string; running: string } = $props();
</script>

<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
<a href={releaseNotes(release, running)} target="_blank" rel="noopener noreferrer">
	{m.news_all()}
	<span class="visually-hidden">{m.about_opens()}</span>
	<Icon name="external" size={18} weight={2.4} />
</a>

<style>
	a {
		display: inline-flex;
		align-items: center;
		align-self: flex-start;
		gap: var(--space-1);
		min-height: var(--tap);
		color: var(--accent-text);
		font-weight: 700;
		text-decoration: none;
	}
</style>
