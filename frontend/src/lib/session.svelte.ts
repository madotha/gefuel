import type { Me } from './api/client.ts';

/**
 * The account as the last login in this tab returned it. The password page needs it: while the
 * password must be changed, the server refuses GET /me. `failedCodeAttempts`: wrong TOTP codes
 * typed for the account since its previous sign-in, for a notice on the start page. Kept in
 * memory only, never stored.
 */
export const lastLogin = $state<{ me: Me | null; failedCodeAttempts: number }>({
	me: null,
	failedCodeAttempts: 0
});
