import type { CostCategory, CreatePlan, Plan, PlanKind } from '#lib/api/client.ts';
import { formatDecimal, isPositive, type Decimal } from '#lib/calc/index.ts';
import { checkAmount, checkKm, km, money } from '#lib/costs/form.ts';
import { mergeFields, type Merged } from '#lib/history/merge.ts';
import { editableNumber } from '#lib/number.ts';

/** The form of a plan as typed: a date that comes due, or a contract; a new one and editing. */
export interface PlanValues {
	/** Empty: not chosen yet. */
	category: CostCategory | '';
	title: string;
	/** `YYYY-MM-DD`; of a contract the next payment. */
	due_date: string;
	due_km: string;
	repeat_months: string;
	repeat_km: string;
	/** Empty: as it fits the category. */
	repeat_from: 'done' | 'schedule' | '';
	lead_days: string;
	lead_km: string;
	amount: string;
	currency: string;
	auto_log: boolean;
	provider: string;
	contract_number: string;
	term_start: string;
	term_end: string;
	notice_months: string;
	renew_months: string;
	owner_only: boolean;
}
export type PlanField = keyof PlanValues;

/** The kinds that a contract can have; one that has another keeps it. */
export const contractKinds: readonly CostCategory[] = [
	'insurance',
	'finance',
	'membership',
	'service',
	'parking',
	'tax',
	'other'
];

export const emptyPlan = (kind: PlanKind, currency: string, owner: boolean): PlanValues => ({
	category: '',
	title: '',
	due_date: '',
	due_km: '',
	repeat_months: '',
	repeat_km: '',
	repeat_from: '',
	lead_days: '',
	lead_km: '',
	amount: '',
	currency,
	auto_log: false,
	provider: '',
	contract_number: '',
	term_start: '',
	term_end: '',
	notice_months: '',
	renew_months: '',
	// As the server does it: a contract is the owner's own business until they share it.
	owner_only: kind === 'contract' && owner
});

/** A stored plan in the form. */
export function valuesOfPlan(plan: Plan, vehicleCurrency: string): PlanValues {
	const number = (value: string | number | null | undefined) =>
		value == null ? '' : editableNumber(String(value));
	return {
		category: plan.category,
		title: plan.title ?? '',
		due_date: plan.due_date ?? '',
		due_km: number(plan.due_km),
		repeat_months: number(plan.repeat_months),
		repeat_km: number(plan.repeat_km),
		repeat_from: plan.repeat_from,
		lead_days: number(plan.lead_days),
		lead_km: number(plan.lead_km),
		amount: number(plan.amount),
		currency: plan.currency ?? vehicleCurrency,
		auto_log: plan.auto_log,
		provider: plan.provider ?? '',
		contract_number: plan.contract_number ?? '',
		term_start: plan.term_start ?? '',
		term_end: plan.term_end ?? '',
		notice_months: number(plan.notice_months),
		renew_months: number(plan.renew_months),
		owner_only: plan.owner_only
	};
}

export const isTouched = (values: PlanValues, start: PlanValues): boolean =>
	(Object.keys(start) as PlanField[]).some((field) => values[field] !== start[field]);

const currencyOf = (values: Pick<PlanValues, 'currency'>) => values.currency.trim().toUpperCase();

/** What is paid or due on fixed days counts from the last day; a service from the day it was done. */
const bySchedule: readonly string[] = [
	'insurance',
	'tax',
	'finance',
	'membership',
	'toll',
	'parking'
];
export const repeatFrom = (
	values: Pick<PlanValues, 'repeat_from' | 'category'>
): 'done' | 'schedule' =>
	values.repeat_from || (bySchedule.includes(values.category) ? 'schedule' : 'done');

/** The app can enter the payment itself: on a day, with an amount, and not by kilometres. */
export const canEnterItself = (
	values: Pick<PlanValues, 'due_date' | 'due_km' | 'amount'>
): boolean => values.due_date !== '' && values.due_km.trim() === '' && values.amount.trim() !== '';

/** The fields below "more details", by kind. */
export const detailFields: Record<PlanKind, readonly PlanField[]> = {
	task: ['repeat_from', 'lead_days', 'lead_km', 'amount', 'currency', 'auto_log', 'owner_only'],
	contract: ['contract_number', 'term_start', 'lead_days', 'currency', 'auto_log', 'owner_only']
};

/** Something is filled in there: it must not stay hidden. */
export const hasDetails = (kind: PlanKind, values: PlanValues, start: PlanValues): boolean =>
	detailFields[kind].some((field) => values[field] !== start[field]);

export type PlanBody = Required<Omit<CreatePlan, 'id' | 'kind'>>;
export type CheckedPlan =
	{ body: PlanBody; errors: null } | { body: null; errors: Record<string, string> };

