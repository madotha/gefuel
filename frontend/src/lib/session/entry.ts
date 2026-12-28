import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';
import { gate } from '#lib/gate.ts';
import type { LayoutData } from '../../routes/+layout.ts';

interface Entry {
	url: URL;
	parent: () => Promise<LayoutData>;
}

/**
 * For the pages that are not for everybody (login, password, setup, administration): the root's load does not run again when somebody
 * who is signed in comes to them, e.g. with "Back".
 */
export async function entry({ url, parent }: Entry): Promise<void> {
	const { me, failure } = await parent();
	const target = gate(url.pathname, me, failure);
	if (target !== null) redirect(307, resolve(target));
}
