import { redirect } from '@sveltejs/kit';
import { resolve } from '$app/paths';

/** The address of the page "Costs" up to 0.9.0, for bookmarks. Only this one: `/stats/<name>` is free for what comes. */
export const load = () => redirect(308, resolve('/costs'));
