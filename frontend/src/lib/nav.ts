import { afterNavigate, goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { isTab, type TabPath } from './shell.ts';

/**
 * The action of a page's "Back" button, which goes up one level. A page opened from a tab (dashboard, history,
 * statistics, more) steps back in the history, so the tab is not stacked a second time and the phone's back gesture
 * stays in step with the button. Opened any other way (a link, a reload, the return from the identity provider) it
 * goes to `parent`. Call it while the component initialises.
 */
export function backTo(parent: TabPath): () => void {
	let fromTab = false;
	afterNavigate(({ from }) => {
		fromTab = from !== null && isTab(from.url.pathname);
	});
	return () => {
		if (fromTab) history.back();
		else void goto(resolve(parent));
	};
}