export interface PlanContext {
	kind: PlanKind;
	/** Nothing was due before the edit: then nothing has to be. */
	idle?: boolean;
}

/** The body for the API, or the fields that cannot be sent (codes like the server's). The server checks the rest. */
export function checkPlan(values: PlanValues, { kind, idle = false }: PlanContext): CheckedPlan {
	const errors: Partial<Record<PlanField, string>> = {};
	const contract = kind === 'contract';
	const currency = currencyOf(values);
	if (values.category === '') errors.category = 'required';
	if (currency === '') errors.currency = 'required';

	const count = (field: PlanField, least: number, most: number): number | null => {
		const typed = String(values[field]).trim();
		if (typed === '') return null;
		const whole = /^\d{1,4}$/.test(typed) ? Number(typed) : null;
		if (whole === null) errors[field] = 'invalid_number';
		else if (whole < least || whole > most) errors[field] = 'out_of_range';
		return whole;
	};
	const kilometres = (field: 'due_km' | 'repeat_km' | 'lead_km'): Decimal | null => {
		const { value, error } = checkKm(values[field]);
		if (error) errors[field] = error;
		return value;
	};
	const amount = checkAmount(values.amount, currency);
	if (amount.error) errors.amount = amount.error;

	const date = values.due_date || null;
	const dueKm = contract ? null : kilometres('due_km');
	if (!contract && !idle && date === null && values.due_km.trim() === '')
		errors.due_date = 'required';
	// What belongs to a field that is empty is not shown, so it is not sent either.
	const repeats = date !== null || idle;
	const repeatMonths = repeats ? count('repeat_months', 1, 240) : null;
	const repeatKm = !contract && (dueKm !== null || idle) ? kilometres('repeat_km') : null;
	if (repeatKm && !isPositive(repeatKm)) errors.repeat_km = 'out_of_range';
	const end = contract ? values.term_end || null : null;
	const start = contract ? values.term_start || null : null;
	const notice = end ? count('notice_months', 0, 60) : null;
	const renew = end ? count('renew_months', 1, 240) : null;
	if (start && end && end < start) errors.term_end = 'out_of_range';
	const leadDays = count('lead_days', 0, 366);
	const leadKm = dueKm === null ? null : kilometres('lead_km');
	const enters = values.auto_log && (canEnterItself(values) || (idle && dueKm === null));

	if (values.category === '' || Object.keys(errors).length > 0) return { body: null, errors };
	const text = (value: Decimal | null) => (value === null ? null : formatDecimal(value));
	return {
		body: {
			category: values.category,
			title: values.title.trim() || null,
			due_date: date,
			due_km: text(dueKm),
			repeat_months: repeatMonths,
			repeat_km: text(repeatKm),
			repeat_from: contract || enters ? 'schedule' : repeatFrom(values),
			lead_days: leadDays,
			lead_km: text(leadKm),
			amount: text(amount.value),
			currency,
			auto_log: enters,
			provider: contract ? values.provider.trim() || null : null,
			contract_number: contract ? values.contract_number.trim() || null : null,
			term_start: start,
			term_end: end,
			notice_months: notice,
			renew_months: renew,
			owner_only: values.owner_only
		},
		errors: null
	};
}

// ---- Editing ----

/** What a conflict compares and names. Some are several inputs that only make sense together. */
const editFields = {
	category: ['category'],
	title: ['title'],
	due: ['due_date', 'due_km'],
	repeat: ['repeat_months', 'repeat_km', 'repeat_from'],
	lead: ['lead_days', 'lead_km'],
	amount: ['amount', 'currency'],
	auto_log: ['auto_log'],
	provider: ['provider'],
	contract_number: ['contract_number'],
	term: ['term_start', 'term_end', 'renew_months'],
	notice: ['notice_months'],
	owner_only: ['owner_only']
} as const satisfies Record<string, readonly PlanField[]>;
export type PlanEditField = keyof typeof editFields;

function canonical(field: PlanEditField, form: PlanValues): string {
	switch (field) {
		case 'due':
			return `${form.due_date} ${km(form.due_km)}`;
		case 'repeat':
			return `${form.repeat_months.trim()} ${km(form.repeat_km)} ${repeatFrom(form)}`;
		case 'lead':
			return `${form.lead_days.trim()} ${km(form.lead_km)}`;
		case 'amount':
			return form.amount.trim() === '' ? '' : `${money(form.amount)} ${currencyOf(form)}`;
		case 'term':
			return `${form.term_start} ${form.term_end} ${form.renew_months.trim()}`;
		case 'notice':
			return form.notice_months.trim();
		default:
			return String(form[field]).trim();
	}
}

/** After a version conflict, see `mergeFields`. */
export const mergePlan = (
	base: PlanValues,
	typed: PlanValues,
	current: PlanValues
): Merged<PlanValues, PlanEditField> => mergeFields(editFields, canonical, base, typed, current);
