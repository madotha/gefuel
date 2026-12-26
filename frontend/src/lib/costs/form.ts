import type { Cost, CostCategory, CreateCost, UpdateCost } from '#lib/api/client.ts';
import {
	compare,
	convertToVehicle,
	dec,
	decimalPlaces,
	formatDecimal,
	parseDecimal,
	validateFxRate,
	type Decimal
} from '#lib/calc/index.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { mergeFields, type Merged } from '#lib/history/merge.ts';
import { amountText, decimalText, editableNumber } from '#lib/number.ts';
import { localDate, localTime, withOffset } from '#lib/stops/form.ts';

/** The form of a cost as typed: for a new one and for editing. */
export interface CostValues {
	amount: string;
	/** Empty: not chosen yet. */
	category: CostCategory | '';
	title: string;
	/** `YYYY-MM-DD`. */
	date: string;
	odometer_km: string;
	vendor: string;
	currency: string;
	/** Empty: the server finds it. */
	fx_rate: string;
	/** Editing: gives up the stored rate for the ECB's of the date. */
	fx_refresh: boolean;
	period_from: string;
	period_until: string;
	warranty_until: string;
	warranty_km: string;
	/** Separated by commas. */
	tags: string;
	note: string;
	/** The ID of the plan that a new cost completes; empty: none. */
	completes: string;
}
export type CostField = keyof CostValues;

export const emptyCost = (currency: string, now: Date): CostValues => ({
	amount: '',
	category: '',
	title: '',
	date: localDate(now),
	odometer_km: '',
	vendor: '',
	currency,
	fx_rate: '',
	fx_refresh: false,
	period_from: '',
	period_until: '',
	warranty_until: '',
	warranty_km: '',
	tags: '',
	note: '',
	completes: ''
});

/** A stored cost in the form. */
export function valuesOfCost(cost: Cost, vehicleCurrency: string): CostValues {
	const number = (value: string | null | undefined) => (value ? editableNumber(value) : '');
	return {
		amount: number(cost.amount),
		category: cost.category,
		title: cost.title ?? '',
		date: cost.local_date,
		odometer_km: number(cost.odometer_km),
		vendor: cost.vendor ?? '',
		currency: cost.currency ?? vehicleCurrency,
		fx_rate: cost.fx_source === 'manual' ? number(cost.fx_rate) : '',
		fx_refresh: false,
		period_from: cost.period_from ?? '',
		period_until: cost.period_until ?? '',
		warranty_until: cost.warranty_until ?? '',
		warranty_km: number(cost.warranty_km),
		tags: cost.tags.join(', '),
		note: cost.note ?? '',
		// Which plan it completed stays as it is.
		completes: ''
	};
}

export const isTouched = (values: CostValues, start: CostValues): boolean =>
	(Object.keys(start) as CostField[]).some((field) => values[field] !== start[field]);

const currencyOf = (values: Pick<CostValues, 'currency'>) => values.currency.trim().toUpperCase();

const tagsOf = (values: Pick<CostValues, 'tags'>): string[] =>
	values.tags
		.split(',')
		.map((tag) => tag.trim())
		.filter(Boolean);

const amount = (typed: string): Decimal | null => {
	const text = amountText(typed);
	return text === null ? null : parseDecimal(text);
};

/** The amount in the vehicle's currency with this rate; null while something of it is missing. */
export function inVehicleCurrency(
	values: CostValues,
	rate: string | null,
	vehicleCurrency: string
): string | null {
	const [paid, by] = [amount(values.amount), rate === null ? null : amount(rate)];
	if (paid === null || by === null || validateFxRate(by) !== null) return null;
	return formatDecimal(convertToVehicle(paid, by, currencyDecimals(vehicleCurrency)));
}

/** What stands below "more details" and is filled in: it must not stay hidden. */
export const hasDetails = (values: CostValues, vehicleCurrency: string): boolean =>
	currencyOf(values) !== vehicleCurrency ||
	(
		[
			'vendor',
			'fx_rate',
			'period_from',
			'period_until',
			'warranty_until',
			'warranty_km',
			'tags',
			'note'
		] as const
	).some((field) => values[field] !== '');

