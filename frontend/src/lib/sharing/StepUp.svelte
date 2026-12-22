<script lang="ts">
	import type { LinkReturn } from '#lib/api/client.ts';
	import { resume, type Resume } from '#lib/sso/resume.ts';
	import Reauthenticate from '#lib/sso/Reauthenticate.svelte';
	import type { ServerAction } from './action.svelte.ts';

	interface Props {
		/** Its `retry` is set. */
		action: ServerAction;
		/** Kept when the way leads to the provider: the page goes on from there. */
		keep: Resume;
		returnTo?: LinkReturn;
		oncancel?: () => void;
	}

	let { action, keep, returnTo = 'settings', oncancel }: Props = $props();
</script>

<!-- In a sheet: its text is not on the page's background. -->
<div>
	<Reauthenticate
		{returnTo}
		onprovider={() => resume.keep(keep)}
		ondone={async () => action.retry?.()}
		oncancel={() => {
			action.reset();
			oncancel?.();
		}}
	/>
</div>

<style>
	div :global(.page-intro) {
		color: var(--on-glass);
	}
	div :global(section) {
		margin-block: var(--space-3) 0;
	}
	div :global(.card) {
		background: var(--card-sheet);
	}
</style>
