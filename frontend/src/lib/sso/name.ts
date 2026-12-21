import type { InstanceInfo } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/** The name of the identity provider for buttons and texts: OIDC_NAME, or a generic label. */
export function providerName(instance: Pick<InstanceInfo, 'oidc_name'> | null | undefined): string {
	return instance?.oidc_name ?? m.sso_generic_name();
}
