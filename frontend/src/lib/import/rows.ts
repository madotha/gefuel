import type { FuelStop, FuelType, Station, Vehicle } from '#lib/api/client.ts';
import {
	add,
	compare,
	computePricing,
	convertToVehicle,
	dec,
	decimalPlaces,
	divRound,
	formatDecimal,
	isPositive,
	mul,
	paidTotalWithCoupon,
	parseDecimal,
	roundHalfAway,
	sub,
	totalFromPricePerL,
	type Decimal
} from '#lib/calc/index.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { amountText, decimalText } from '#lib/number.ts';
import { asStored } from '#lib/offline/provisional.ts';
import {
	checkStop,
	emptyStop,
	isFreeStop,
	preview,
	type StopBody,
	type StopValues,
	valuesOfBody
} from '#lib/stops/form.ts';
import { nameKey as stationKey, pick } from '#lib/stops/stations.ts';
import { uuidv7 } from '#lib/uuid.ts';
import { classify, type LeftReason, type StopCells } from './classify.ts';
import { cashStep, currenciesIn, currencyCode, priceIn } from './currencies.ts';
import { readDate, type DateOrder } from './dates.ts';
import { doubtKey, look, must, named, type Doubt } from './doubt.ts';
import {
	columnOf,
	columnSeparator,
	isDescending,
	reviewColumns,
	yesOrNo,
	type Match
} from './match.ts';
import { fit, numberText, type Fitted } from './numbers.ts';
import { ownRow } from './own.ts';
import type { FieldKey } from './fields.ts';
import type { Sheet } from './structure.ts';
import type { Cell } from './table.ts';

/** What the person said about one sheet. Left out: not said (yet). */
export interface Answers {
	/** Only where the dates do not say it themselves. */
	dateOrder?: DateOrder;
	/** `HH:mm` for rows without a time. */
	time?: string;
	/** Of all amounts without a currency of their own; else the vehicle's. */
	currency?: string;
	/**
	 * Unknown readings are added up from the last known one and trip A. This text goes into the note of each, because the
	 * number was not read from the odometer.
	 */
	addUpNote?: string;
}

/** What the person said about one row. Full or not is `values.full_tank`: "yes" or "no". */
export interface RowChange {
	/** true: left out. false: taken although it is there already. */
	skip?: boolean;
	/** Typed instead of the cell; empty: there is nothing. */
	values?: Partial<Record<FieldKey, string>>;
	/** The doubts that may stay, by their `doubtKey`; "it was the vehicle's currency" is one, too. */
	accepted?: string[];
	missedPrevious?: boolean;
	/** It was paid in another currency at this price; the amount paid is in the vehicle's. */
	foreign?: { currency: string; price_per_l: string };
}

/** By the row, from 0. */
export type Changes = ReadonlyMap<number, RowChange>;

/** The vehicle the rows go to; for a new one what is chosen for it, and nothing else. */
export interface Target {
	vehicle: Pick<Vehicle, 'currency' | 'fuel_type' | 'vehicle_kind'> &
		Partial<Pick<Vehicle, 'tank_capacity_l'>>;
	/** All its stops. */
	stops: readonly FuelStop[];
	stations: readonly Station[];
	now: Date;
}

export interface ImportOptions {
	answers: Answers;
	changes: Changes;
	target: Target;
	/** Always the same UUIDv7 for the same row: a repeated import has to be the same request. See `rowIds`. */
	idOf: (row: number) => string;
}

export interface ImportRow {
	/** From 0; the sheet shows one more. */
	row: number;
	/** As the form holds it, for the screen; null when no time could be read. */
	values: StopValues;
	/** The request; null while something must be settled. */
	stop: (StopBody & { id: string }) | null;
	/** The same in the shape of a stored stop. */
	shown: FuelStop | null;
	doubts: Doubt[];
	/** Not imported: the person said so, or the stop is there already (`duplicateOf`). */
	skipped: 'person' | 'duplicate' | null;
	/** The ID of the vehicle's stop that is the same. */
	duplicateOf: string | null;
	/** The day is known although the row is not usable (yet). */
	at: string | null;
}

