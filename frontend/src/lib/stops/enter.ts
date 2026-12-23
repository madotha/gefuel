/**
 * The Enter key in a form with number fields. On the phone "next" goes to the next field with such a key, "send" submits,
 * anything else only closes the keyboard: without this, Enter in any field would save a half-filled form. On the desktop
 * (`saves`) Tab leads through the fields and Enter saves from any of them; what is missing is said then.
 */
export function moveOnEnter(
	event: KeyboardEvent & { currentTarget: HTMLFormElement },
	saves = false
): void {
	const field = event.target;
	if (event.key !== 'Enter' || event.isComposing || !(field instanceof HTMLInputElement)) return;
	if (saves) {
		event.preventDefault();
		// A key held down must not answer the question that the first one brought up.
		if (!event.repeat) event.currentTarget.requestSubmit();
		return;
	}
	// The attribute, not the property: some WebKit builds do not have that.
	const hint = field.getAttribute('enterkeyhint');
	if (hint === 'send') return;
	event.preventDefault();
	if (hint !== 'next') {
		if (hint === 'done') field.blur();
		return;
	}
	const fields = [...event.currentTarget.querySelectorAll<HTMLInputElement>('input[enterkeyhint]')];
	fields[fields.indexOf(field) + 1]?.focus();
}