/** The fields below "more details". */
export const detailFields: readonly string[] = [
	'vendor',
	'currency',
	'fx_rate',
	'period_from',
	'period_until',
	'warranty_until',
	'warranty_km',
	'tags',
	'note'
];

export type CostBody = Required<Omit<CreateCost, 'id' | 'completes'>>;

export interface CostContext {
	vehicleCurrency: string;
	now: Date;
	/** The instant as sent or stored before: it stays while the date does, so a repeat is a repeat and an edit moves nothing. */
	exactAt?: string | null;
}

export type CheckedCost =
	{ body: CostBody; errors: null } | { body: null; errors: Record<string, string> };

const TOTAL_LIMIT = dec('1000000000');
const ODOMETER_LIMIT = dec('10000000');

/** A typed number that is checked: what is sent, or a code like the server's. Both null: nothing is typed. */
export interface CheckedNumber {
	value: Decimal | null;
	error: string | null;
}

export function checkAmount(typed: string, currency: string): CheckedNumber {
	if (typed.trim() === '') return { value: null, error: null };
	const value = amount(typed);
	let error: string | null = null;
	if (value === null) error = 'invalid_number';
	// "1.200" can be meant as 1200: with zeros at the end, too, it is asked about and never saved as 1.20.
	else if (Math.max(decimalPlaces(value), value.scale === 3 ? 3 : 0) > currencyDecimals(currency))
		error = 'too_many_decimals';
	else if (compare(value, TOTAL_LIMIT) >= 0) error = 'too_large';
	return { value, error };
}

export function checkKm(typed: string): CheckedNumber {
	if (typed.trim() === '') return { value: null, error: null };
	const text = decimalText(typed);
	const value = text === null ? null : parseDecimal(text);
	let error: string | null = null;
	if (value === null) error = 'invalid_number';
	else if (compare(value, ODOMETER_LIMIT) >= 0) error = 'out_of_range';
	else if (decimalPlaces(value) > 1) error = 'too_many_decimals';
	return { value, error };
}

const DAY_MS = 86_400_000;

/** The date with a time: the one it had, else the time of entry, which the form does not ask for. */
function instantOf(date: string, { now, exactAt }: CostContext): string | null {
	if (exactAt?.slice(0, 10) === date) return exactAt;
	const time = exactAt?.slice(11, 16) ?? localTime(now).slice(11);
	return /^\d{4}-\d{2}-\d{2}$/.test(date) ? withOffset(`${date}T${time}`) : null;
}

/** The body for the API, or the fields that cannot be sent (codes like the server's). The server checks the rest. */
export function checkCost(values: CostValues, context: CostContext): CheckedCost {
	const errors: Record<string, string> = {};
	const currency = currencyOf(values);
	if (currency === '') errors.currency = 'required';
	if (values.category === '') errors.category = 'required';

	const { value: paid, error: wrongAmount } = checkAmount(values.amount, currency);
	if (wrongAmount) errors.amount = wrongAmount;

	let rate: Decimal | null = null;
	// Without an amount the form does not show the rate, so nothing is said about it.
	const converts = currency !== context.vehicleCurrency && values.amount.trim() !== '';
	if (converts && values.fx_rate.trim() !== '') {
		rate = amount(values.fx_rate);
		const wrong = rate === null ? { code: 'invalid_number' } : validateFxRate(rate);
		if (wrong) errors.fx_rate = wrong.code;
	}

	const kilometres = (field: 'odometer_km' | 'warranty_km'): Decimal | null => {
		const { value, error } = checkKm(values[field]);
		if (error) errors[field] = error;
		return value;
	};
	const [odometer, warrantyKm] = [kilometres('odometer_km'), kilometres('warranty_km')];
	// The distance typed in place of the reading at which it ends.
	if (odometer && warrantyKm && compare(warrantyKm, odometer) <= 0)
		errors.warranty_km = 'not_above_odometer';

	const at = instantOf(values.date, context);
	if (at === null) errors.date = 'required';
	else if (Date.parse(at) > context.now.getTime() + DAY_MS) errors.date = 'out_of_range';
	if (values.warranty_until !== '' && values.date !== '' && values.warranty_until < values.date)
		errors.warranty_until = 'before_date';
	if (
		values.period_from !== '' &&
		values.period_until !== '' &&
		values.period_until < values.period_from
	)
		errors.period_until = 'before_start';

	if (at === null || values.category === '' || Object.keys(errors).length > 0)
		return { body: null, errors };
	const text = (value: Decimal | null) => (value === null ? null : formatDecimal(value));
	return {
		body: {
			occurred_at: at,
			category: values.category,
			title: values.title.trim() || null,
			vendor: values.vendor.trim() || null,
			amount: text(paid),
			currency,
			// Without an amount there is nothing to convert.
			fx_rate: paid === null ? null : text(rate),
			odometer_km: text(odometer),
			period_from: values.period_from || null,
			period_until: values.period_until || null,
			warranty_until: values.warranty_until || null,
			warranty_km: text(warrantyKm),
			tags: tagsOf(values),
			note: values.note.trim() || null
		},
		errors: null
	};
}