/** For the purchase date and reading of a new vehicle; never written to an existing one. */
export interface StartRow {
	row: number;
	date: string;
	odometer_km: string | null;
	note: string;
	/** Suggested for the switch "the tank was full when bought". */
	tankFull: boolean;
}

export interface ReadRows {
	rows: ImportRow[];
	left: { row: number; reason: LeftReason }[];
	start: StartRow | null;
}

/** IDs that stay the same for as long as the page is open. */
export function rowIds(): (row: number) => string {
	const ids = new Map<number, string>();
	return (row) => {
		const id = ids.get(row) ?? uuidv7();
		ids.set(row, id);
		return id;
	};
}

const DEFAULT_TIME = '12:00';
/** Longest texts the server takes. */
const LONGEST = { station: 100, note: 1000, tag: 30, tags: 10, fuel: 50 };
const ZERO = dec('0');

const cellText = (cell: Cell): string => {
	switch (cell?.kind) {
		case 'text':
			return cell.text;
		case 'number':
			return cell.value;
		case 'date':
			return [cell.date, cell.time?.slice(0, 5)].filter(Boolean).join(' ');
	}
	return '';
};
const oneLine = (text: string): string => text.trim().split(/\s+/).join(' ');
const length = (text: string): number => [...text].length;
const size = (value: Decimal): Decimal =>
	value.units < 0n ? { ...value, units: -value.units } : value;

/** The rows of a sheet as requests, each checked by itself. How they fit together is for `findDoubts`. */
export function readRows(sheet: Sheet, match: Match, options: ImportOptions): ReadRows {
	const { answers, changes } = options;
	if (sheet.own) return readOwn(sheet, options);
	const order = reviewColumns(sheet, match).dateOrder ?? answers.dateOrder ?? 'dmy';
	const { stops, left, start } = classify(sheet, match, order);
	const context = { ...options, sheet, match, fullTank: fullTankRule(sheet, match) };
	const dated = stops.map((stop) => {
		const typed = changes.get(stop.row)?.values?.date;
		return typed === undefined ? stop : { ...stop, date: readDate(typed, order), typed };
	});
	const times = timesOf(dated, sheet, match, options);
	const rows = dated.map((stop) => buildRow(stop, times.get(stop.row) ?? null, context));
	if (answers.addUpNote) addUp(rows, answers.addUpNote, options);
	return { rows, left, start: start && startOf(start, match, sheet) };
}

function startOf({ row, cells, date }: StopCells, match: Match, sheet: Sheet): StartRow {
	const reading = columnOf(match, 'odometer');
	const noteAt = columnOf(match, 'note');
	const cell = reading === null ? null : cells[reading];
	const text =
		cell?.kind === 'text' && reading !== null
			? numberText(cell.text, columnSeparator(sheet, reading), true)
			: cellText(cell ?? null);
	const km = text ? fit(text, 1) : null;
	const note = noteAt === null ? '' : cellText(cells[noteAt] ?? null);
	return {
		row,
		date: date!.date,
		odometer_km: km && formatDecimal(km.value),
		note,
		tankFull:
			/(?:^|[^\p{L}])(?:voll|full)/iu.test(note) &&
			!/(?:nicht|not|halb|half|kein\p{L}*)\s+(?:\p{L}+\s+)?(?:voll|full)/iu.test(note)
	};
}

