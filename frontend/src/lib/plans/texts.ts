import type { NextDue, OdometerEstimate, Plan } from '#lib/api/client.ts';
import { formatExact } from '#lib/history/stops.ts';
import { formatNumber, regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { daysUntil } from './dates.ts';
import { isEnded, kmLeft, noticeFirst, planTitle } from './plans.ts';

/** The words for what is due. Whatever is an estimate says "about". */

const format = (day: string, options: Intl.DateTimeFormatOptions) =>
	new Intl.DateTimeFormat(regionLocale(), { ...options, timeZone: 'UTC' }).format(
		new Date(`${day}T00:00:00Z`)
	);

/** "6 Jan", with the year when it is another one. */
export const dayText = (day: string, today: string): string =>
	format(day, {
		day: 'numeric',
		month: 'short',
		...(day.slice(0, 4) === today.slice(0, 4) ? {} : { year: 'numeric' })
	});

const monthText = (day: string, today: string): string =>
	format(day, {
		month: 'short',
		...(day.slice(0, 4) === today.slice(0, 4) ? {} : { year: 'numeric' })
	});

const km = (value: string | number) => formatNumber(String(value));

export const monthsText = (months: number): string => {
	if (months === 1) return m.plan_every_month();
	if (months === 12) return m.plan_every_year();
	if (months % 12 === 0) return m.plan_every_years({ count: String(months / 12) });
	return m.plan_every_months({ count: String(months) });
};

/** "every 24 months", "every 15 000 km", or both; null: once. */
export function repeatText(
	plan: Pick<Plan, 'repeat_months' | 'repeat_km' | 'due_km'>
): string | null {
	const parts = [
		plan.repeat_months ? monthsText(plan.repeat_months) : '',
		plan.repeat_km ? m.plan_every_km({ km: km(plan.repeat_km) }) : ''
	].filter(Boolean);
	return parts.length === 0 ? null : parts.join(m.cost_or());
}

/** The day of a due date in words: "was due on 20 Dec", "due today", "6 Jan". */
function dateText(day: string, today: string): string {
	const days = daysUntil(day, today);
	if (days < 0) return m.plan_was_due({ date: dayText(day, today) });
	return days === 0 ? m.plan_due_today() : dayText(day, today);
}

/** What is left until a reading: exact only when it is reached for sure. */
export function kmLeftText(
	dueKm: string,
	odometer: OdometerEstimate | null | undefined
): string | null {
	const left = kmLeft(dueKm, odometer);
	if (left === null) return null;
	if (left.reached) return m.plan_km_reached();
	if (left.km <= 0) return m.plan_km_about_reached();
	return left.estimated
		? m.plan_km_left({ km: km(left.km) })
		: // Without an estimate only the last reading is known, and it only grows.
			m.plan_km_at_most({ km: km(left.km) });
}

/** The line below a plan's name: when it is due and how often it comes back. */
export function whenText(
	plan: Plan,
	odometer: OdometerEstimate | null | undefined,
	today: string
): string {
	if (isEnded(plan)) {
		if (plan.kind === 'contract')
			return plan.term_end
				? m.plan_ended_on({ date: dayText(plan.term_end, today) })
				: m.plan_ended();
		return plan.last_done_date
			? m.plan_done_on({ date: dayText(plan.last_done_date, today) })
			: m.plan_done();
	}
	if (plan.kind === 'contract') return contractText(plan, today);
	const date = plan.due_date ? dateText(plan.due_date, today) : '';
	const at = plan.due_km ? m.plan_at_km({ km: km(plan.due_km) }) : '';
	const when = [date, at].filter(Boolean).join(m.cost_or());
	// With a date there is no room for more: the sheet has all of it.
	const more = plan.due_km && !date ? kmLeftText(plan.due_km, odometer) : null;
	return [when, more ?? (date && at ? null : repeatText(plan))].filter(Boolean).join(' · ');
}

function contractText(plan: Plan, today: string): string {
	const notice = plan.notice_deadline;
	const parts = [
		notice && notice >= today ? m.plan_notice_until({ date: dayText(notice, today) }) : '',
		plan.due_date ? m.plan_payment_on({ date: dateText(plan.due_date, today) }) : ''
	].filter(Boolean);
	if (parts.length > 0) return (noticeFirst(plan) ? parts : parts.toReversed()).join(' · ');
	return plan.term_end
		? m.plan_runs_until({ date: dayText(plan.term_end, today) })
		: (plan.provider ?? m.plan_nothing_due());
}

export interface WhenPill {
	kind: 'attention' | 'soon' | 'partial';
	text: string;
}

/** How long it still takes, short. Null: nobody knows. */
export function whenPill(
	plan: Plan,
	odometer: OdometerEstimate | null | undefined,
	today: string
): WhenPill | null {
	if (isEnded(plan)) return null;
	const notice = noticeFirst(plan);
	const state = notice ? (plan.notice_state ?? 'later') : plan.due_state;
	const date = notice ? plan.notice_deadline : plan.due_date;
	const days = date ? daysUntil(date, today) : null;
	const kind = state === 'overdue' ? 'attention' : state === 'later' ? 'partial' : 'soon';
	if (state === 'overdue') {
		if (days === null || days >= 0) return { kind, text: m.plan_overdue() };
		return { kind, text: sinceText(-days) };
	}
	// Whichever comes first: the reading by its estimate, or the date.
	const estimate = notice ? null : (plan.estimated_due_date ?? null);
	const byKm = !notice && plan.due_km != null && (!date || (estimate !== null && estimate < date));
	const reached = !notice && plan.due_km != null && (kmLeft(plan.due_km, odometer)?.km ?? 1) <= 0;
	if (reached) return { kind, text: m.plan_due() };
	if (state === 'later') {
		if (byKm)
			return estimate === null
				? null
				: { kind, text: m.plan_about({ when: monthText(estimate, today) }) };
		// The line has the whole date already.
		return null;
	}
	if (byKm && plan.due_km) {
		const left = kmLeftText(plan.due_km, odometer);
		return { kind, text: left ?? m.plan_due() };
	}
	return { kind, text: days === null || days < 0 ? m.plan_due() : inText(days) };
}

export const inText = (days: number): string =>
	days === 0
		? m.plan_today()
		: days === 1
			? m.plan_tomorrow()
			: m.plan_in_days({ count: String(days) });

export const sinceText = (days: number): string =>
	days === 1 ? m.plan_since_day() : m.plan_since_days({ count: String(days) });

/** "Service (6 Jan)": a plan among others of its kind. */
export function namedText(
	plan: Plan,
	odometer: OdometerEstimate | null | undefined,
	today: string
): string {
	const when = plan.due_date
		? dayText(plan.due_date, today)
		: plan.due_km
			? m.plan_at_km({ km: km(plan.due_km) })
			: '';
	return when ? `${planTitle(plan)} (${when})` : planTitle(plan);
}

/** What comes after it was done: "Next: 6 Jan 2029", or that it is done for good. */
export function nextText(next: NextDue | null | undefined, today: string): string {
	if (!next) return '';
	if (next.ends) return m.plan_next_none();
	const when = [
		next.due_date ? dayText(next.due_date, today) : '',
		next.due_km ? m.plan_at_km({ km: km(next.due_km) }) : ''
	].filter(Boolean);
	return when.length === 0 ? '' : m.plan_next({ when: when.join(m.cost_or()) });
}

export const expectedText = (plan: Pick<Plan, 'amount' | 'currency'>): string | null =>
	plan.amount ? `${formatExact(plan.amount)} ${plan.currency ?? ''}`.trim() : null;
