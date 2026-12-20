import type { Me } from './api/client.ts';

/**
 * The account as the last login in this tab returned it. The password page needs it: while the
 * password must be changed, the server refuses GET /me. Kept in memory only, never stored.
 */
export const lastLogin = $state<{ me: Me | null }>({ me: null });
