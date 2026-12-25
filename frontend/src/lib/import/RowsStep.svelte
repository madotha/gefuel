<script lang="ts">
	import { tick } from 'svelte';
	import { formatDate } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import {
		Button,
		Cell,
		desktop,
		ListGroup,
		Notice,
		StatusPill,
		SwitchRow,
		TextField
	} from '#lib/ui/index.ts';
	import type { DoubtAction } from './doubt.ts';
	import {
		answered,
		answerItems,
		changeRows,
		doubtGroups,
		duplicates,
		hasFullTank,
		resetRow,
		rowKey,
		rowsOf,
		setAnswers,
		setMissingAfter,
		usedSheets,
		withoutReading,
		type DoubtGroup,
		type Flow,
		type Item,
		type RowRef
	} from './flow.ts';
	import PartialRows from './PartialRows.svelte';
	import RowDetail from './RowDetail.svelte';
	import { decisionText, doubtText, doubtTitle, leftText, rowDate, sheetName } from './texts.ts';

	/** Step 4: the rows that need a look, by reason; a row opens with the ones around it, on the desktop beside the list. */
	interface Props {
		flow: Flow;
		/** The open row, by its `rowKey`. */
		open: string | null;
		onopen: (key: string) => void;
		onchange: (flow: Flow) => void;
	}

	let { flow, open, onopen, onchange }: Props = $props();

	const used = $derived(usedSheets(flow));
	const groups = $derived(doubtGroups(flow));
	const again = $derived(duplicates(flow));
	const said = $derived(answered(flow));
	const total = $derived(used.reduce((sum, sheet) => sum + rowsOf(sheet).rows.length, 0));
	const waiting = $derived(
		new Set(groups.flatMap(({ items }) => items.map(({ sheet, row }) => rowKey(sheet, row)))).size
	);
	const intro = $derived(
		waiting === 0
			? m.import_rows_fine({ total: String(total) })
			: waiting === 1
				? m.import_rows_intro_one({ fine: String(total - 1), total: String(total) })
				: m.import_rows_intro({
						fine: String(total - waiting),
						total: String(total),
						count: String(waiting)
					})
	);
	const left = $derived(leftText(flow));
	/** What is calculated from the readings is asked only once they are right. */
	const more = $derived(groups.some(({ items }) => items[0].doubt.code === 'odometer_order'));

	/** The open row, or on the desktop the first one that waits. */
	const current = $derived.by((): RowRef | null => {
		for (const sheet of used) {
			const row = rowsOf(sheet).rows.find((each) => rowKey(sheet, each) === open);
			if (row) return { sheet, row };
		}
		return desktop.current ? (groups[0]?.items[0] ?? null) : null;
	});
	/** What comes after the open row: the next one that still waits. */
	const following = $derived.by(() => {
		const key = current && rowKey(current.sheet, current.row);
		const keys = [
			...new Set(groups.flatMap(({ items }) => items.map(({ sheet, row }) => rowKey(sheet, row))))
		];
		const at = keys.indexOf(key ?? '');
		return keys[at + 1] ?? keys.find((each) => each !== key) ?? null;
	});

	const FEW = 8;
	let whole = $state.raw<string[]>([]);
	let rates = $state<Record<string, string>>({});
	let status: HTMLElement | undefined = $state();

	const where = ({ sheet, row }: RowRef): string => {
		const place = { row: String(row.row + 1) };
		return used.length > 1
			? m.import_row_of({ ...place, sheet: sheetName(sheet) })
			: m.import_row_number(place);
	};

	/** The button that was used goes away with its question: the focus goes to how many are left. */
	async function answer(next: Flow) {
		onchange(next);
		await tick();
		if (document.activeElement === document.body) status?.focus({ preventScroll: true });
	}

	const labels: Record<Exclude<DoubtAction, 'change' | 'choose_currency'>, () => string> = {
		missed_previous: m.stop_missed,
		skip: m.import_action_skip,
		accept: m.import_action_accept,
		keep_currency: m.import_action_keep_currency
	};
	type Simple = keyof typeof labels;
	const simple = ({ actions }: DoubtGroup): Simple[] =>
		(['missed_previous', 'skip', 'keep_currency', 'accept'] as const).filter((action) =>
			actions.includes(action)
		);
	const label = (action: Simple, items: Item[]): string => {
		const text = labels[action]();
		return items.length === 1
			? text
			: m.import_for_all({ action: text, count: String(items.length) });
	};
	const typed = ({ actions }: DoubtGroup): string | null =>
		actions.includes('choose_currency')
			? m.import_action_currency()
			: actions.includes('change')
				? m.import_action_change()
				: null;
