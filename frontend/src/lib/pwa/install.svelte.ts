import { isStandalone } from './device.ts';

/** The browser's install event (not in TypeScript's own types). */
interface InstallPrompt extends Event {
	prompt(): Promise<void>;
	userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

/**
 * Installing Gefuel as an app. Chrome and Edge say with an event that they can do it; it comes once and early, so it is kept
 * from the moment this module is loaded (by the root layout). Safari has no such event: there the steps on /install are the way.
 */
export const install = $state<{
	/** The browser offers it: "Install now" can be shown. */
	prompt: InstallPrompt | null;
	/** This is the installed app, or it was installed from this page just now. */
	installed: boolean;
}>({ prompt: null, installed: isStandalone() });

if (typeof window !== 'undefined') {
	window.addEventListener('beforeinstallprompt', (event) => {
		// Not the browser's own banner: the page and the card say it.
		event.preventDefault();
		install.prompt = event as InstallPrompt;
	});
	window.addEventListener('appinstalled', () => {
		install.prompt = null;
		install.installed = true;
	});
}

/** Opens the browser's question. It can be asked once; whether it was accepted, `appinstalled` says. */
export async function installNow(): Promise<void> {
	const prompt = install.prompt;
	install.prompt = null;
	await prompt?.prompt();
}
