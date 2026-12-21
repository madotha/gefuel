import { afterNavigate, goto } from '$app/navigation';
import { resolve } from '$app/paths';

/**
 * The action of a page's "Back" button, which goes up one level to the dashboard. When the page was opened from
 * the dashboard it steps back in the history instead, so the dashboard is not stacked a second time and the
 * phone's back gesture stays in step with the button. Call it while the component initialises.
 */
export function backToHome(): () => void {
	let fromHome = false;
	afterNavigate(({ from }) => {
		fromHome = from?.url.pathname === resolve('/');
	});
	return () => {
		if (fromHome) history.back();
		else void goto(resolve('/'));
	};
}