/** The local time per row. Rows of one day without a time follow each other by a minute, the older one first. */
function timesOf(
	stops: StopCells[],
	sheet: Sheet,
	match: Match,
	{ answers, changes }: ImportOptions
): Map<number, string> {
	const at = columnOf(match, 'time');
	const [hours, minutes] = (answers.time ?? DEFAULT_TIME).split(':').map(Number);
	const taken = new Map<string, number>();
	const times = new Map<number, string>();
	const dated = stops.filter(({ date }) => date !== null);
	if (isDescending(dated.map(({ date }) => date!.date))) dated.reverse();
	for (const { row, cells, date } of dated) {
		const typed = changes.get(row)?.values?.time;
		const cell = at === null ? null : (cells[at] ?? null);
		const clock =
			(typed ?? (cell?.kind === 'date' ? cell.time : cell ? cellText(cell) : null)) || date!.time;
		const [, h, min] = /^(\d{1,2}):(\d{2})/.exec(clock ?? '') ?? [];
		let time = h && Number(h) < 24 && Number(min) < 60 ? `${h.padStart(2, '0')}:${min}` : null;
		if (time === null) {
			const count = taken.get(date!.date) ?? 0;
			taken.set(date!.date, count + 1);
			const minute = Math.min(hours * 60 + minutes + count, 24 * 60 - 1);
			time = [Math.floor(minute / 60), minute % 60]
				.map((part) => String(part).padStart(2, '0'))
				.join(':');
		}
		times.set(row, `${date!.date}T${time}`);
	}
	return times;
}

/** How the empty cells of a column with marks are meant: where only "x" is written, nothing is the opposite. */
function fullTankRule(
	sheet: Sheet,
	match: Match
): (cells: Cell[], typed?: string) => boolean | null {
	const [full, partial] = [columnOf(match, 'full_tank'), columnOf(match, 'partial_fill')];
	const index = full ?? partial;
	const turned = full === null;
	if (index === null) return (_, typed) => (typed === undefined ? true : yesOrNo(typed));
	const header = sheet.headerRow ?? -1;
	const said = new Set(
		sheet.rows.slice(header + 1).map((cells) => yesOrNo(cellText(cells[index] ?? null)))
	);
	const empty = said.has(true) !== said.has(false) ? !said.has(true) : null;
	return (cells, typed) => {
		if (typed !== undefined) return yesOrNo(typed);
		const text = cellText(cells[index] ?? null);
		const answer = text === '' ? empty : yesOrNo(text);
		return answer === null ? null : answer !== turned;
	};
}

/** The fuel a word stands for. */
function fuelOf(text: string): FuelType {
	const word = text.toLowerCase();
	if (/diesel|gazole/.test(word)) return 'diesel';
	if (/\b(?:lpg|autogas|gpl)\b/.test(word)) return 'lpg';
	if (/\b(?:cng|erdgas|biogas)\b/.test(word)) return 'cng';
	return /benzin|petrol|gasoline|super|bleifrei|unleaded|\be(?:5|10)\b|\b9[58]\b/.test(word)
		? 'petrol'
		: 'other';
}

interface Context extends ImportOptions {
	sheet: Sheet;
	match: Match;
	fullTank: (cells: Cell[], typed?: string) => boolean | null;
}

/** The fields of the form's check as the columns are called. */
export const FIELDS: Record<string, FieldKey> = {
	occurred_at: 'date',
	odometer_km: 'odometer',
	trip_a_km: 'trip_a',
	trip_b_km: 'trip_b',
	volume_l: 'volume',
	pump_price_per_l: 'price_per_l',
	paid_total: 'paid',
	paid: 'paid',
	effective: 'effective',
	coupon_per_l: 'coupon_per_l',
	currency: 'currency',
	fx_rate: 'fx_rate'
};
/** The oldest day the server takes. */
const OLDEST = '1886-01-01';

