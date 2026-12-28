import type { Gap } from '#lib/stops/gap.ts';
import type { TripComparison } from '#lib/stops/trips.ts';
import type { StopWarning } from '#lib/stops/warnings.ts';
import type { FieldKey } from './fields.ts';

/** `must`: nothing is imported while it is open. `look`: may stay as it is. `named`: only said, nothing to do. */
export type Severity = 'must' | 'look' | 'named';

export type DoubtCode =
	// must
	| 'missing'
	| 'unreadable'
	/** A formula whose result is not in the file. */
	| 'no_result'
	| 'out_of_range'
	| 'future'
	| 'too_long'
	| 'unknown_currency'
	| 'odometer_order'
	/** Only the server knows it: there is no rate for this currency and day. */
	| 'rate_missing'
	/** The server refuses the value for another reason; `values` holds its field and code. */
	| 'refused'
	// look
	| 'other_currency'
	/** More decimals than the field takes; `values` holds both numbers. */
	| 'decimals'
	/** The amounts of the row do not belong together. */
	| 'paid_below'
	/** The price is 0: free, or not known in the other app. */
	| 'free'
	| 'trip'
	| 'gap'
	/** One of the form's own warnings: `warning` says which. */
	| 'warning'
	/** Another row of the file is the same stop. */
	| 'duplicate'
	// named
	| 'odometer_unknown'
	| 'odometer_added_up';

/**
 * What the page offers: type another value for `field`, leave the row out, keep it as it is, mark "a stop before is
 * missing", choose the currency it was paid in, or say that it was the vehicle's.
 */
export type DoubtAction =
	'change' | 'skip' | 'accept' | 'missed_previous' | 'choose_currency' | 'keep_currency';

export interface Doubt {
	/** Unique within its row together with `field` and the warning's kind. */
	code: DoubtCode;
	severity: Severity;
	field: FieldKey | null;
	actions: DoubtAction[];
	/** Answered with "keep it as it is". */
	settled: boolean;
	/** For the text: numbers as decimal strings, times as instants, codes as they are. */
	values: Record<string, string>;
	/** For the texts the form has already: `warningText`, `gapText`, `apartText`. */
	warning?: StopWarning;
	gap?: Gap;
	trip?: NonNullable<TripComparison['a']>;
}

/** What "keep it as it is" is remembered by. Another warning, or the same at another field, asks again. */
export const doubtKey = ({ code, field, warning }: Pick<Doubt, 'code' | 'field' | 'warning'>) =>
	[code, warning?.kind ?? field ?? ''].join(':');

export const must = (
	code: DoubtCode,
	field: FieldKey | null,
	values: Record<string, string> = {}
): Doubt => ({
	code,
	severity: 'must',
	field,
	actions: ['change', 'skip'],
	settled: false,
	values
});

export const look = (
	code: DoubtCode,
	field: FieldKey | null,
	more: Partial<Pick<Doubt, 'values' | 'warning' | 'gap' | 'trip' | 'actions'>> = {}
): Doubt => ({
	code,
	severity: 'look',
	field,
	actions: ['accept', 'change', 'skip'],
	settled: false,
	values: {},
	...more
});

export const named = (code: DoubtCode, field: FieldKey | null): Doubt => ({
	code,
	severity: 'named',
	field,
	actions: [],
	settled: true,
	values: {}
});
