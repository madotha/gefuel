import type { Me } from '#lib/api/client.ts';

/**
 * Whether the app offers costs besides fuel: the switch in the form, the button in the sidebar, the line on the page "Costs". The one
 * place that asks. An admin switches it off for the instance, each person for themselves. Costs that are there are shown either way.
 */
export const costsOffered = (me: Me | null | undefined): boolean =>
	me?.costs_enabled !== false && me?.costs_hidden !== true;
