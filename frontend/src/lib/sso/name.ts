import type { InstanceInfo } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/** The name of the identity provider for buttons and texts: OIDC_NAME, or a generic label. */
export function providerName(instance: Pick<InstanceInfo, 'oidc_name'> | null | undefined): string {
	// A word joiner (U+2060, invisible) after each hyphen, at display time only: "Pocket-ID" must not
	// wrap at its hyphen. (U+2011, the non-breaking hyphen, is missing from many fonts.)
	return (instance?.oidc_name ?? m.sso_generic_name()).replaceAll('-', '-\u2060');
}
