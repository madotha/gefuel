<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Sheet } from '#lib/ui/index.ts';
	import AllChanges from './AllChanges.svelte';
	import type { Release } from './news.ts';
	import NewsList from './NewsList.svelte';

	/** "What's new" after an update. Closing it in any way counts as seen. */
	interface Props {
		open: boolean;
		release: Release;
		running: string;
		onclose: () => void;
	}

	let { open, release, running, onclose }: Props = $props();
</script>

<Sheet
	{open}
	title={m.news_title({ version: release.version })}
	closeLabel={m.action_close()}
	{onclose}
>
	<div class="card"><NewsList {release} /></div>
	<div class="all"><AllChanges release={release.version} {running} /></div>
	<div class="done"><Button size="large" onclick={onclose}>{m.news_got_it()}</Button></div>
</Sheet>

<style>
	.card {
		padding: var(--space-4);
		background: var(--card-sheet);
	}
	/* In view also when the list is longer than a small window; the link does not hide behind it when it gets the focus. */
	.done {
		position: sticky;
		bottom: calc(var(--space-3) + var(--safe-bottom));
	}
	.all :global(a) {
		scroll-margin-bottom: 6rem;
	}
</style>
