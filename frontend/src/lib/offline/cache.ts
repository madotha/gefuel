import {
	api,
	failureOf,
	type ExchangeRate,
	type Failure,
	type FuelStop,
	type HistoryMonth,
	type InstanceInfo,
	type MapInfo,
	type Me,
	type MonthTotal,
	type PeriodChoice,
	type StatAnswers,
	type StatName,
	type Station,
	type Vehicle,
	type VehicleSummary
} from '#lib/api/client.ts';
import { localDate } from '#lib/stops/form.ts';
import { entriesOf, stopsOf } from '#lib/history/entry.ts';
import { forgetAnswers } from '#lib/map/asking.ts';
import { COMPARED } from '#lib/stops/nearby.ts';
import { nameKey } from '#lib/stops/stations.ts';
import { stopLooking } from '#lib/vehicles/looking.ts';
import { device } from './device.ts';
import { ACCOUNT, stopsKey } from './store.ts';
import { verdictOf } from './sync.ts';

/**
 * What the screens need without a connection, for the account that used the app last: who it is, its vehicles, and per
 * vehicle the numbers of the dashboard, the statistics that were looked at, the newest stops, the stations and the last exchange rates. Everything here is a
 * copy of an answer of the server, is written only while that account is signed in, and goes when it signs out. A device
 * that stores nothing works as before, only not without a connection: no function here throws.
 */

const quietly = async <T>(work: Promise<T>): Promise<T | null> => work.catch(() => null);

/** The server gave no usable answer: what was stored may stand in. A refusal is an answer. */
export const unreachable = (failure: Failure): boolean =>
	['lost', 'failed'].includes(verdictOf(failure));

export interface SavedAccount {
	me: Me;
	instance: InstanceInfo | null;
	vehicles: Vehicle[] | null;
}

/** Counts the sign-outs in this tab: an answer to a request from before one must not be stored after it. */
let signOuts = 0;
export const cacheTicket = (): number => signOuts;

export async function saveAccount(account: SavedAccount, ticket: number): Promise<void> {
	if (ticket !== signOuts) return;
	await quietly(device.setAccount(account.me.id, account));
	// Signed out while it was being written.
	if (ticket !== signOuts) await quietly(device.clearCache());
}

export async function savedAccount(): Promise<SavedAccount | null> {
	const record = await quietly(device.cached(ACCOUNT));
	const account = record?.value as SavedAccount | undefined;
	return account?.me?.id !== undefined && account.me.id === record?.user ? account : null;
}

/** Signed out, by the user or by the server: nothing of the account stays but the stops that wait. */
export async function clearCache(): Promise<void> {
	signOuts += 1;
	dropVehicleChoice();
	stopLooking();
	forgetAnswers();
	await quietly(device.clearCache());
}

// ---- Per vehicle ----

const summaryKey = (vehicle: string) => `summary:${vehicle}`;
const stationsKey = (vehicle: string) => `stations:${vehicle}`;
const RATES = 'rates';

const read = async <T>(user: string, key: string): Promise<T | null> =>
	((await quietly(device.cached(key, user)))?.value as T | undefined) ?? null;
const write = (user: string, key: string, value: unknown) =>
	quietly(device.setCached(user, key, value));

export const saveSummary = (user: string, vehicle: string, summary: VehicleSummary) =>
	write(user, summaryKey(vehicle), summary);
export const savedSummary = (user: string, vehicle: string) =>
	read<VehicleSummary>(user, summaryKey(vehicle));

const STATS = 'stats:';
/**
 * So many answers of statistics stay, the newest: a vehicle has seven pages, each with three periods and its years. Most are a few KB; one
 * that lists every stop grows with the log.
 */
export const KEPT_STATS = 80;
const statKey = (vehicle: string, name: StatName, period: PeriodChoice) =>
	`${vehicle}:${name}:${period}`;

export const saveStat = <N extends StatName>(
	user: string,
	vehicle: string,
	name: N,
	period: PeriodChoice,
	answer: StatAnswers[N]
) => quietly(device.setOneOf(user, STATS, statKey(vehicle, name, period), answer, KEPT_STATS));
/** The last answer, and when it came (milliseconds since 1970). */
export async function savedStat<N extends StatName>(
	user: string,
	vehicle: string,
	name: N,
	period: PeriodChoice
): Promise<{ answer: StatAnswers[N]; at: number } | null> {
	const record = await quietly(device.cached(STATS + statKey(vehicle, name, period), user));
	return record && { answer: record.value as StatAnswers[N], at: record.at };
}

export interface SavedStops {
	/** The newest ones, newest first. */
	stops: FuelStop[];
	/** There are older ones on the server. */
	more: boolean;
	/** With the numbers of the fuel stops at least. */
	months: HistoryMonth[];
	/** The vehicle has other costs, which are not kept here. Left out: not known. */
	has_costs?: boolean;
}
export const saveStops = (user: string, vehicle: string, stops: SavedStops) =>
	write(user, stopsKey(vehicle), stops);
