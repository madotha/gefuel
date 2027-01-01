import type { Me } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { isNewer } from '#lib/version.ts';

/**
 * What a release brought, in the words of the people who use it: at most five lines. A release that only corrects errors has
 * none. The texts are part of the app; it asks GitHub nothing.
 */
export interface NewsLine {
	/** What it is, in two or three words. */
	title: () => string;
	text: () => string;
	/** Concerns admins only: nobody else sees it. */
	admins?: true;
}

export interface Release {
	version: string;
	lines: NewsLine[];
}

/**
 * Newest first. Which release each one belongs to is told by the server after the sign-in (`news_releases` of `/me`, the
 * same order; NEWS in the backend's version.rs): the files of the app are public and must not name its version.
 */
export const lists: NewsLine[][] = [
	[{ title: m.news_0250_keys, text: m.news_0250_keys_text }],
	[{ title: m.news_0240_station, text: m.news_0240_station_text }],
	[{ title: m.news_0230_photo, text: m.news_0230_photo_text }],
	[
		{ title: m.news_0220_columns, text: m.news_0220_columns_text },
		{ title: m.news_0220_sidebar, text: m.news_0220_sidebar_text }
	],
	[
		{ title: m.news_0210_search, text: m.news_0210_search_text },
		{ title: m.news_0210_keys, text: m.news_0210_keys_text }
	],
	[{ title: m.news_0200_devices, text: m.news_0200_devices_text }],
	[{ title: m.news_0190_motorway, text: m.news_0190_motorway_text }],
	[
		{ title: m.news_0180_stats, text: m.news_0180_stats_text },
		{ title: m.news_0180_own, text: m.news_0180_own_text }
	],
	[
		{ title: m.news_0170_choose, text: m.news_0170_choose_text },
		{ title: m.news_0170_tiles, text: m.news_0170_tiles_text }
	],
	[
		{ title: m.news_0160_pages, text: m.news_0160_pages_text },
		{ title: m.news_0160_all, text: m.news_0160_all_text }
	],
	[
		{ title: m.news_0150_archive, text: m.news_0150_archive_text },
		{ title: m.news_0150_free, text: m.news_0150_free_text }
	],
	[
		{ title: m.news_0140_channels, text: m.news_0140_channels_text },
		{ title: m.news_0140_switch, text: m.news_0140_switch_text, admins: true }
	],
	[
		{ title: m.news_0130_push, text: m.news_0130_push_text },
		{ title: m.news_0130_detail, text: m.news_0130_detail_text }
	],
	[
		{ title: m.news_0120_dates, text: m.news_0120_dates_text },
		{ title: m.news_0120_contracts, text: m.news_0120_contracts_text },
		{ title: m.news_0120_inbox, text: m.news_0120_inbox_text }
	],
	[
		{ title: m.news_0110_stations, text: m.news_0110_stations_text },
		{ title: m.news_0110_switch, text: m.news_0110_switch_text, admins: true }
	],
	[
		{ title: m.news_0100_costs, text: m.news_0100_costs_text },
		{ title: m.news_0100_history, text: m.news_0100_history_text },
		{ title: m.news_0100_tab, text: m.news_0100_tab_text }
	],
	[
		{ title: m.news_090_import, text: m.news_090_import_text },
		{ title: m.news_090_undo, text: m.news_090_undo_text },
		{ title: m.news_090_full, text: m.news_090_full_text }
	],
	[
		{ title: m.news_070_paid, text: m.news_070_paid_text },
		{ title: m.news_070_fields, text: m.news_070_fields_text },
		{ title: m.news_070_select, text: m.news_070_select_text },
		{ title: m.news_070_years, text: m.news_070_years_text },
		{ title: m.news_070_missing, text: m.news_070_missing_text }
	],
	[
		{ title: m.news_060_desktop, text: m.news_060_desktop_text },
		{ title: m.news_060_several, text: m.news_060_several_text },
		{ title: m.news_060_consumption, text: m.news_060_consumption_text },
		{ title: m.news_060_install, text: m.news_060_install_text },
		{ title: m.news_060_instance, text: m.news_060_instance_text, admins: true }
	],
	[
		{ title: m.news_050_delete, text: m.news_050_delete_text },
		{ title: m.news_050_help, text: m.news_050_help_text }
	],
	[
		{ title: m.news_040_rates, text: m.news_040_rates_text },
		{ title: m.news_040_offline, text: m.news_040_offline_text },
		{ title: m.news_040_nearby, text: m.news_040_nearby_text },
		{ title: m.news_040_export, text: m.news_040_export_text }
	]
];

type Reader = Pick<Me, 'is_admin' | 'news_seen'> & Partial<Pick<Me, 'news_releases'>>;

/**
 * The lists with their releases. App and server can be of different releases for a while (an update in between): both grow at
 * the top, so they are put side by side from the oldest one, and what only one of them has is left out.
 */
function numbered(versions: readonly string[], all: NewsLine[][]): Release[] {
	const both = Math.min(versions.length, all.length);
	const mine = all.slice(all.length - both);
	return versions
		.slice(versions.length - both)
		.map((version, index) => ({ version, lines: mine[index] }));
}

/** What this person may read, newest first: nothing for admins only, and nothing the server does not run yet. */
export const newsFor = (me: Reader, all: NewsLine[][] = lists): Release[] =>
	numbered(me.news_releases ?? [], all)
		.map(({ version, lines }) => ({
			version,
			lines: lines.filter(({ admins }) => !admins || me.is_admin)
		}))
		.filter(({ lines }) => lines.length > 0);

/** The newest list, while the person has not closed it. An answer without `news_seen` cannot remember it: then none. */
export function unseenNews(me: Reader, all: NewsLine[][] = lists): Release | null {
	const newest = newsFor(me, all).at(0);
	if (newest === undefined || me.news_seen === undefined) return null;
	return me.news_seen === null || isNewer(newest.version, me.news_seen) ? newest : null;
}
