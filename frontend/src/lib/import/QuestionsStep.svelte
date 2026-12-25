<script lang="ts">
	import { formatDate } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ListGroup, Notice } from '#lib/ui/index.ts';
	import { readDate, type DateOrder } from './dates.ts';
	import {
		columnGroups,
		dateExample,
		hasFullTank,
		openQuestions,
		setAnswers,
		setFullTank,
		type Flow
	} from './flow.ts';
	import { reviewColumns } from './match.ts';
	import RadioCell from './RadioCell.svelte';
	import { sheetName } from './texts.ts';

	/** Between the columns and the rows, only when the file leaves something open. */
	interface Props {
		flow: Flow;
		tried: boolean;
		onchange: (flow: Flow) => void;
		/** "A column says so": back to the columns. */
		oncolumns: () => void;
	}

	let { flow, tried, onchange, oncolumns }: Props = $props();

	const id = $props.id();
	const groups = $derived(columnGroups(flow));
	/** Also those that are answered by now: the page does not change under the finger. */
	const asks = (sheets: (typeof groups)[number]) => {
		const [{ sheet, match }] = sheets;
		return {
			sheet: sheets[0],
			names: groups.length > 1 ? sheets.map(sheetName).join(', ') : '',
			date: reviewColumns(sheet, match).questions.includes('day_or_month'),
			full: !hasFullTank(sheets[0])
		};
	};
	const orders: { value: DateOrder; label: () => string }[] = [
		{ value: 'dmy', label: m.import_date_dmy },
		{ value: 'mdy', label: m.import_date_mdy }
	];
	const day = (text: string, order: DateOrder) => {
		const date = readDate(text, order)?.date;
		return date ? formatDate(date) : undefined;
	};
</script>

{#each groups.map(asks) as { sheet, names, date, full } (sheet.key)}
	{#if names && (date || full)}<h2>{names}</h2>{/if}
	{#if date}
		<fieldset>
			<legend>{m.import_date_question()}</legend>
			<p>{m.import_date_why({ example: dateExample(sheet) })}</p>
			<ListGroup>
				{#each orders as { value, label } (value)}
					<RadioCell
						name="{id}-date-{sheet.key}"
						label={label()}
						hint={day(dateExample(sheet), value)}
						checked={sheet.answers.dateOrder === value}
						onchoose={() => onchange(setAnswers(flow, sheet.key, { dateOrder: value }))}
					/>
				{/each}
			</ListGroup>
		</fieldset>
	{/if}
	{#if full}
		<fieldset>
			<legend>{m.import_full_question()}</legend>
			<p>{m.import_full_why()}</p>
			<ListGroup>
				<RadioCell
					name="{id}-full-{sheet.key}"
					label={m.import_full_yes()}
					checked={sheet.fullTank === 'always'}
					onchoose={() => onchange(setFullTank(flow, sheet.key, 'always'))}
				/>
				<RadioCell
					name="{id}-full-{sheet.key}"
					label={m.import_full_mostly()}
					hint={m.import_full_mostly_hint()}
					checked={sheet.fullTank === 'mostly'}
					onchoose={() => onchange(setFullTank(flow, sheet.key, 'mostly'))}
				/>
				<RadioCell
					name="{id}-full-{sheet.key}"
					label={m.import_full_column()}
					hint={m.import_full_column_hint()}
					checked={false}
					onchoose={oncolumns}
				/>
			</ListGroup>
		</fieldset>
	{/if}
	{#if tried && openQuestions(sheet).length > 0}<Notice>{m.import_answer_all()}</Notice>{/if}
{/each}

<style>
	h2 {
		margin-top: var(--space-4);
		font-size: var(--text-heading);
	}
	fieldset {
		min-width: 0;
		margin: var(--space-4) 0 0;
		padding: 0;
		border: 0;
	}
	legend {
		padding: 0;
		font-weight: 700;
	}
	p {
		margin-bottom: var(--space-2);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	fieldset > :global(section) {
		margin-top: 0;
	}
</style>