/** Checks a row like a typed stop and puts the request together. */
function finish(
	row: number,
	values: StopValues,
	doubts: Doubt[],
	options: ImportOptions,
	exactAt: string | null = null
): ImportRow {
	const { target, changes, idOf } = options;
	const change = changes.get(row);
	const vehicleCurrency = target.vehicle.currency;
	const checked = checkStop(values, { vehicleCurrency, now: target.now, exactAt });
	for (const [name, code] of Object.entries(checked.errors ?? {})) {
		const field = FIELDS[name] ?? null;
		const told = doubts.filter(({ severity }) => severity === 'must').map((doubt) => doubt.field);
		// Of the amounts one is enough: with a wrong price the form misses all of them.
		if (told.includes(field) || (isAmount(field) && told.some(isAmount))) continue;
		if (code === 'required') doubts.push(must('missing', field));
		else if (code === 'invalid_number') doubts.push(must('unreadable', field));
		else if (name === 'occurred_at') doubts.push(must('future', field));
		else doubts.push(must('out_of_range', field, { reason: code }));
	}
	if (values.occurred_at !== '' && values.occurred_at < OLDEST) {
		doubts.push(must('out_of_range', 'date', { reason: 'out_of_range' }));
	}
	const id = idOf(row);
	const open = doubts.some((doubt) => doubt.severity === 'must');
	const stop = checked.body && !open ? { ...checked.body, id } : null;
	for (const doubt of doubts) {
		if (doubt.severity === 'look') {
			doubt.settled = change?.accepted?.includes(doubtKey(doubt)) ?? false;
		}
	}
	return {
		row,
		values,
		stop,
		shown: stop && storedShape(stop, options),
		doubts,
		skipped: change?.skip ? 'person' : null,
		duplicateOf: null,
		at: checked.body?.occurred_at ?? null
	};
}

const storedShape = (stop: StopBody & { id: string }, { target }: ImportOptions): FuelStop =>
	asStored(
		{
			body: stop,
			vehicle_currency: target.vehicle.currency,
			saved_at: target.now.toISOString()
		},
		null
	).stop;

