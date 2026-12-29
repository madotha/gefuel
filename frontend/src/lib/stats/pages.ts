import { m } from '#lib/paraglide/messages.js';
import type { IconName } from '#lib/ui/index.ts';

/** The statistics with a page of their own, in the order of the list "All statistics". */
export const statPages: {
	path: '/stats/consumption' | '/stats/fuel-costs' | '/stats/price' | '/stats/stops';
	icon: IconName;
	title: () => string;
	/** One short line: what the page tells. */
	line: () => string;
}[] = [
	{
		path: '/stats/consumption',
		icon: 'drop',
		title: m.home_consumption,
		line: m.stat_all_consumption
	},
	{
		path: '/stats/fuel-costs',
		icon: 'route',
		title: m.stat_title_fuel_costs,
		line: m.stat_all_fuel_costs
	},
	{ path: '/stats/price', icon: 'tag', title: m.stat_title_price, line: m.stat_all_price },
	{ path: '/stats/stops', icon: 'fuel', title: m.stats_stops, line: m.stat_all_stops }
];
