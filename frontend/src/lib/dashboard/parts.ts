/**
 * What stands on the dashboard below the last stop, in this order. Each part has an ID that stays, so that later each person can choose
 * and arrange them. `price` is the wide one with the line; on the desktop it stands on the teal card.
 */
export const dashboardParts = [
	'consumption',
	'fuel_per_100',
	'since_last',
	'last_30_days',
	'price'
] as const;
export type DashboardPart = (typeof dashboardParts)[number];
export type TilePart = Exclude<DashboardPart, 'price'>;

export const isTile = (part: DashboardPart): part is TilePart => part !== 'price';
