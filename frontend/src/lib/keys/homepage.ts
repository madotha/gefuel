/** The words below the numbers of a dashboard, in the language of the app. */
export interface WidgetLabels {
	days: string;
	litres: string;
	paid: string;
	consumption: string;
	due: string;
}

/** Stands in for the key: Homepage puts in the value of its environment variable HOMEPAGE_VAR_GEFUEL_KEY. */
export const KEY_VARIABLE = 'HOMEPAGE_VAR_GEFUEL_KEY';

const quoted = (text: string) => JSON.stringify(text);

/**
 * An entry for the `services.yaml` of Homepage (gethomepage.dev), ready to paste. It asks every 15 minutes: left out, Homepage asks
 * every 10 seconds. The currency is the vehicle's: that of the last stop can change, and a label cannot follow it.
 */
export function homepageEntry(
	origin: string,
	labels: WidgetLabels,
	currency: string,
	due: boolean
): string {
	// The unit stands in the label: as a suffix it would also follow what is not known yet ("null l").
	const field = (name: string, label: string, unit?: string) => [
		`        - field: ${name}`,
		`          label: ${quoted(unit ? `${label} (${unit})` : label)}`,
		// With the decimal comma or point of the dashboard's language.
		...(unit ? ['          format: float'] : [])
	];
	return [
		'- Gefuel:',
		'    icon: mdi-gas-station',
		`    href: ${quoted(origin)}`,
		'    widget:',
		'      type: customapi',
		`      url: ${quoted(`${origin}/api/v1/widget`)}`,
		'      refreshInterval: 900000',
		'      headers:',
		`        Authorization: "Bearer {{${KEY_VARIABLE}}}"`,
		'      mappings:',
		...field('days_since_last_stop', labels.days),
		...field('last_litres', labels.litres, 'l'),
		...field('last_paid', labels.paid, currency),
		...(due
			? field('next_due_title', labels.due)
			: field('consumption_l_per_100km', labels.consumption, 'l')),
		''
	].join('\n');
}
