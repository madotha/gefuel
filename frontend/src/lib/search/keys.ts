/** The two shortcuts of the app; everything else on the keyboard belongs to the browser, or to the list or form that has the focus. */

type Pressed = Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>;
export type Shortcut = 'search' | 'save';

export const isApple = (userAgent: string): boolean => /Mac|iPhone|iPad/.test(userAgent);

/** Cmd on a Mac, Ctrl elsewhere, and nothing besides: on a Mac Ctrl+K deletes the rest of a line. */
export function shortcutOf(event: Pressed, apple: boolean): Shortcut | null {
	if (event.altKey || event.shiftKey) return null;
	if (apple ? !event.metaKey || event.ctrlKey : !event.ctrlKey || event.metaKey) return null;
	if (event.key.toLowerCase() === 'k') return 'search';
	return event.key === 'Enter' ? 'save' : null;
}

/** The form that "save" means: the one the focus is in, or the only one of the sheet it is in. */
function formOf(target: Element): HTMLFormElement | null {
	const near = target.closest('form, dialog');
	if (near === null || near instanceof HTMLFormElement) return near;
	const forms = near.querySelectorAll('form');
	return forms.length === 1 ? forms[0] : null;
}

/** Presses the form's own button to save, if it can be pressed. Answers whether the key is used up. */
export function saveForm(target: EventTarget | null): boolean {
	// On a link the browser opens a new tab with it.
	if (!(target instanceof Element) || target.closest('a[href]')) return false;
	const form = formOf(target);
	const button = [...(form?.elements ?? [])].find(
		(element): element is HTMLButtonElement =>
			element instanceof HTMLButtonElement && element.type === 'submit'
	);
	if (!form || !button) return false;
	if (!button.disabled) form.requestSubmit(button);
	return true;
}

const KEY = 'gefuel-keys';

/** On this device: another one has another keyboard. */
export function readKeysOn(): boolean {
	try {
		return localStorage.getItem(KEY) !== 'off';
	} catch {
		return true;
	}
}

export function writeKeysOn(on: boolean): void {
	try {
		if (on) localStorage.removeItem(KEY);
		else localStorage.setItem(KEY, 'off');
	} catch {
		// Not allowed here: it counts until the page is closed.
	}
}
