/**
 * The Enter key in a form with number fields: "next" goes to the next field with such a key, "send" submits, anything
 * else only closes the keyboard. Without this, Enter in any field would save a half-filled form.
 */
export function moveOnEnter(event: KeyboardEvent & { currentTarget: HTMLFormElement }): void {
	const field = event.target;
	if (event.key !== 'Enter' || event.isComposing || !(field instanceof HTMLInputElement)) return;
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