function buildRow(
	stop: StopCells & { typed?: string },
	at: string | null,
	context: Context
): ImportRow {
	const { row, cells, date } = stop;
	const { sheet, match, answers, changes, target } = context;
	const change = changes.get(row) ?? {};
	const vehicleCurrency = target.vehicle.currency;
	const doubts: Doubt[] = [];

	const cellOf = (key: FieldKey): Cell => {
		const typed = change.values?.[key];
		if (typed !== undefined) return typed.trim() === '' ? null : { kind: 'text', text: typed };
		const index = columnOf(match, key);
		return index === null ? null : (cells[index] ?? null);
	};
	const textAt = (key: FieldKey): string => {
		const cell = cellOf(key);
		if (cell?.kind === 'no_result') doubts.push(must('no_result', key));
		return cellText(cell);
	};
	/** A number as its field takes it; `exact` is what the file holds. */
	const numberAt = (key: FieldKey, decimals: number): (Fitted & { exact: string }) | null => {
		const cell = cellOf(key);
		if (cell === null) return null;
		if (cell.kind === 'no_result') {
			doubts.push(must('no_result', key));
			return null;
		}
		const distance = ['odometer', 'trip_a', 'trip_b'].includes(key);
		let exact: string | null = null;
		if (cell.kind === 'number') exact = cell.value;
		else if (change.values?.[key] !== undefined) {
			exact = (distance ? decimalText : amountText)(cellText(cell));
		} else if (cell.kind === 'text') {
			exact = numberText(cell.text, columnSeparator(sheet, columnOf(match, key)!), distance);
		}
		const fitted = exact === null ? null : fit(exact, decimals);
		if (exact === null || fitted === null) {
			doubts.push(must('unreadable', key, { text: cellText(cell) }));
			return null;
		}
		return { ...fitted, exact };
	};
	const askDecimals = (key: FieldKey, number: ReturnType<typeof numberAt>) => {
		if (!number?.rounded) return;
		const values = { exact: number.exact, value: formatDecimal(number.value) };
		doubts.push(look('decimals', key, { values }));
	};
	const text = (number: { value: Decimal } | null) => plain(number?.value ?? null);

	if (date === null) {
		const cell = stop.typed ?? textAt('date');
		doubts.push(cell ? must('unreadable', 'date', { text: cell }) : must('missing', 'date'));
	}

	// The currency of the row, and whether the note speaks of another one.
	const currencyText = textAt('currency');
	const own = currencyText === '' ? null : currencyCode(currencyText);
	if (currencyText !== '' && own === null) {
		doubts.push(must('unknown_currency', 'currency', { text: currencyText }));
	}
	const currency = own ?? answers.currency ?? vehicleCurrency;
	const note = textAt('note');
	const written = (['price_per_l', 'pump_total', 'effective', 'paid'] as const)
		.map(cellOf)
		.flatMap((cell) => (cell?.kind === 'text' ? currenciesIn(cell.text) : []));
	const others = [...currenciesIn(note), ...written].filter(
		(code) => code !== vehicleCurrency && code !== currency
	);
	const suggested = priceIn(note);
	const foreign = others.length > 0 && currency === vehicleCurrency;
	if (foreign && !change.foreign) {
		const values: Record<string, string> = { note, currency: suggested?.currency ?? others[0] };
		if (suggested && suggested.currency !== vehicleCurrency) values.price_per_l = suggested.price;
		doubts.push(
			look('other_currency', null, {
				values,
				actions: ['choose_currency', 'keep_currency', 'skip']
			})
		);
	}

	const decimals = currencyDecimals(currency);
	const volume = numberAt('volume', 3);
	const price = numberAt('price_per_l', 3);
	const pump = numberAt('pump_total', decimals);
	const effective = numberAt('effective', decimals);
	const paid = numberAt('paid', decimals);
	const given = numberAt('coupon_per_l', 4);
	const coupon = given && given.value.units !== 0n ? given : null;
	const givenTotal = numberAt('coupon_total', decimals);
	const couponTotal = givenTotal && givenTotal.value.units !== 0n ? givenTotal : null;
	askDecimals('volume', volume);
	askDecimals('coupon_per_l', coupon);
	// A converted price has any number of decimals: with the question about the currency that is said already.
	if (!foreign) askDecimals('price_per_l', price);

	const values: StopValues = {
		...emptyStop(currency, target.now),
		occurred_at: at ?? '',
		volume_l: text(volume),
		coupon: coupon !== null,
		coupon_per_l: text(coupon)
	};
	let discountExplains = false;
	if (price) {
		values.price_entry = 'unit';
		values.pump_price_per_l = text(price);
		values.paid_total = paidBeside();
	} else if (pump) {
		askDecimals('pump_total', pump);
		const after =
			volume && paidTotalWithCoupon(pump.value, volume.value, coupon?.value ?? null, decimals);
		if (couponTotal && !coupon) {
			askDecimals('coupon_total', couponTotal);
			values.effective = text(pump);
			values.paid = paid ? text(paid) : plain(sub(pump.value, couponTotal.value));
			discountExplains = !paid || apart(sub(pump.value, couponTotal.value), paid.value, currency);
		} else {
			values.pump_total = text(pump);
			values.paid = plain(after);
			if (paid && after && compare(paid.value, after) !== 0) {
				values.effective = values.paid;
				values.paid = text(paid);
			}
		}
		askDecimals('paid', paid);
	} else if (paid || effective) {
		askDecimals('paid', paid);
		values.paid = text(paid ?? effective);
		if (paid && couponTotal && !coupon) {
			askDecimals('coupon_total', couponTotal);
			values.effective = plain(add(paid.value, couponTotal.value));
			discountExplains = true;
		} else if (paid && effective && compare(paid.value, effective.value) !== 0) {
			askDecimals('effective', effective);
			values.effective = text(effective);
		}
	} else if (!doubts.some(({ field }) => isAmount(field))) {
		doubts.push(must('missing', 'price_per_l'));
	}

	/** Beside a price per litre an amount counts only when it differs from the calculated one. */
	function paidBeside(): string {
		if (!price || !volume || !isPositive(volume.value)) return text(paid);
		const total = totalFromPricePerL(volume.value, price.value, decimals);
		const calculated = paidTotalWithCoupon(total, volume.value, coupon?.value ?? null, decimals);
		const amount = paid ?? effective;
		if (!amount && couponTotal && !coupon) {
			askDecimals('coupon_total', couponTotal);
			discountExplains = true;
			return plain(sub(total, couponTotal.value));
		}
		if (!amount) return '';
		if (couponTotal && !coupon) {
			discountExplains = apart(sub(total, couponTotal.value), amount.value, currency);
		}
		if (amount.rounded) {
			// A formula in the sheet: its many decimals are the ones of litres x price, and rounding them is calculating.
			const net = sub(dec(price.exact), coupon?.value ?? ZERO);
			const off = size(sub(dec(amount.exact), mul(volume.value, net)));
			if (compare(off, dec('0.0051')) >= 0) askDecimals(paid ? 'paid' : 'effective', amount);
		}
		return compare(amount.value, calculated) === 0 ? '' : text(amount);
	}

	if (change.foreign) {
		convert(values, change.foreign, vehicleCurrency, doubts);
	} else if (currency !== vehicleCurrency) {
		const rate = numberAt('fx_rate', 8);
		askDecimals('fx_rate', rate);
		values.fx_rate = text(rate);
	}

	const reading = numberAt('odometer', 1);
	askDecimals('odometer', reading);
	values.odometer_km = kilometres(reading?.value ?? null);
	const unreadable = doubts.some(({ field }) => field === 'odometer');
	values.odometer_unknown = reading === null && !unreadable;
	if (values.odometer_unknown) doubts.push(named('odometer_unknown', 'odometer'));
	for (const key of ['trip_a', 'trip_b'] as const) {
		const trip = numberAt(key, 1);
		askDecimals(key, trip);
		values[`${key}_km`] = kilometres(trip?.value ?? null);
	}

	const isFull = context.fullTank(cells, change.values?.full_tank);
	if (isFull === null) doubts.push(must('missing', 'full_tank'));
	values.is_full = isFull ?? true;
	const missed = textAt('missed_previous');
	const missedBefore = missed === '' ? false : yesOrNo(missed);
	if (missedBefore === null) doubts.push(must('unreadable', 'missed_previous', { text: missed }));
	values.missed_previous = change.missedPrevious ?? missedBefore ?? false;

	const station = oneLine(textAt('station'));
	if (length(station) > LONGEST.station) doubts.push(must('too_long', 'station'));
	Object.assign(values, stationOf(station, target.stations));
	const fuel = oneLine(textAt('fuel'));
	const type = fuel === '' ? target.vehicle.fuel_type : fuelOf(fuel);
	if (type !== target.vehicle.fuel_type || type === 'other') {
		values.fuel_type = fuel === '' ? '' : type;
		if (fuel !== '' && type === 'other') values.fuel_type_other = fuel;
		if (length(values.fuel_type_other) > LONGEST.fuel) doubts.push(must('too_long', 'fuel'));
	}
	values.tags = textAt('tags').split(/[,;]/).map(oneLine).filter(Boolean).join(', ');
	checkTags(values, doubts);
	const lines = match.columns
		.filter(({ use, index }) => use === 'note_line' && cells[index])
		.map(({ index }) => {
			const header = sheet.columns.find((column) => column.index === index)?.header;
			return [header, cellText(cells[index])].filter(Boolean).join(': ');
		});
	values.note = [note, ...lines].filter(Boolean).join('\n');
	if (length(values.note) > LONGEST.note) doubts.push(must('too_long', 'note'));

	const seen = discountExplains ? null : preview(values, vehicleCurrency);
	if (seen?.paid && seen.effective && !change.foreign) {
		const below = sub(dec(seen.effective), dec(seen.paid));
		if (compare(below, dec(cashStep(currency))) > 0) {
			const amounts = { paid: seen.paid, effective: seen.effective, currency };
			doubts.push(look('paid_below', 'paid', { values: amounts }));
		}
	}
	// Other apps write 0 also where the price was not known.
	if (isFreeStop(values)) doubts.push(look('free', 'paid'));
	return finish(row, values, doubts, context);
}

