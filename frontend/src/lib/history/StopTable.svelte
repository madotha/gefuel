<script lang="ts">
	import { tick, type Snippet } from 'svelte';
	import type { HistoryKind } from '#lib/api/client.ts';
	import { amountOf, costTitle } from '#lib/costs/answers.ts';
	import { categoryIcon } from '#lib/costs/categories.ts';
	import { formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon, StatusPill } from '#lib/ui/index.ts';
	import { columnsFor, visibleColumns, type Column, type ColumnKey } from './columns.ts';
	import { isCost, nouns, type Entry } from './entry.ts';
	import { rows } from './rows.svelte.ts';
	import {
		formatDay,
		formatExact,
		formatLitres,
		formatMonth,
		isFreeFuel,
		paidOf,
		type MonthGroup
	} from './stops.ts';

	/**
	 * The history on the desktop. One tab stop: the arrow keys move between the rows, Enter opens one. The link in the
	 * day's cell is the row for the keyboard; the mouse has the whole row.
	 */
	interface Props {
		months: MonthGroup[];
		/** The vehicle's. */
		currency: string;
		caption: string;
		/** What is listed, and whether the vehicle has other costs at all: the columns follow it. */
		kind: HistoryKind;
		hasCosts: boolean;
		/** The entry in the sheet. */
		openId: string | null;
		busy: boolean;
		href: (entry: Entry) => string;
		onopen: (entry: Entry) => void;
		/** The arrow key at the last loaded row. */
		onend?: () => void;
		/** A narrow first cell in every row (null: in the head), e.g. a checkbox. */
		lead?: Snippet<[Entry | null]>;
		/** The row is ticked. */
		selected?: (id: string) => boolean;
		/** The Space bar on a row; `range` with Shift. */
		onselect?: (entry: Entry, range: boolean) => void;
		/** Above the head, in the same card. */
		top?: Snippet;
		/** Below the table, after the keys. */
		note?: string;
	}

	let {
		months,
		currency,
		caption,
		kind,
		hasCosts,
		openId,
		busy,
		href,
		onopen,
		onend,
		lead,
		selected = () => false,
		onselect,
		top,
		note
	}: Props = $props();

	/** The width of the first cell with `lead`, and the card's inner edge. */
	const LEAD = 44;
	const EDGE = 16;

	let table: HTMLTableElement;
	let width = $state(0);
	let active = $state<string | null>(null);
	/** Where that row stands, for when it is gone. */
	let activeAt = 0;

	const entries = $derived(months.flatMap((month) => month.entries));
	const columns = $derived(columnsFor(kind, hasCosts));
	/** Among costs an icon tells what a row is. */
	const icons = $derived(hasCosts && kind !== 'fuel');

	/** The amount in the vehicle's currency, or in its own while the rate is not known on this device. */
	function paid(stop: Entry): { amount: string; currency: string } {
		if (isCost(stop))
			return stop.amount_vehicle
				? { amount: formatExact(stop.amount_vehicle), currency }
				: { amount: '', currency: amountOf(stop) };
		if (isFreeFuel(stop)) return paidOf(stop);
		return rows.waitingOf(stop)?.rated === false
			? { amount: formatExact(stop.paid_total), currency: stop.currency }
			: { amount: formatExact(stop.paid_total_vehicle), currency };
	}

	const text: Record<Exclude<ColumnKey, 'station'>, (entry: Entry) => string> = {
		day: (entry) => formatDay(entry.local_date),
		litres: (entry) => (isCost(entry) ? '' : formatLitres(entry.volume_l)),
		price: (entry) =>
			isCost(entry) ? '' : isFreeFuel(entry) ? '–' : formatExact(entry.paid_price_per_l),
		odometer: (entry) => (entry.odometer_km ? formatNumber(entry.odometer_km) : '–'),
		consumption: (entry) => rows.statusOf(entry).text,
		paid: (entry) => `${paid(entry).amount} ${paid(entry).currency}`.trim()
	};
	const place = (entry: Entry) =>
		isCost(entry)
			? [costTitle(entry), entry.vendor, entry.automatic && m.cost_automatic()]
					.filter(Boolean)
					.join(' · ')
			: (entry.station_name ?? '');
	const foreign = (entry: Entry) => entry.currency != null && entry.currency !== currency;
	const longest = $derived(
		Object.fromEntries(
			Object.entries(text).map(([key, of]) => [
				key,
				entries.reduce((most, entry) => Math.max(most, of(entry).length), 0)
			])
		)
	);
	const shown = $derived.by((): readonly Column[] => {
		if (width === 0) return columns;
		// Larger text needs more room.
		const scale = parseFloat(getComputedStyle(document.documentElement).fontSize) / 16;
		return visibleColumns((width - EDGE) / scale - (lead ? LEAD : 0), longest, columns);
	});
	const count = $derived(shown.length + (lead ? 1 : 0));

	/** The row that Tab reaches. */
	const reached = $derived(
		[active, openId].find((id) => id !== null && entries.some((entry) => entry.id === id)) ??
			entries[0]?.id
	);

	const linkOf = (id: string) =>
		table.querySelector<HTMLAnchorElement>(`a[data-stop="${CSS.escape(id)}"]`);

	/** Moves the focus to an entry's row, or when it is gone to the one that took its place. */
	export function focusRow(id: string | undefined, at: number): void {
		const target =
			entries.find((entry) => entry.id === id) ?? entries[Math.min(at, entries.length - 1)];
		if (target) linkOf(target.id)?.focus();
	}

	/** Back to the row the keyboard was on, or the one that took its place. */
	export function focusActive(): void {
		focusRow(active ?? undefined, activeAt);
	}

	// The open row stays in view while the sheet walks through the entries.
	$effect(() => {
		const id = openId;
		if (id !== null)
			void tick().then(() => linkOf(id)?.closest('tr')?.scrollIntoView({ block: 'nearest' }));
	});

	function open(event: MouseEvent, entry: Entry) {
		// With such a key the browser opens the link elsewhere.
		if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
		if (event.target instanceof Element && event.target.closest('.lead')) return;
		event.preventDefault();
		active = entry.id;
		onopen(entry);
	}

	function move(event: KeyboardEvent) {
		if (event.metaKey || event.ctrlKey || event.altKey) return;
		if (!(event.target instanceof HTMLElement) || event.target.dataset.stop === undefined) return;
		const { stop } = event.target.dataset;
		const at = entries.findIndex((entry) => entry.id === stop);
		if (event.key === ' ' && onselect) {
			event.preventDefault();
			if (!event.repeat) onselect(entries[at], event.shiftKey);
			return;
		}
		if (event.shiftKey) return;
		const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: entries.length - 1 }[event.key];
		if (to === undefined) return;
		event.preventDefault();
		const next = entries[to];
		if (next) linkOf(next.id)?.focus();
		else if (to > 0) onend?.();
	}
