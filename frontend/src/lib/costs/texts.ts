import type { Cost } from '#lib/api/client.ts';
import { formatDate, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';

/** What a payment covers; null: nothing was said. */
export function periodText({ period_from: from, period_until: until }: Cost): string | null {
	if (from && until) return `${formatDate(from)} – ${formatDate(until)}`;
	if (from) return m.cost_from({ date: formatDate(from) });
	return until ? m.cost_until({ date: formatDate(until) }) : null;
}

/** How long a warranty lasts: until a day, up to a reading of the odometer, or whichever comes first. */
export function warrantyText({ warranty_until: until, warranty_km: km }: Cost): string | null {
	const parts = [
		until ? m.cost_until({ date: formatDate(until) }) : '',
		km ? m.cost_until_km({ km: formatNumber(km) }) : ''
	].filter(Boolean);
	return parts.length === 0 ? null : parts.join(m.cost_or());
}