export async function savedStops(user: string, vehicle: string): Promise<SavedStops | null> {
	const saved = await read<SavedStops>(user, stopsKey(vehicle));
	return saved && { ...saved, months: saved.months.map(fuelMonth) };
}

/** Only the fuel of a month: its costs are not on this device. Releases before 0.10.0 have written it with one amount. */
function fuelMonth(month: HistoryMonth | (MonthTotal & { fuel_total?: undefined })): HistoryMonth {
	const fuel = month.fuel_total ?? (month as MonthTotal).paid_total;
	return {
		month: month.month,
		stop_count: month.stop_count,
		cost_count: 0,
		fuel_total: fuel,
		other_total: '0',
		total: fuel
	};
}

/** A stored stop by its ID, on whichever of the vehicles it is. */
export async function savedStop(
	user: string,
	vehicles: string[],
	id: string
): Promise<{ vehicle: string; stop: FuelStop } | null> {
	for (const vehicle of vehicles) {
		const stop = (await savedStops(user, vehicle))?.stops.find((other) => other.id === id);
		if (stop) return { vehicle, stop };
	}
	return null;
}

/** The vehicle's stations from the server, or those of the last time. Throws like the API when there are none. */
export async function stationsOf(
	user: string | undefined,
	vehicle: string,
	query: string,
	limit: number
): Promise<Station[]> {
	try {
		return await api.stations(vehicle, query, limit);
	} catch (caught) {
		if (user === undefined || !unreachable(failureOf(caught))) throw caught;
		const stations = await read<Station[]>(user, stationsKey(vehicle));
		if (stations === null) throw caught;
		const wanted = nameKey(query);
		return stations.filter(({ name }) => nameKey(name).includes(wanted)).slice(0, limit);
	}
}

const MAP = 'map';

/**
 * What the map can show. `offline`: there is no connection, so this is what it could show the last time. Throws like the API
 * when that is not known.
 */
export async function mapOf(user: string | undefined): Promise<MapInfo & { offline: boolean }> {
	try {
		const info = await api.mapInfo();
		if (user !== undefined) void write(user, MAP, info);
		return { ...info, offline: false };
	} catch (caught) {
		if (user === undefined || !unreachable(failureOf(caught))) throw caught;
		const info = await read<MapInfo>(user, MAP);
		if (info === null) throw caught;
		return { ...info, offline: true };
	}
}

type Rates = Record<string, ExchangeRate>;
/** The last answer for these two currencies, whatever its day. */
export async function saveRate(user: string, from: string, to: string, rate: ExchangeRate) {
	const rates = (await read<Rates>(user, RATES)) ?? {};
	await write(user, RATES, { ...rates, [`${from}/${to}`]: rate });
}
export const savedRate = async (user: string, from: string, to: string) =>
	(await read<Rates>(user, RATES))?.[`${from}/${to}`] ?? null;

/** The copies are renewed when they are older than this. */
const FRESH_MS = 15 * 60_000;

/** Loads what a stop at the next pump needs, for every vehicle the user may log stops for, one after the other. */
export async function stockUp(user: string, vehicles: string[]): Promise<void> {
	for (const vehicle of vehicles) {
		const ticket = signOuts;
		const last = await quietly(device.cached(stationsKey(vehicle), user));
		if (last && Math.abs(Date.now() - last.at) < FRESH_MS) continue;
		try {
			const [summary, page, months, stations] = await Promise.all([
				api.vehicleSummary(vehicle, localDate(new Date())),
				api.history(vehicle, 'fuel'),
				api.historyMonths(vehicle, 'fuel'),
				api.stations(vehicle, '', COMPARED)
			]);
			if (ticket !== signOuts) return;
			await saveSummary(user, vehicle, summary);
			await saveStops(user, vehicle, {
				stops: stopsOf(entriesOf(page)),
				more: (page.next_cursor ?? null) !== null,
				months,
				has_costs: page.has_costs
			});
			await write(user, stationsKey(vehicle), stations);
		} catch (caught) {
			// Without a connection there is no point in asking for the next one.
			if (unreachable(failureOf(caught))) return;
		}
	}
}

// ---- The vehicle chosen without a connection ----

const CHOICE = 'gefuel.vehicle-choice';

/** Remembers it until the server knows it: the form must not change to another vehicle once there is a connection. */
export function chooseVehicleHere(user: string, vehicle: string): boolean {
	try {
		localStorage.setItem(CHOICE, JSON.stringify({ user, vehicle }));
		return true;
	} catch {
		return false;
	}
}

export function vehicleChosenHere(user: string): string | null {
	try {
		const choice: unknown = JSON.parse(localStorage.getItem(CHOICE) ?? 'null');
		if (typeof choice !== 'object' || choice === null) return null;
		const { user: whose, vehicle } = choice as { user?: unknown; vehicle?: unknown };
		return whose === user && typeof vehicle === 'string' ? vehicle : null;
	} catch {
		return null;
	}
}

export function dropVehicleChoice(): void {
	try {
		localStorage.removeItem(CHOICE);
	} catch {
		// Nothing was stored then.
	}
}
