/** What the dashboard may show besides its content. */
export type Extra = 'stop' | 'news' | 'install';

export interface Situation {
	signedIn: boolean;
	/** The dashboard itself is shown, not a form or another page. */
	onDashboard: boolean;
	/** The server cannot be reached: everything is from this device. */
	offline: boolean;
	/** Something else is open or was just said: a sheet, a message, a notice. */
	busy: boolean;
	/** A stop on this device that the person has to do something about. */
	stopNeedsAttention: boolean;
	/** There is a list of changes the person has not closed. */
	news: boolean;
	/** They closed it since the app was opened: the card waits for a later visit. */
	newsClosedNow: boolean;
	/** A phone or a tablet. */
	handheld: boolean;
	/** The installed app, or installed just now. */
	installed: boolean;
	/** "Not now", on whichever device. */
	hintClosed: boolean;
	/** When the account was made; null: not known. */
	accountSince: string | null;
	/** A vehicle of the account has a stop. */
	hasStop: boolean;
	now: Date;
}

const DAY_MS = 24 * 60 * 60_000;

/** The card is for people who know the app already, on a device where it helps. */
function mayInstall(at: Situation): boolean {
	if (!at.handheld || at.installed || at.hintClosed || !at.hasStop) return false;
	const age = at.accountSince === null ? NaN : at.now.getTime() - Date.parse(at.accountSince);
	return age > DAY_MS;
}

/**
 * The one place that decides it, so never two at once: first a stop that needs attention (its own card shows it), then
 * "What's new", then the card about installing.
 */
export function extraOf(at: Situation): Extra | null {
	if (!at.signedIn || !at.onDashboard) return null;
	if (at.stopNeedsAttention) return 'stop';
	if (at.offline || at.busy) return null;
	if (at.news) return 'news';
	return !at.newsClosedNow && mayInstall(at) ? 'install' : null;
}
