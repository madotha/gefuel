import type { FuelStop, VehicleSummary } from '#lib/api/client.ts';
import {
	add,
	compare,
	dec,
	formatDecimal,
	odometerConflicts,
	per100Km,
	segments,
	type Decimal
} from '#lib/calc/index.ts';
import { timelineOf } from '#lib/offline/provisional.ts';
import { gapBefore } from '#lib/stops/gap.ts';
import { compareTrips } from '#lib/stops/trips.ts';
import { saysMissing, stopWarnings } from '#lib/stops/warnings.ts';
import { doubtKey, look, must, type Doubt } from './doubt.ts';
import type { ImportOptions, ImportRow, ReadRows } from './rows.ts';

export interface CheckedRows extends ReadRows {
	/**
	 * The vehicle goes on in Gefuel after the last row: is a stop missing between them? "Yes" marks this stored stop.
	 * null: nothing to ask.
	 */
	next: FuelStop | null;
}

/** A stop of the merged list: stored already, or a row of the sheet. */
interface Entry {
	at: number;
	stop: FuelStop;
	odometer: Decimal | null;
	/** null: a stored one. */
	row: ImportRow | null;
}

/**
 * Of the stops before one so many are compared with it: about what the form knows, and enough for what is usual. With all
 * of them thousands of rows would take minutes.
 */
const NEAR = 40;

const same = (a: string | null | undefined, b: string | null | undefined): boolean =>
	a != null && b != null && compare(dec(a), dec(b)) === 0;

const isZero = (value: string): boolean => dec(value).units === 0n;

/** Same day and litres, and the same reading or the same amount. That both were free says little: then the readings decide, if both are known. */
const isSameStop = (a: FuelStop, b: FuelStop): boolean =>
	a.local_date === b.local_date &&
	same(a.volume_l, b.volume_l) &&
	(same(a.odometer_km, b.odometer_km) ||
		(!(isZero(a.paid_total) && a.odometer_km != null && b.odometer_km != null) &&
			a.currency === b.currency &&
			same(a.paid_total, b.paid_total)));

/** occurred_at, then the odometer (unknown last), then the ID: the order of `sortStops`. */
function inOrder(a: Entry, b: Entry): number {
	if (a.at !== b.at) return a.at - b.at;
	if (a.odometer && b.odometer) {
		const order = compare(a.odometer, b.odometer);
		if (order !== 0) return order;
	} else if (a.odometer || b.odometer) return a.odometer ? -1 : 1;
	return a.stop.id < b.stop.id ? -1 : 1;
}

/** Whether something is still to be settled before the import. */
export const isOpen = (row: ImportRow): boolean =>
	row.skipped === null && row.doubts.some((doubt) => doubt.severity === 'must' && !doubt.settled);

type ImportStop = NonNullable<ImportRow['stop']>;

const withoutEmpty = (stop: ImportStop): ImportStop =>
	Object.fromEntries(
		Object.entries(stop).filter(([field, value]) => value !== null || field === 'odometer_km')
	) as ImportStop;

/**
 * The requests of all rows that are taken, in the sheet's order. A row that is on the vehicle already is among them only
 * if the person said so, and the server is told. Empty fields are left out, which means the same: 5000 stops have to fit
 * into the request. Only an unknown reading has to be said.
 */
export const stopsToImport = (rows: readonly ImportRow[]) =>
	rows.flatMap(({ row, stop, skipped, duplicateOf }) =>
		stop && skipped === null
			? [{ row, stop: withoutEmpty(stop), ...(duplicateOf !== null && { allow_duplicate: true }) }]
			: []
	);