const isAmount = (field: FieldKey | null): boolean =>
	field !== null && ['price_per_l', 'pump_total', 'effective', 'paid'].includes(field);

const plain = (value: Decimal | null): string => (value === null ? '' : formatDecimal(value));

/** The form reads "12.345" km as twelve thousand; a number of a file means what it says. */
const kilometres = (value: Decimal | null): string =>
	value === null ? '' : formatDecimal(roundHalfAway(value, decimalPlaces(value)));

/** Not further apart than the till rounds. */
const apart = (a: Decimal, b: Decimal, currency: string): boolean =>
	compare(size(sub(a, b)), dec(cashStep(currency))) <= 0;

function checkTags(values: StopValues, doubts: Doubt[]): void {
	const tags = values.tags.split(', ');
	if (tags.length > LONGEST.tags || tags.some((tag) => length(tag) > LONGEST.tag)) {
		doubts.push(must('too_long', 'tags'));
	}
}

/** A name that is one of the vehicle's stations takes its place, too; with two of that name nobody knows which. */
function stationOf(
	name: string,
	stations: readonly Station[]
): Pick<StopValues, 'station_name' | 'station_lat' | 'station_lon' | 'station_osm_id'> {
	const same =
		name === '' ? [] : stations.filter((each) => stationKey(each.name) === stationKey(name));
	const place = same.length === 1 ? pick(same[0]) : null;
	return {
		station_lat: '',
		station_lon: '',
		station_osm_id: '',
		...place,
		station_name: name
	};
}

