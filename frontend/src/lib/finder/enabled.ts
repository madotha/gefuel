import type { Me } from '#lib/api/client.ts';

/**
 * Whether the page for finding fuel stations is on. The one place that asks: the cell in "More", the row on the dashboard and
 * the page all go through it. An admin switches it on for the instance; `GET /me` tells it to every signed-in user.
 */
export const finderEnabled = (me: Me | null | undefined): boolean => me?.station_finder === true;