/** Adds what shows only beside the other rows and the vehicle's stored stops. */
export function findDoubts(read: ReadRows, { target, changes }: ImportOptions): CheckedRows {
	const byDay = new Map<string, FuelStop[]>();
	for (const stop of target.stops) {
		byDay.set(stop.local_date, [...(byDay.get(stop.local_date) ?? []), stop]);
	}
	const rowsByDay = new Map<string, ImportRow[]>();
	const rows = read.rows.map((row): ImportRow => {
		const { shown } = row;
		if (shown === null || row.skipped) return row;
		const stored = byDay.get(shown.local_date)?.find((stop) => isSameStop(stop, shown));
		const taken = changes.get(row.row)?.skip === false;
		const next: ImportRow = {
			...row,
			doubts: [...row.doubts],
			duplicateOf: stored?.id ?? null,
			skipped: stored && !taken ? 'duplicate' : null
		};
		const others = rowsByDay.get(shown.local_date) ?? [];
		const twin = others.find((other) => isSameStop(other.shown!, shown));
		if (twin) {
			next.doubts.push(
				look('duplicate', null, {
					values: { row: String(twin.row) },
					actions: ['accept', 'skip']
				})
			);
		}
		rowsByDay.set(shown.local_date, [...others, next]);
		return next;
	});

	const entry = (stop: FuelStop, row: ImportRow | null): Entry => ({
		at: Date.parse(stop.occurred_at),
		stop,
		odometer: stop.odometer_km == null ? null : dec(stop.odometer_km),
		row
	});
	const merged = [
		...target.stops.map((stop) => entry(stop, null)),
		...rows.flatMap((row) => (row.shown && row.skipped === null ? [entry(row.shown, row)] : []))
	].sort(inOrder);
	const wrong = checkOrder(merged);
	/** From here on nobody knows what is usual. */
	const firstWrong = merged.findIndex((each) => wrong.has(each));
	/** Stops that are there, but cannot be used yet: beside them nobody can say that one is missing. */
	const unsure = rows
		.filter((row) => row.shown === null && row.skipped === null && row.values.occurred_at !== '')
		.map((row) => new Date(row.values.occurred_at))
		.filter((at) => !Number.isNaN(at.getTime()))
		.map((at) => at.toISOString());
	const averages = averagesOf(merged);
	/** The last reading before is a wrong one. */
	let afterWrong = false;
	merged.forEach((each, i) => {
		if (each.row) {
			const usual = firstWrong === -1 || i < firstWrong;
			const trust = { usual, before: !afterWrong };
			compareWithBefore(merged, i, each.row, unsure, averages[i], target.vehicle, trust);
		}
		if (each.odometer) afterWrong = wrong.has(each);
	});

	for (const row of rows) {
		const accepted = changes.get(row.row)?.accepted ?? [];
		for (const doubt of row.doubts) {
			if (doubt.severity === 'look') doubt.settled = accepted.includes(doubtKey(doubt));
		}
	}
	const last = merged.findLastIndex(({ row }) => row !== null);
	const next = last === -1 ? null : (merged[last + 1]?.stop ?? null);
	return { ...read, rows, next: next?.missed_previous ? null : next };
}

/**
 * Of two readings in a row that fall instead of rise: the one that is fine if leaving out the other, and only that one, makes the
 * order right. The server reports both; only the wrong one has to be settled. A stored stop is never the one to settle.
 */
function rightOnes(merged: readonly Entry[]): Set<Entry> {
	const right = new Set<Entry>();
	const known = merged.filter(({ odometer }) => odometer !== null);
	const falls = (a: Entry | undefined, b: Entry | undefined) =>
		a !== undefined && b !== undefined && compare(a.odometer!, b.odometer!) > 0;
	known.forEach((first, i) => {
		const [before, second, after] = [known[i - 1], known[i + 1], known[i + 2]];
		// Three that fall do not get right without one of them.
		if (!falls(first, second) || falls(before, first) || falls(second, after)) return;
		const withoutFirst = !falls(before, second);
		const withoutSecond = !falls(first, after);
		if (withoutFirst === withoutSecond) return;
		const [wrong, other] = withoutFirst ? [first, second] : [second, first];
		if (wrong.row) right.add(other);
	});
	return right;
}

/**
 * The server's check of the readings, for all at once: each has to lie between the nearest known ones. Returns those that have to
 * be settled.
 */
