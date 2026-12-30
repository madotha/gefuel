import { api, type PushDevice } from '#lib/api/client.ts';
import { getLocale } from '#lib/paraglide/runtime.js';
import { isStandalone, thisDevice } from '#lib/pwa/device.ts';
import { ability, keyBytes, nextStep, parseStored, sameKey, type Ability } from './rules.ts';

/**
 * Push messages to this browser. The browser asks for the permission and makes the subscription; the server keeps it and sends. This device
 * remembers for whom it is, so that nobody else who signs in here gets the messages.
 */
const KEY = 'gefuel-push';
/** The service worker is there from the first visit on; without one (a private window) there is no waiting for it. */
const WORKER_WAIT_MS = 10_000;
/** Signing out does not wait longer for the push service of the browser. */
const GOODBYE_MS = 2_000;

const supported = () =>
	'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;

const permission = (): NotificationPermission => (supported() ? Notification.permission : 'denied');

export const pushAbility = (): Ability =>
	ability({
		supported: supported(),
		ios: thisDevice() === 'ios',
		standalone: isStandalone(),
		permission: supported() ? Notification.permission : null
	});

function stored() {
	try {
		return parseStored(localStorage.getItem(KEY));
	} catch {
		return null;
	}
}

function remember(value: { user: string; device: string; endpoint: string } | null) {
	try {
		if (value) localStorage.setItem(KEY, JSON.stringify(value));
		else localStorage.removeItem(KEY);
	} catch {
		// No storage: then the server's list says it.
	}
}

const after = (ms: number) => new Promise<null>((resolve) => setTimeout(() => resolve(null), ms));

/** Of the server for this browser; null: push messages are not on here. */
export const deviceHere = (user: string): string | null => {
	const found = stored();
	return found?.user === user ? found.device : null;
};

async function manager(): Promise<PushManager> {
	const registration = await Promise.race([navigator.serviceWorker.ready, after(WORKER_WAIT_MS)]);
	if (!registration) throw new Error('no service worker');
	return registration.pushManager;
}

/** Ends the subscription in the browser: what a server still sends does not arrive any more. Forgotten only when that worked: else it is tried again. */
async function forget(): Promise<void> {
	if (supported()) {
		const registration = await navigator.serviceWorker.getRegistration();
		const subscription = await registration?.pushManager.getSubscription();
		await subscription?.unsubscribe();
	}
	remember(null);
}

/** Subscribes this browser and tells the server. `anew`: not with the subscription it has, which may be the one that has ended. */
async function register(user: string, publicKey: string, anew: boolean): Promise<PushDevice> {
	const push = await manager();
	const key = keyBytes(publicKey);
	let subscription = await push.getSubscription();
	if (subscription && (anew || !sameKey(subscription.options.applicationServerKey, key))) {
		await subscription.unsubscribe();
		subscription = null;
	}
	subscription ??= await push.subscribe({ userVisibleOnly: true, applicationServerKey: key });
	const { endpoint, keys } = subscription.toJSON();
	const before = deviceHere(user);
	const device = await api.addPushDevice({
		endpoint: endpoint ?? '',
		keys: { p256dh: keys?.p256dh ?? '', auth: keys?.auth ?? '' },
		language: getLocale()
	});
	remember({ user, device: device.id, endpoint: subscription.endpoint });
	// The browser has another address now: nothing goes to the old one.
	if (before !== null && before !== device.id)
		await api.removePushDevice(before).catch(() => undefined);
	return device;
}

/**
 * Switches push messages on here. Has to be called right in the tap: browsers ask for the permission only then. `false`: the person said
 * no, or closed the question.
 */
export async function switchOn(user: string, publicKey: string): Promise<boolean> {
	if ((await Notification.requestPermission()) !== 'granted') return false;
	await register(user, publicKey, true);
	return true;
}

/** Switches them off here: at the server first, so that a failure leaves everything as it was. */
export async function switchOff(device: string): Promise<void> {
	await api.removePushDevice(device);
	await forget().catch(() => undefined);
}

/** The person signs out. The server ends the messages with the session; here the browser's side ends. */
export async function endHere(): Promise<void> {
	if (stored()) await Promise.race([forget().catch(() => undefined), after(GOODBYE_MS)]);
}

let checked: { user: string; done: Promise<void> } | null = null;

/** Once per sign-in and start of the app: whether what this browser remembers still holds. Never asks the person anything. */
export function checkPush(user: string): Promise<void> {
	if (checked?.user === user) return checked.done;
	const found = stored();
	if (!found && (!supported() || Notification.permission !== 'granted')) return Promise.resolve();
	const now = { user, done: Promise.resolve() };
	checked = now;
	now.done = look(user, found).then((heard) => {
		// No connection: with the next start.
		if (!heard && checked === now) checked = null;
	});
	return now.done;
}

/**
 * Nobody is signed in any more, maybe only because the session ran out. The next sign-in has another session, and the server has to be told
 * that this browser belongs to it: until then "sign out all other devices" would end the messages here, too.
 */
export function checkAgain(): void {
	checked = null;
}

/** `false`: the server could not be asked. */
async function look(user: string, found: ReturnType<typeof stored>): Promise<boolean> {
	try {
		// A subscription nobody remembers: left by someone else, and not to be heard any more.
		if (!found) {
			await forget();
			return true;
		}
		const facts = { stored: found, user, permission: permission(), endpoint: null };
		if (nextStep({ ...facts, devices: null }) === 'forget') {
			await forget();
			return true;
		}
		const { enabled, devices, public_key } = await api.push();
		if (!enabled) return true;
		const registration = await navigator.serviceWorker?.getRegistration();
		const subscription = await registration?.pushManager?.getSubscription();
		const ours = sameKey(subscription?.options.applicationServerKey, keyBytes(public_key));
		const endpoint = ours ? (subscription?.endpoint ?? null) : null;
		const step = nextStep({ ...facts, devices, endpoint });
		if (step === 'forget') await forget();
		if (step === 'remove') await switchOff(found.device);
		if (step === 'renew') await register(user, public_key, false);
		return true;
	} catch {
		return false;
	}
}

/** What the service worker tells the open app. */
export type WorkerNews = { type: 'PUSHED' } | { type: 'OPEN'; path: string };

/** Calls back for each message of the service worker; returns what ends it. */
export function hearWorker(tell: (news: WorkerNews) => void): (() => void) | undefined {
	if (!('serviceWorker' in navigator)) return;
	const hear = ({ data }: MessageEvent<Partial<WorkerNews> | null>) => {
		if (data?.type === 'PUSHED') tell({ type: 'PUSHED' });
		if (data?.type === 'OPEN' && typeof data.path === 'string' && data.path.startsWith('/'))
			tell({ type: 'OPEN', path: data.path });
	};
	navigator.serviceWorker.addEventListener('message', hear);
	return () => navigator.serviceWorker.removeEventListener('message', hear);
}
