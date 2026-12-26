<script lang="ts">
	import { failureMessage } from '#lib/api/messages.ts';
	import { SELECTION_MAX } from '#lib/export/download.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { countOf, nouns } from './entry.ts';
	import { stopHistory } from './history.svelte.ts';
	import { selection } from './selection.svelte.ts';

	/** Above the table or the cards when all loaded rows are ticked: also select what matches below them. */
	interface Props {
		vehicleId: string;
		disabled: boolean;
	}

	let { vehicleId, disabled }: Props = $props();

	/** Everything there is; null: not known. */
	const total = $derived(stopHistory.matching && countOf(stopHistory.matching));
	const words = $derived(nouns(stopHistory.mixed));
	const more = $derived(total !== null && stopHistory.next !== null && selection.size < total);

	/** The words for what the filter leaves: a year alone has a name. */
	const wording = $derived.by(() => {
		const { year, text } = stopHistory.filter;
		if (text !== '') return { offer: m.select_all_matching, done: m.select_all_done_matching };
		if (year === null) return { offer: m.select_all, done: m.select_all_done };
		return {
			offer: ({ count }: { count: string }) => m.select_all_year({ count, year: String(year) }),
			done: ({ count }: { count: string }) =>
				m.select_all_done_year({ count, year: String(year), ...words })
		};
	});

	const text = $derived.by(() => {
		const { failure, loading, whole, size } = selection;
		if (loading)
			return m.select_all_loading({ count: String(loading.count), total: String(loading.total) });
		if (failure === 'too_many') return m.select_too_many({ max: String(SELECTION_MAX), ...words });
		if (failure !== null) return m.select_all_failed({ reason: failureMessage(failure) });
		if (whole) return wording.done({ count: String(size), ...words });
		return m.select_loaded_all({ count: String(size), ...words });
	});

	const button = $derived.by(() => {
		if (selection.loading) return { label: m.select_all_stop(), run: () => selection.stop() };
		if (selection.whole || selection.failure === 'too_many')
			return { label: m.select_all_clear(), run: () => selection.clear() };
		return {
			label: wording.offer({ count: String(total), ...words }),
			run: () =>
				void selection.selectAll(
					vehicleId,
					stopHistory.kind,
					stopHistory.filter,
					stopHistory.next,
					total ?? 0
				)
		};
	});
</script>

{#if more || selection.loading || selection.whole || selection.failure}
	<div class="all">
		<span role="status">{text}</span>
		<!-- One button for all of it, so the focus stays. A second click of a double click is not meant for its next use. -->
		<button
			type="button"
			aria-disabled={disabled}
			onclick={(event) => {
				if (event.detail < 2 && !disabled) button.run();
			}}
		>
			{button.label}
		</button>
	</div>
{/if}

<style>
	.all {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 0 var(--space-2);
		margin: 0.25rem 0.25rem 0.375rem;
		padding: 0.5rem 1rem;
		border-radius: var(--radius-field);
		background: var(--tint);
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	button {
		min-height: var(--tap);
		padding: 0 var(--space-3);
		border: 0;
		background: none;
		color: var(--accent-text);
		font-weight: 700;
		text-decoration: underline;
		text-underline-offset: 0.25em;
		cursor: pointer;
	}
</style>
