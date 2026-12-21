/**
 * The invitation token from the link's fragment (`#<token>`). Null when there is none or it
 * cannot be decoded (a damaged link): the page then says the invitation is not valid.
 */
export function tokenFromHash(hash: string): string | null {
	const raw = hash.startsWith('#') ? hash.slice(1) : hash;
	if (!raw) return null;
	try {
		return decodeURIComponent(raw).trim() || null;
	} catch {
		return null;
	}
}