function checkOrder(merged: Entry[]): Set<Entry> {
	const right = rightOnes(merged);
	const wrong = new Set<Entry>();
	const conflicts = odometerConflicts(
		merged.map((entry) => ({
			id: entry.stop.id,
			occurredAt: entry.stop.occurred_at,
			odometerKm: entry.odometer,
			entry
		}))
	);
	for (const { stop, previous, next } of conflicts) {
		if (!stop.entry.row || right.has(stop.entry)) continue;
		wrong.add(stop.entry);
		const values: Record<string, string> = {};
		for (const [name, other] of [
			['previous', previous?.entry],
			['next', next?.entry]
		] as const) {
			if (!other) continue;
			values[name] = other.stop.odometer_km!;
			values[`${name}_at`] = other.stop.occurred_at;
			if (other.row) values[`${name}_row`] = String(other.row.row);
		}
		stop.entry.row.doubts.push(must('odometer_order', 'odometer', values));
	}
	return wrong;
}

type Averages = VehicleSummary['averages'];

/** For each stop what was usual before it, as the summary of the vehicle would have said. */
function averagesOf(merged: Entry[]): Averages[] {
	const ends = new Map(
		segments(merged.map(({ stop }) => timelineOf(stop))).map((s) => [s.endId, s])
	);
	let [count, litres, distance] = [0, dec('0'), dec('0')];
	return merged.map(({ stop }) => {
		const value = per100Km(litres, distance);
		const averages: Averages = {
			from: null,
			to: stop.local_date,
			full_period: false,
			distance_km: formatDecimal(distance),
			segment_count: count,
			l_per_100km: value && formatDecimal(value),
			cost_per_100km: null
		};
		const segment = ends.get(stop.id);
		if (segment && !segment.void) {
			count += 1;
			litres = add(litres, segment.volumeL);
			distance = add(distance, segment.distanceKm);
		}
		return averages;
	});
}

/**
 * The questions of the form, in the same order of importance: trip A knows better than the usual consumption. `trust`: what does not
 * hang on a reading that is still to be settled. The other questions come once it is.
 */
function compareWithBefore(
	merged: Entry[],
	i: number,
	row: ImportRow,
	unsure: string[],
	averages: Averages,
	vehicle: ImportOptions['target']['vehicle'],
	trust: { usual: boolean; before: boolean }
): void {
	const { stop } = merged[i];
	const doubts: Doubt[] = row.doubts;
	// A reading in the wrong place says it all; what follows from it would only repeat it.
	if (doubts.some(({ code }) => code === 'odometer_order')) return;
	const near = merged.slice(Math.max(0, i - NEAR), i);
	const before = near.map((entry) => entry.stop);
	const withMark = ['missed_previous', 'accept', 'change', 'skip'] as const;

	const compared = stop.trip_a_km || stop.trip_b_km ? compareTrips(stop, before) : null;
	const trip = trust.before ? (compared?.a ?? null) : null;
	if (trip?.doubt && !trip.marked) {
		doubts.push(
			look('trip', 'trip_a', {
				trip,
				values: {
					distance: formatDecimal(trip.distance),
					difference: formatDecimal(trip.difference),
					trip_a: stop.trip_a_km ?? ''
				},
				...(trip.doubt === 'missing' && { actions: [...withMark] })
			})
		);
	}
	const gap =
		trip || stop.missed_previous || !trust.usual || !trust.before
			? null
			: gapBefore(
					timelineOf(stop),
					{ stops: before.map(timelineOf), until: null, unsure },
					vehicle.tank_capacity_l
				);
	if (gap) doubts.push(look('gap', 'odometer', { gap, actions: [...withMark] }));

	const lastRead = near.findLast(({ odometer }) => odometer !== null)?.stop;
	const warnings = stopWarnings(row.values, vehicle, {
		averages,
		last_stop: before.at(-1) ?? null,
		last_odometer: lastRead?.odometer_km
			? {
					stop_id: lastRead.id,
					occurred_at: lastRead.occurred_at,
					odometer_km: lastRead.odometer_km
				}
			: null
	});
	const told = gap !== null || trip?.doubt === 'missing';
	for (const warning of warnings) {
		const missing = saysMissing(warning);
		if (told && missing) continue;
		if (warning.kind === 'consumption' && !(trust.usual && trust.before)) continue;
		if ((warning.kind === 'jump' || warning.kind === 'same') && !trust.before) continue;
		doubts.push(look('warning', null, { warning, ...(missing && { actions: [...withMark] }) }));
	}
}
