<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';

	/** The year of the page, beside its title. It stands in the address; the newest one needs no word there. */
	interface Props {
		/** Newest first. */
		years: number[];
		shown: number | null;
		/** Another page keeps the year in its own way. */
		onchoose?: (year: number) => void;
	}

	let { years, shown, onchoose }: Props = $props();

	function choose(year: string) {
		if (onchoose) return onchoose(Number(year));
		const query = year === String(years[0]) ? '' : `?year=${year}`;
		// One step in the browser's history, however many years are looked at.
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- the page's own address
		void goto(page.url.pathname + query, { replace: true, reset: false });
	}
</script>

{#if years.length > 1 && shown !== null}
	<span class="box">
		<select
			aria-label={m.stats_year()}
			value={String(shown)}
			onchange={(event) => choose(event.currentTarget.value)}
		>
			{#each years as year (year)}<option value={String(year)}>{year}</option>{/each}
		</select>
		<span class="chevron"><Icon name="down" size={16} weight={2.6} /></span>
	</span>
{/if}

<style>
	.box {
		position: relative;
		display: inline-flex;
		flex: none;
	}
	select {
		min-height: var(--tap);
		padding: 0 2.25rem 0 var(--space-4);
		border: 0;
		border-radius: var(--radius-pill);
		appearance: none;
		background: var(--tint);
		color: var(--accent-text);
		font: inherit;
		font-size: 1rem;
		font-weight: 700;
		cursor: pointer;
	}
	.chevron {
		position: absolute;
		inset-inline-end: 0.75rem;
		top: 50%;
		display: flex;
		color: var(--accent-text);
		pointer-events: none;
		transform: translateY(-50%);
	}
</style>
