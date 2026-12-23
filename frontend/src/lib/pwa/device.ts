/** The kinds of devices whose ways to install the app differ. */
export type DeviceKind = 'ios' | 'android' | 'desktop';

/** Only for which steps come first and whether the dashboard suggests the app: a wrong guess hides nothing. */
export function deviceKind(userAgent: string, touchPoints: number): DeviceKind {
	if (/iPhone|iPad|iPod/.test(userAgent)) return 'ios';
	// An iPad says that it is a Mac; no Mac has a touch screen.
	if (/Macintosh/.test(userAgent) && touchPoints > 1) return 'ios';
	return /Android/.test(userAgent) ? 'android' : 'desktop';
}

export const thisDevice = (): DeviceKind =>
	deviceKind(navigator.userAgent, navigator.maxTouchPoints);

/** Whether the page runs as the installed app, without the browser's bars. */
export function isStandalone(): boolean {
	if (typeof navigator === 'undefined') return false;
	return (
		(navigator as Navigator & { standalone?: boolean }).standalone === true ||
		(typeof matchMedia === 'function' && matchMedia('(display-mode: standalone)').matches)
	);
}
