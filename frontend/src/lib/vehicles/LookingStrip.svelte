<script lang="ts">
	import { tick } from 'svelte';
	import { page } from '$app/state';
	import type { Vehicle } from '#lib/api/client.ts';
	import { closeEntry } from '#lib/history/open.ts';
	import { leaveThen } from '#lib/leave.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';
	import { vehiclePick } from './pick.svelte.ts';
	import { isArchived } from './vehicles.ts';

	/** Under the title of what shows a vehicle: this one is archived, and the way back to those in use. */
	let { vehicle }: { vehicle: Vehicle | null } = $props();

	const id = $props.id();

	/** What is open beside the page closes first. */
	const end = () =>
		leaveThen(async () => {
			await vehiclePick.endLook();
			if (page.route.id === '/history/[id]') closeEntry();
			await tick();
			// The button is gone: the focus goes to the top of the page, not nowhere.
			const title = document.querySelector<HTMLElement>('main h1');
			title?.setAttribute('tabindex', '-1');
			title?.focus({ preventScroll: true });
		});
</script>

{#if vehicle && isArchived(vehicle)}
	<div class="strip">
		<Icon name="box" size={18} weight={2.2} />
		<p {id}>{m.archive_strip({ name: vehicle.name })}</p>
		<button type="button" aria-describedby={id} onclick={end}>{m.archive_strip_end()}</button>
	</div>
{/if}

<style>
	.strip {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin-bottom: var(--space-4);
		padding-inline-start: var(--space-3);
		border-radius: var(--radius-button);
		background: var(--warning-bg);
		color: var(--warning-text);
		font-size: var(--text-callout);
		font-weight: 600;
	}
	.strip > :global(svg) {
		flex: none;
	}
	p {
		flex: 1;
		min-width: 0;
		padding-block: var(--space-2);
		overflow-wrap: anywhere;
	}
	button {
		flex: none;
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 0;
		border-radius: var(--radius-button);
		background: transparent;
		color: inherit;
		font-weight: 700;
		text-decoration: underline;
		text-underline-offset: 0.2em;
		cursor: pointer;
	}
	button:active {
		opacity: 0.7;
	}
</style>