/**
 * A stop abroad whose row holds converted amounts: the price per litre becomes the real one, the amount paid in the
 * vehicle's currency stays to the cent, and the rate follows from both. A discount is converted with it.
 */
function convert(
	values: StopValues,
	foreign: NonNullable<RowChange['foreign']>,
	vehicleCurrency: string,
	doubts: Doubt[]
): void {
	const currency = currencyCode(foreign.currency);
	const typed = amountText(foreign.price_per_l);
	const price = typed === null ? null : parseDecimal(typed);
	if (currency === null) {
		doubts.push(must('unknown_currency', 'currency', { text: foreign.currency }));
		return;
	}
	if (price === null || !isPositive(price)) {
		doubts.push(must('unreadable', 'price_per_l', { text: foreign.price_per_l }));
		return;
	}
	const paidText = preview(values, vehicleCurrency)?.paid;
	const volume = parseDecimal(values.volume_l);
	// Without litres or an amount the row is asked about for that already.
	if (!paidText || volume === null || !isPositive(volume)) return;
	const paid = dec(paidText);
	const off = values.coupon ? parseDecimal(values.coupon_per_l) : null;
	const decimals = currencyDecimals(currency);
	const rough = divRound(add(paid, off ? mul(volume, off) : ZERO), mul(volume, price), 8);
	const coupon = off && isPositive(rough) ? divRound(off, rough, 4) : null;
	const there = computePricing({
		volumeL: volume,
		price: { kind: 'unit', value: price },
		couponPerL: coupon && isPositive(coupon) ? coupon : null,
		paid: { kind: 'calculated' },
		currencyDecimals: decimals
	});
	values.currency = currency;
	values.price_entry = 'unit';
	values.pump_price_per_l = formatDecimal(price);
	values.paid_total = '';
	values.coupon = coupon !== null && isPositive(coupon);
	values.coupon_per_l = values.coupon ? plain(coupon) : '';
	// The check of the whole row says what is wrong with the price.
	if (!there.ok) return;
	const rate = divRound(paid, there.value.paidTotal, 8);
	values.fx_rate = formatDecimal(rate);
	const back = convertToVehicle(there.value.paidTotal, rate, currencyDecimals(vehicleCurrency));
	if (compare(back, paid) !== 0) doubts.push(must('out_of_range', 'fx_rate', { reason: 'rate' }));
}

