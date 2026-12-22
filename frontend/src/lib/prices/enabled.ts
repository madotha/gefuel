import type { Me } from '#lib/api/client.ts';

/**
 * Whether the page of price links is on. The one place that asks: the cell in "More", the dashboard row and the page
 * all go through it. An admin switches it off for the instance; `GET /me` tells it to every signed-in user. Without
 * an answer (no account yet) it is on, as installed.
 */
export const pricesEnabled = (me: Me | null | undefined): boolean => me?.fuel_price_links !== false;
