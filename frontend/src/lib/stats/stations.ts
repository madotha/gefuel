import type { StationsStat } from '#lib/api/client.ts';
import { priceText } from '#lib/finder/texts.ts';
import { stationQuery } from '#lib/history/filter.ts';
import { formatFixed } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { dayText } from './period.ts';
import { said, type StatView } from './view.ts';

/** The page "Fuel stations": its texts and its list, from the server's answer and in its order. No price is ever compared. */

const stops = (count: number) =>
	count === 1 ? m.stat_stop_one() : m.stat_stops({ count: String(count) });
const litres = (value: string) => `${formatFixed(value, 1)}\u00a0L`;

export const visitCount = (count: number): string =>
	count === 1 ? m.stat_visit_one() : m.stat_visits({ count: String(count) });

export function stationsView(answer: StationsStat): StatView {
	const { period, totals, left_out: left, stops_without_station: without, currency } = answer;
	const some = totals.station_count > 0;
	return {
		number: some
			? {
					label: m.stat_visited(),
					value: String(totals.station_count),
					unit: totals.station_count === 1 ? m.stat_unit_station_one() : m.stat_unit_stations(),
					base: m.stat_from_stops({ stops: stops(totals.visits), litres: litres(totals.volume_l) })
				}
			: null,
		missing: without > 0 ? m.stat_no_station() : m.stat_no_stop(),
		compared: null,
		facts: [],
		notes: said([
			some && m.stat_note_currency_paid({ currency }),
			answer.stations.some(({ last_price_per_l: price }) => price != null) &&
				m.stat_note_last_price(),
			left.station_count > 0 && leftOut(answer),
			some && without === 1 && m.stat_note_no_station_one(),
			some && without > 1 && m.stat_note_no_station({ count: String(without) })
		]),
		table: null,
		list: some && period.stops != null
	};
}

function leftOut({ left_out: left, currency }: StationsStat): string {
	const values = {
		stops: stops(left.visits),
		litres: litres(left.volume_l),
		paid: `${formatFixed(left.paid_total)}\u00a0${currency}`
	};
	return left.station_count === 1
		? m.stat_note_stations_left_one(values)
		: m.stat_note_stations_left({ count: String(left.station_count), ...values });
}

export interface StationRow {
	/** The end of the history's address: its stops, of the same year when the statistic is about one. */
	query: string;
	name: string;
	visits: string;
	/** Litres and what was paid for them. */
	sums: string;
	/** Never without its date; empty when all of it was free. */
	price: string;
}

export const stationRows = ({ stations, currency, period }: StationsStat): StationRow[] =>
	stations.map((station) => {
		const price = priceText(station);
		return {
			query: stationQuery(station.last_stop_id, period.year ?? null),
			name: station.name,
			visits: visitCount(station.visits),
			sums: `${litres(station.volume_l)} · ${formatFixed(station.paid_total)}\u00a0${currency}`,
			price:
				price && station.last_price_date
					? m.stat_last_price({ price, date: dayText(station.last_price_date) })
					: ''
		};
	});