</script>

{#snippet pill(must: boolean)}
	<StatusPill kind={must ? 'attention' : 'partial'}>
		{must ? m.import_pill_must() : m.import_pill_look()}
	</StatusPill>
{/snippet}

{#snippet rowButton(item: RowRef, text: string)}
	{const key = $derived(rowKey(item.sheet, item.row))}
	<li>
		<button
			type="button"
			class="row"
			data-row={key}
			aria-current={desktop.current && current && rowKey(current.sheet, current.row) === key
				? 'true'
				: undefined}
			onclick={() => onopen(key)}
		>
			<span>{where(item)}</span>
			<span class="hint">{[rowDate(item.row), text].filter(Boolean).join(' · ')}</span>
		</button>
	</li>
{/snippet}

{#snippet detail()}
	{#if current}
		{#key rowKey(current.sheet, current.row)}
			<RowDetail
				{flow}
				sheet={current.sheet}
				row={current.row}
				where={where(current)}
				{onchange}
				onnext={following === null ? undefined : () => onopen(following)}
			/>
		{/key}
	{/if}
{/snippet}

{#if open !== null && current && !desktop.current}
	{@render detail()}
{:else}
	<p class="intro" bind:this={status} tabindex="-1" role="status">
		{intro}
		{#if more}{m.import_must_first()}{/if}
	</p>
	<div class={{ split: current !== null }}>
		<div class="stack">
			{#each groups as group (group.key)}
				{const { items } = $derived(group)}
				{const [{ doubt, row }] = $derived(items)}
				<section class={['card', doubt.severity === 'must' && 'must']}>
					<div class="head">
						<h2>{doubtTitle(doubt)}</h2>
						{@render pill(doubt.severity === 'must')}
					</div>
					{#if items.length > 1}<p>{m.import_rows({ count: String(items.length) })}</p>{/if}
					<ul>
						{#each whole.includes(group.key) ? items : items.slice(0, FEW) as item (rowKey(item.sheet, item.row))}
							{@render rowButton(item, doubtText(item.doubt, item.row))}
						{/each}
					</ul>
					{#if items.length > FEW && !whole.includes(group.key)}
						<Button variant="plain" onclick={() => (whole = [...whole, group.key])}>
							{m.import_show_all({ count: String(items.length) })}
						</Button>
					{/if}
					{#if doubt.code === 'rate_missing'}
						<form
							onsubmit={(event) => {
								event.preventDefault();
								const fx_rate = rates[group.key]?.trim();
								if (fx_rate) void answer(changeRows(flow, items, { values: { fx_rate } }));
							}}
						>
							<TextField
								label={m.import_rate_label({ currency: doubt.values.currency })}
								hint={m.import_rate_hint()}
								inputmode="decimal"
								autocomplete="off"
								bind:value={() => rates[group.key] ?? '', (value) => (rates[group.key] = value)}
							/>
							<Button type="submit" variant="tinted">
								{items.length === 1 ? m.import_apply() : m.import_rate_all()}
							</Button>
						</form>
					{/if}
					<div class="buttons">
						{#if items.length === 1 && typed(group) && doubt.code !== 'rate_missing'}
							<Button variant="tinted" onclick={() => onopen(rowKey(items[0].sheet, row))}>
								{typed(group)}
							</Button>
						{/if}
						{#each simple(group) as action (action)}
							<Button
								variant={action === 'accept' || action === 'keep_currency' ? 'plain' : 'tinted'}
								onclick={() => void answer(answerItems(flow, items, action))}
							>
								{label(action, items)}
							</Button>
						{/each}
					</div>
				</section>
			{/each}

			{#each again as { sheet, rows } (sheet.key)}
				<section class="card">
					<div class="head">
						<h2>{m.import_duplicates()}</h2>
						<StatusPill kind="partial">{m.import_left_out()}</StatusPill>
					</div>
					<p>
						{rows.length === 1
							? m.import_duplicates_one({
									vehicle: sheet.target?.name ?? '',
									row: String(rows[0].row + 1)
								})
							: m.import_duplicates_text({
									vehicle: sheet.target?.name ?? '',
									count: String(rows.length)
								})}
					</p>
					<div class="buttons">
						<Button
							variant="plain"
							onclick={() =>
								void answer(
									changeRows(
										flow,
										rows.map((row) => ({ sheet, row })),
										{ skip: false }
									)
								)}
						>
							{m.import_duplicates_anyway()}
						</Button>
					</div>
				</section>
			{/each}

			{#each used as sheet (sheet.key)}
				{const { next } = $derived(rowsOf(sheet))}
				{const unread = $derived(withoutReading(sheet))}
				{#if next || unread > 0}
					<ListGroup header={used.length > 1 ? sheetName(sheet) : undefined}>
						{#if unread > 0}
							<Cell>
								<SwitchRow
									label={m.import_add_up()}
									hint={m.import_add_up_hint({ count: String(unread) })}
									bind:checked={
										() => sheet.answers.addUpNote !== undefined,
										(on) =>
											onchange(
												setAnswers(flow, sheet.key, {
													addUpNote: on ? m.import_add_up_note() : undefined
												})
											)
									}
								/>
							</Cell>
						{/if}
						{#if next}
							<Cell>
								<SwitchRow
									label={m.import_missing_after()}
									hint={m.import_missing_after_hint({ date: formatDate(next.local_date) })}
									bind:checked={
										() => sheet.missingAfter, (on) => onchange(setMissingAfter(flow, sheet.key, on))
									}
								/>
							</Cell>
						{/if}
					</ListGroup>
				{/if}
				{#if sheet.fullTank === 'mostly' && !hasFullTank(sheet)}
					<PartialRows {flow} {sheet} named={used.length > 1} {onchange} />
				{/if}
			{/each}

			{#if said.length > 0}
				<section class="card">
					<div class="head"><h2>{m.import_answers()}</h2></div>
					<ul>
						{#each whole.includes('said') ? said : said.slice(0, FEW) as { sheet, row, change } (rowKey(sheet, row))}
							<li class="said">
								<span>
									{where({ sheet, row })}
									<span class="hint">{decisionText(change)}</span>
								</span>
								<Button
									variant="plain"
									aria-label={m.import_take_back_of({ row: where({ sheet, row }) })}
									onclick={() => void answer(resetRow(flow, { sheet, row }))}
								>
									{m.import_take_back()}
								</Button>
							</li>
						{/each}
					</ul>
					{#if said.length > FEW && !whole.includes('said')}
						<Button variant="plain" onclick={() => (whole = [...whole, 'said'])}>
							{m.import_show_all({ count: String(said.length) })}
						</Button>
					{/if}
				</section>
			{/if}
			{#if left}<Notice tone="info">{left}</Notice>{/if}
		</div>
		{#if current}<div class="side">{@render detail()}</div>{/if}
	</div>
{/if}

<style>
	.intro {
		margin-bottom: var(--space-3);
		color: var(--text-secondary);
	}
	.stack {
		min-width: 0;
	}
	.stack > :global(section) {
		margin-top: 0;
	}
	section.card {
		padding: var(--space-3) var(--space-4);
	}
	.must {
		box-shadow:
			inset 0 0 0 2px var(--danger),
			var(--shadow-card);
	}
	.head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: var(--space-3);
	}
	.head > :global(.pill) {
		flex: none;
		white-space: nowrap;
	}
	h2 {
		min-width: 0;
		font-size: var(--text-body);
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	p,
	.hint {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	ul {
		margin: var(--space-1) 0 0;
		padding: 0;
		list-style: none;
	}
	.row,
	.said {
		display: flex;
		width: 100%;
		min-height: var(--tap);
		padding: var(--space-2) 0;
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: start;
		overflow-wrap: anywhere;
	}
	.row {
		flex-direction: column;
		cursor: pointer;
	}
	.row > :first-child {
		color: var(--accent-text);
		font-weight: 600;
	}
	.row[aria-current] {
		margin-inline: calc(-1 * var(--space-2));
		padding-inline: var(--space-2);
		width: calc(100% + 2 * var(--space-2));
		border-radius: var(--radius-field);
		background: var(--tint);
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.said {
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
	}
	.said .hint {
		display: block;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-top: var(--space-1);
	}
	form {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: var(--space-2);
		margin-block: var(--space-2);
	}
	@media (min-width: 1100px) {
		.split {
			display: grid;
			grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr);
			align-items: start;
			gap: 1.25rem;
		}
		.side {
			position: sticky;
			top: var(--space-4);
		}
	}
</style>