</script>

<div class="card" bind:clientWidth={width}>
	{@render top?.()}
	<table bind:this={table} aria-busy={busy} aria-describedby="history-keys">
		<caption class="visually-hidden">{caption}</caption>
		<thead>
			<tr>
				{#if lead}<td class="lead">{@render lead(null)}</td>{/if}
				{#each shown as column (column.key)}
					<th scope="col" class={[column.key, { end: column.end }]}>{column.title()}</th>
				{/each}
			</tr>
		</thead>
		{#each months as { month, entries: inMonth, head } (month)}
			<!-- The keys are for the links inside. -->
			<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
			<tbody onkeydown={move}>
				<tr class="month">
					<th scope="rowgroup" colspan={head ? 2 : count}>{formatMonth(month)}</th>
					{#if head}
						<td class="end" colspan={count - 2}>
							{[head.count, head.split, head.total].filter(Boolean).join(' · ')}
							{currency}
						</td>
					{/if}
				</tr>
				{#each inMonth as stop (stop.id)}
					<!-- The keyboard has the link; the rest of the row is the same target for the mouse. -->
					<tr
						class={['stop', { open: stop.id === openId, selected: selected(stop.id) }]}
						onclick={(event) => open(event, stop)}
					>
						{#if lead}<td class="lead">{@render lead(stop)}</td>{/if}
						{#each shown as { key, end } (key)}
							{#if key === 'day'}
								<th scope="row" class="day">
									<!-- eslint-disable svelte/no-navigation-without-resolve -- the caller resolves it -->
									<a
										href={href(stop)}
										data-stop={stop.id}
										data-sveltekit-preload-data="off"
										tabindex={stop.id === reached ? 0 : -1}
										aria-current={stop.id === openId ? 'true' : undefined}
										aria-label={[
											formatDay(stop.local_date),
											place(stop),
											text.paid(stop),
											selected(stop.id) && m.select_selected()
										]
											.filter(Boolean)
											.join(', ')}
										onfocus={() => {
											active = stop.id;
											activeAt = entries.indexOf(stop);
										}}
									>
										{formatDay(stop.local_date)}
									</a>
									<!-- eslint-enable svelte/no-navigation-without-resolve -->
								</th>
							{:else}
								<td class={[key, { end }]}>
									{#if key === 'station'}
										<span class="place">
											{#if icons}
												<Icon
													name={isCost(stop) ? categoryIcon(stop.category) : 'fuel'}
													size={18}
												/>
											{/if}
											<span class="name" title={place(stop)}>{place(stop)}</span>
											{#if foreign(stop)}
												<StatusPill kind="partial">{stop.currency}</StatusPill>
											{/if}
										</span>
									{:else if key === 'consumption'}
										<StatusPill kind={rows.statusOf(stop).kind}>
											{text.consumption(stop)}
										</StatusPill>
									{:else if key === 'paid'}
										<span class="number">{paid(stop).amount}</span>
										<span class="unit">{paid(stop).currency}</span>
									{:else}
										{text[key](stop)}
										{#if key === 'price' && !isCost(stop) && foreign(stop)}
											<span class="visually-hidden">{stop.currency}</span>
										{/if}
									{/if}
								</td>
							{/if}
						{/each}
					</tr>
				{/each}
			</tbody>
		{/each}
	</table>
</div>
<p class="keys" id="history-keys">
	{[m.history_keys(nouns(icons)), note].filter(Boolean).join(' ')}
</p>

<style>
	.card {
		padding: var(--space-1) 0.5rem 0.5rem;
		/* Very large text in a narrow window: nothing is cut, the table scrolls sideways. */
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	th,
	td {
		padding: 0 0.625rem;
		font-weight: 400;
		text-align: start;
		white-space: nowrap;
	}
	thead th {
		height: 2.25rem;
		color: var(--text-secondary);
		font-size: var(--text-footnote);
		font-weight: 600;
	}
	.end {
		text-align: end;
	}
	.lead {
		width: var(--tap);
		padding: 0;
	}
	/* It takes the room that is left, and is cut when it needs more: the sheet has all of it. */
	.station {
		width: 100%;
		max-width: 0;
	}
	.place {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.place > :global(:is(.pill, svg)) {
		flex: none;
	}
	.name {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.month > * {
		height: 2.25rem;
		font-weight: 700;
	}
	tbody:not(:nth-of-type(1)) .month > * {
		height: 3.25rem;
		padding-top: 1rem;
	}
	.month td {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.stop > * {
		height: 2.9375rem;
		border-top: 1px solid var(--separator);
	}
	.stop {
		cursor: pointer;
	}
	.stop:hover {
		background: color-mix(in srgb, var(--tint) 45%, transparent);
	}
	.stop:is(.open, .selected),
	.stop:is(.open, .selected):hover {
		background: var(--tint);
	}
	.stop.open {
		box-shadow: inset 3px 0 0 var(--accent);
	}
	/* On the tint the pill would vanish. */
	:is(.open, .selected) :global(.pill.value) {
		background: var(--surface);
	}
	a {
		display: flex;
		align-items: center;
		min-width: var(--tap);
		min-height: var(--tap);
		color: inherit;
		text-decoration: none;
	}
	/* The ring stands around the whole row, which is the target. */
	a:focus-visible {
		outline: none;
	}
	.stop:has(a:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
	}
	.number {
		font-size: 1.0625rem;
	}
	.unit {
		color: var(--text-secondary);
		font-size: var(--text-caption);
		font-weight: 600;
	}
	.keys {
		margin-top: var(--space-3);
		padding-inline: var(--space-1);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
</style>
