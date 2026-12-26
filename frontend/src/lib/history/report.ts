import { categoryName } from '#lib/costs/categories.ts';
import { failureMessage } from '#lib/api/messages.ts';
import { formatNumber, regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { neighboursText } from '#lib/stops/answers.ts';
import type { Report, ReportLine } from '#lib/toast.svelte.ts';
import { isCost, nouns, type Entry } from './entry.ts';
import {
	allDone,
	entriesIn,
	newestFirst,
	totalOf,
	type BatchAction,
	type Outcome
} from './selection.ts';
import { formatDay } from './stops.ts';

/** What became of several stops and costs, in words. */

/** Days that are named one by one. */
const NAMED = 4;

const texts = {
	delete: {
		one: m.batch_deleted_one,
		all: m.batch_deleted,
		part: m.report_deleted,
		none: m.report_deleted_none,
		line: m.report_line_deleted,
		progress: m.batch_deleting
	},
	restore: {
		one: m.batch_restored_one,
		all: m.batch_restored,
		part: m.report_restored,
		none: m.report_restored_none,
		line: m.report_line_restored,
		progress: m.batch_restoring
	},
	station: {
		one: m.batch_set_one,
		all: m.batch_set,
		part: m.report_set,
		none: m.report_set_none,
		line: m.report_line_set,
		progress: m.batch_setting
	}
};

const words = (outcome: Outcome) => nouns(entriesIn(outcome).some(isCost));

export const progressText = (action: BatchAction, count: number, total: number): string =>
	texts[action].progress({ count: String(count), total: String(total) });

/** The day of an entry, with its year unless it is this one. */
export const dayText = (
	{ local_date }: Pick<Entry, 'local_date'>,
	thisYear = new Date().getFullYear()
): string => {
	const year = local_date.slice(0, 4);
	return Number(year) === thisYear ? formatDay(local_date) : `${formatDay(local_date)} ${year}`;
};

/** "Sa, 19. Dez., Fr, 4. Dez. und 12 weitere", newest first. */
export function daysText(stops: readonly Entry[]): string {
	// One more is named rather than counted.
	const named = stops.length <= NAMED + 1 ? stops.length : NAMED;
	const days = newestFirst(stops)
		.slice(0, named)
		.map((entry) =>
			isCost(entry) ? `${dayText(entry)} (${categoryName(entry.category)})` : dayText(entry)
		);
	const more = stops.length - named;
	if (more > 0) days.push(m.report_more({ count: String(more) }));
	return new Intl.ListFormat(regionLocale(), { type: 'conjunction' }).format(days);
}

const one = (stops: readonly unknown[]) => stops.length === 1;

function refusedText({ refused, action }: Outcome): string {
	const lines = refused.slice(0, NAMED).map(({ entry: stop, code, neighbours }) =>
		code === 'odometer_out_of_order'
			? m
					.report_refused_odometer({
						day: dayText(stop),
						km: formatNumber(stop.odometer_km ?? '0'),
						reason: neighbours ? neighboursText(neighbours) : ''
					})
					.trim()
			: m.report_refused_other({ day: dayText(stop) })
	);
	if (refused.length > NAMED)
		lines.push(m.report_refused_more({ count: String(refused.length - NAMED) }));
	const stay =
		action === 'restore'
			? one(refused)
				? m.report_refused_stay_one()
				: m.report_refused_stay()
			: one(refused)
				? m.report_refused_selected_one()
				: m.report_refused_selected();
	return [...lines, stay].join(' ');
}

function undoneText({ undone, unknown, failure, action, done, unmarked }: Outcome): string {
	const days = daysText(undone);
	return [
		unknown.length > 0 || failure === null
			? m.report_undone_unknown({ days })
			: m.report_undone({ days, reason: failureMessage(failure) }),
		action === 'restore' ? '' : m.report_still_selected(),
		action === 'delete' && unmarked && done.length > 0 ? m.report_unmarked() : ''
	]
		.filter(Boolean)
		.join(' ');
}

/** What the report offers; what is left out has no button. */
export interface Ways {
	undo?: () => void;
	anyway?: () => void;
	retry?: () => void;
}

/** All done: one line. */
export function doneText(outcome: Outcome): string {
	const count = outcome.done.length;
	const { one: single, all } = texts[outcome.action];
	return count === 1 ? single(words(outcome)) : all({ count: String(count), ...words(outcome) });
}

/** One line per outcome with its word, icon, reason and stops; null: all done, which needs no report. */
export function reportOf(outcome: Outcome, ways: Ways = {}): Report | null {
	if (allDone(outcome)) return null;
	const { action, done, changed, gone, refused, unknown, undone } = outcome;
	const text = texts[action];
	const lines: ReportLine[] = [];
	const count = (stops: readonly unknown[]) => ({ count: String(stops.length) });
	if (done.length > 0)
		lines.push({
			icon: 'check',
			title: text.line(count(done)),
			text: daysText(done.map(({ entry }) => entry)),
			action: ways.undo && { icon: 'undo', label: m.action_undo(), run: ways.undo }
		});
	if (changed.length > 0)
		lines.push({
			icon: 'skip',
			title: m.report_line_skipped(count(changed)),
			text: (one(changed) ? m.report_changed_one : m.report_changed)({
				days: daysText(changed),
				...nouns(changed.some(isCost))
			}),
			action: ways.anyway && {
				label: (action === 'station' ? m.report_set_anyway : m.report_delete_anyway)(
					count(changed)
				),
				run: ways.anyway
			}
		});
	if (gone.length > 0)
		lines.push({
			icon: 'skip',
			title: m.report_line_skipped(count(gone)),
			text: (action === 'restore' ? m.report_gone_undo : m.report_gone)({ days: daysText(gone) })
		});
	if (refused.length > 0)
		lines.push({
			icon: 'ban',
			title: m.report_line_refused(count(refused)),
			text: refusedText(outcome)
		});
	const retry = ways.retry && { label: m.action_retry(), run: ways.retry };
	if (unknown.length > 0)
		lines.push({
			icon: 'help',
			title: m.report_line_unknown(count(unknown)),
			text: m.report_unknown({ days: daysText(unknown) }),
			action: retry
		});
	if (undone.length > 0)
		lines.push({
			icon: 'cloud-off',
			title: m.report_line_undone(count(undone)),
			text: undoneText(outcome),
			action: unknown.length > 0 ? undefined : retry
		});
	return {
		title:
			done.length === 0
				? // "None" would be a guess.
					unknown.length > 0
					? m.report_no_answer()
					: text.none(words(outcome))
				: text.part({
						count: String(done.length),
						total: String(totalOf(outcome)),
						...words(outcome)
					}),
		lines
	};
}
