/** Days as `YYYY-MM-DD`, without a time of day or a time zone. */

const parts = (day: string): [number, number, number] | null => {
	const found = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
	return found && [Number(found[1]), Number(found[2]), Number(found[3])];
};
const text = (at: Date): string => at.toISOString().slice(0, 10);

/** From one day to another; negative: it lies before. */
export const daysUntil = (day: string, today: string): number =>
	Math.round((Date.parse(`${day}T00:00:00Z`) - Date.parse(`${today}T00:00:00Z`)) / 86_400_000);

export function addDays(day: string, days: number): string {
	return text(new Date(Date.parse(`${day}T00:00:00Z`) + days * 86_400_000));
}

/** The same day some months later or earlier; the last one of a shorter month. */
export function addMonths(day: string, months: number): string | null {
	const from = parts(day);
	if (from === null) return null;
	const [year, month, date] = from;
	const last = new Date(Date.UTC(year, month + months, 0)).getUTCDate();
	return text(new Date(Date.UTC(year, month - 1 + months, Math.min(date, last))));
}