/** Unknown readings from the one before and trip A, oldest first; only as long as every trip is known. */
function addUp(rows: ImportRow[], text: string, options: ImportOptions): void {
	let last: Decimal | null = null;
	const dated = rows
		.filter(({ values }) => values.occurred_at !== '')
		.sort((a, b) => (a.values.occurred_at < b.values.occurred_at ? -1 : 1));
	for (const item of dated) {
		const { values } = item;
		const trip = parseDecimal(values.trip_a_km);
		if (!values.odometer_unknown) last = parseDecimal(values.odometer_km);
		else {
			last = last && trip && add(last, trip);
			if (last === null) continue;
			const added = {
				...values,
				odometer_km: kilometres(last),
				odometer_unknown: false,
				note: [values.note, text].filter(Boolean).join('\n')
			};
			const doubts = item.doubts.filter(({ code }) => code !== 'odometer_unknown');
			doubts.push(named('odometer_added_up', 'odometer'));
			if (length(added.note) > LONGEST.note) doubts.push(must('too_long', 'note'));
			rows[rows.indexOf(item)] = finish(item.row, added, doubts, options);
		}
	}
}

const INSTANT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?(?:Z|[+-]\d{2}:\d{2})$/i;

/** Gefuel's own export: nothing to recognise, and the exact times, prices and rates stay. */
function readOwn(sheet: Sheet, options: ImportOptions): ReadRows {
	const result: ReadRows = { rows: [], left: [], start: null };
	const vehicleCurrency = options.target.vehicle.currency;
	sheet.rows.forEach((cells, row) => {
		if (row === 0) return;
		if (cells.every((cell) => cell === null)) {
			result.left.push({ row, reason: 'empty' });
			return;
		}
		const { body } = ownRow(cells, vehicleCurrency);
		const values = valuesOfBody(body, vehicleCurrency);
		const doubts: Doubt[] = [];
		const typed = options.changes.get(row)?.values ?? {};
		// A spreadsheet program that saved the file again may have written the times its own way.
		let exact: string | null = INSTANT.test(body.occurred_at) ? body.occurred_at : null;
		if (exact === null || typed.date !== undefined) {
			const text = typed.date ?? body.occurred_at;
			const day = readDate(text, 'dmy');
			exact = null;
			values.occurred_at = day ? `${day.date}T${day.time?.slice(0, 5) ?? DEFAULT_TIME}` : '';
			if (!day) doubts.push(must('unreadable', 'date', { text }));
		}
		for (const [key, text] of Object.entries(typed)) {
			const name = OWN_VALUES[key as FieldKey];
			if (name) Object.assign(values, { [name]: text });
			if (key === 'odometer') values.odometer_unknown = text.trim() === '';
			if (key === 'coupon_per_l') values.coupon = text.trim() !== '';
			if (key === 'full_tank') values.is_full = yesOrNo(text) ?? values.is_full;
		}
		values.missed_previous = options.changes.get(row)?.missedPrevious ?? values.missed_previous;
		if (currencyCode(values.currency) === null) {
			doubts.push(must('unknown_currency', 'currency', { text: values.currency }));
		}
		if (length(values.station_name) > LONGEST.station) doubts.push(must('too_long', 'station'));
		if (length(values.note) > LONGEST.note) doubts.push(must('too_long', 'note'));
		if (values.odometer_unknown) doubts.push(named('odometer_unknown', 'odometer'));
		result.rows.push(finish(row, values, doubts, options, exact));
	});
	return result;
}

/** What can be typed for a row of the own export, as the form calls it. */
const OWN_VALUES: Partial<Record<FieldKey, keyof StopValues>> = {
	odometer: 'odometer_km',
	trip_a: 'trip_a_km',
	trip_b: 'trip_b_km',
	volume: 'volume_l',
	price_per_l: 'pump_price_per_l',
	paid: 'paid',
	effective: 'effective',
	coupon_per_l: 'coupon_per_l',
	currency: 'currency',
	fx_rate: 'fx_rate',
	station: 'station_name',
	note: 'note'
};