// ---- Editing ----

/** What a conflict compares and names. Some are several inputs that only make sense together. */
const editFields = {
	amount: ['amount'],
	category: ['category'],
	title: ['title'],
	date: ['date'],
	odometer: ['odometer_km'],
	vendor: ['vendor'],
	currency: ['currency', 'fx_rate', 'fx_refresh'],
	period: ['period_from', 'period_until'],
	warranty: ['warranty_until', 'warranty_km'],
	tags: ['tags'],
	note: ['note']
} as const satisfies Record<string, readonly CostField[]>;
export type CostEditField = keyof typeof editFields;

/** Without zeros at the end. */
const plain = (number: string): string =>
	number.includes('.') ? number.replace(/\.?0+$/, '') : number;
/** A typed amount as the server would store it, so "50" and "50,0" are the same. */
export const money = (typed: string) => plain(amountText(typed) ?? typed.trim());
export const km = (typed: string) => plain(decimalText(typed) ?? typed.trim());

function canonical(field: CostEditField, form: CostValues): string {
	switch (field) {
		case 'amount':
			return money(form.amount);
		case 'odometer':
			return km(form.odometer_km);
		case 'currency':
			return `${currencyOf(form)} ${money(form.fx_rate)}${form.fx_refresh ? ' refresh' : ''}`;
		case 'period':
			return `${form.period_from} ${form.period_until}`;
		case 'warranty':
			return `${form.warranty_until} ${km(form.warranty_km)}`;
		case 'tags':
			return tagsOf(form).join(',');
		default:
			return form[field].trim();
	}
}

/** After a version conflict, see `mergeFields`. */
export const mergeCost = (
	base: CostValues,
	typed: CostValues,
	current: CostValues
): Merged<CostValues, CostEditField> => mergeFields(editFields, canonical, base, typed, current);

/** The body of an edit. `stored`: the cost the form started with. */
export function costEditBody(
	body: CostBody,
	values: CostValues,
	stored: Cost,
	vehicleCurrency: string
): UpdateCost {
	const { fx_rate, ...rest } = body;
	const start = valuesOfCost(stored, vehicleCurrency);
	const sameCurrency = stored.currency != null && body.currency === stored.currency;
	const rateKept = sameCurrency && money(values.fx_rate) === money(start.fx_rate);
	// Asked for, or a typed rate was emptied: without a word the server would keep the old one.
	const refresh = sameCurrency && fx_rate === null && (values.fx_refresh || !rateKept);
	return {
		...rest,
		// Left out, the cost keeps its rate and where it came from.
		...(rateKept || fx_rate === null ? {} : { fx_rate }),
		...(refresh ? { refresh_fx_rate: true } : {}),
		// A tag with a comma in it (from the API) is one tag as long as nobody touches the tags.
		tags: values.tags === start.tags ? stored.tags : body.tags,
		version: stored.version
	};
}
