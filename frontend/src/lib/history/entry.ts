import type { Cost, FuelStop, HistoryMonth, HistoryPage } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/** What stands in the history: a fuel stop or a cost besides fuel. Both have an ID, a version, a date and an instant. */
export type Entry = FuelStop | Cost;

export const isCost = (entry: Entry): entry is Cost => 'category' in entry;
export const isStop = (entry: Entry): entry is FuelStop => !isCost(entry);

export const stopsOf = (entries: Iterable<Entry>): FuelStop[] => [...entries].filter(isStop);
export const costsOf = (entries: Iterable<Entry>): Cost[] => [...entries].filter(isCost);

export const entriesOf = (page: HistoryPage): Entry[] =>
	page.entries.map((entry) => (entry.kind === 'cost' ? entry.cost : entry.fuel_stop));

/** Where the page below an entry starts, as the server writes it. */
export const cursorOf = (entry: Entry): string =>
	`${isCost(entry) ? 'cost' : 'fuel_stop'}.${entry.id}`;

/**
 * An entry in an address, `/history/<ref>`: a cost says that it is one, so the page knows what to ask the server for. Both are the
 * same page, and on the desktop the sheet stays where it is from one to the other.
 */
const COST = 'cost-';
export const refOf = (entry: Entry): string => (isCost(entry) ? COST + entry.id : entry.id);

export function fromRef(ref: string): { id: string; cost: boolean } {
	const cost = ref.startsWith(COST);
	return { id: cost ? ref.slice(COST.length) : ref, cost };
}

export const countOf = ({
	stop_count,
	cost_count
}: Pick<HistoryMonth, 'stop_count' | 'cost_count'>): number => stop_count + cost_count;

/** The words of a text about several entries: "fuel stops" where there is nothing else, as before there were costs. */
export const nouns = (withCosts: boolean) =>
	withCosts
		? { entry: m.noun_entry(), entries: m.noun_entries(), ofEntries: m.noun_of_entries() }
		: { entry: m.noun_stop(), entries: m.noun_stops(), ofEntries: m.noun_of_stops() };
