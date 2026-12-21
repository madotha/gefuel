/**
 * Sends the browser to the identity provider's sign-in page. Only http(s) addresses: the
 * address comes from the server, but a `javascript:` or `data:` URL must never be opened.
 * Returns false (and stays) for anything else.
 */
export function goToProvider(url: string, location: Pick<Location, 'assign'> = window.location) {
	let parsed: URL;
	try {
		parsed = new URL(url);
	} catch {
		return false;
	}
	if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return false;
	location.assign(parsed.href);
	return true;
}
