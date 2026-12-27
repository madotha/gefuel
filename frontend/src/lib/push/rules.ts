/** What this browser remembers about its push messages: for whom, which device at the server, and the address it had. */
export interface Stored {
	user: string;
	device: string;
	endpoint: string;
}

/** What has to happen when the app starts. */
export type Step =
	/** All is well, or push messages are not on here. */
	| 'nothing'
	/** Not for this person any more, or ended at the server: the browser stops, too. */
	| 'forget'
	/** The person took the permission back in the browser's settings: the server is told. */
	| 'remove'
	/** Another session or address: the server is told the one of now. */
	| 'renew';

export interface Found {
	stored: Stored | null;
	user: string;
	/** The devices the server has for this person; null: not asked. */
	devices: readonly { id: string; current: boolean; paused: boolean }[] | null;
	permission: NotificationPermission;
	/** The address of the browser's subscription for the server's key; null: there is none. */
	endpoint: string | null;
}

export function nextStep({ stored, user, devices, permission, endpoint }: Found): Step {
	if (stored === null) return 'nothing';
	if (stored.user !== user) return 'forget';
	if (devices === null) return 'nothing';
	const device = devices.find(({ id }) => id === stored.device);
	if (!device) return 'forget';
	if (permission !== 'granted') return 'remove';
	// Paused: only the person switches it on again.
	if (device.paused) return 'nothing';
	return !device.current || endpoint !== stored.endpoint ? 'renew' : 'nothing';
}

export function parseStored(text: string | null): Stored | null {
	try {
		const found = JSON.parse(text ?? 'null') as Partial<Stored> | null;
		const { user, device, endpoint } = found ?? {};
		if (typeof user !== 'string' || typeof device !== 'string' || typeof endpoint !== 'string')
			return null;
		return { user, device, endpoint };
	} catch {
		return null;
	}
}

/** The server's key as the browser wants it. */
export function keyBytes(base64url: string): Uint8Array<ArrayBuffer> {
	const text = atob(base64url.replaceAll('-', '+').replaceAll('_', '/'));
	return Uint8Array.from(text, (character) => character.charCodeAt(0));
}

export function sameKey(one: ArrayBuffer | null | undefined, other: Uint8Array): boolean {
	if (!one) return false;
	const bytes = new Uint8Array(one);
	return bytes.length === other.length && bytes.every((byte, index) => byte === other[index]);
}

/** Whether this browser can get push messages, and what stands in the way. */
export type Ability =
	| 'yes'
	/** On the iPhone only the app on the home screen can. */
	| 'install'
	/** The person has refused them in this browser. */
	| 'denied'
	| 'no';

export function ability(facts: {
	supported: boolean;
	ios: boolean;
	standalone: boolean;
	permission: NotificationPermission | null;
}): Ability {
	if (facts.ios && !facts.standalone) return 'install';
	if (!facts.supported) return 'no';
	return facts.permission === 'denied' ? 'denied' : 'yes';
}

/** "iPhone", "Chrome, Android": enough to tell one's own devices apart. Null: unknown. */
export function deviceName(userAgent: string | null | undefined): string | null {
	const agent = userAgent ?? '';
	const system = /iPhone/.test(agent)
		? 'iPhone'
		: /iPad/.test(agent)
			? 'iPad'
			: /Android/.test(agent)
				? 'Android'
				: /Windows/.test(agent)
					? 'Windows'
					: /Macintosh/.test(agent)
						? 'Mac'
						: /Linux|CrOS/.test(agent)
							? 'Linux'
							: null;
	const browser = /Edg(A|iOS)?\//.test(agent)
		? 'Edge'
		: /SamsungBrowser\//.test(agent)
			? 'Samsung Internet'
			: /OPR\//.test(agent)
				? 'Opera'
				: /(Firefox|FxiOS)\//.test(agent)
					? 'Firefox'
					: /(Chrome|CriOS)\//.test(agent)
						? 'Chrome'
						: /Safari\//.test(agent)
							? 'Safari'
							: null;
	// The app on the home screen of an iPhone names no browser.
	return [browser, system].filter((part) => part !== null).join(', ') || null;
}
