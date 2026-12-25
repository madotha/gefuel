import { inPreparation } from '#lib/version.ts';

/**
 * The addresses the app links to about itself. They are only links: the app never asks GitHub for anything. The source
 * code is not here, it comes from the server (`source_url`), because a modified version has one of its own.
 */
export const PROJECT = 'https://github.com/madotha/gefuel';

/** The user guide. `scripts/wiki.sh check` looks whether docs/wiki/ has this page. */
export const GUIDE = `${PROJECT}/wiki/User-Guide`;
/** The page of the user guide about the map, for admins. */
export const MAP_GUIDE = `${PROJECT}/wiki/Map`;
export const LICENCE = `${PROJECT}/blob/main/LICENSE`;
export const ISSUES = `${PROJECT}/issues`;

/** The notes of this release; while the app runs a version in preparation they may not be there yet, so the list of all. */
export const releaseNotes = (release: string, running: string): string =>
	inPreparation(running) ? `${PROJECT}/releases` : `${PROJECT}/releases/tag/v${release}`;

/** An address as people read it: without the scheme and a slash at the end. */
export const plainAddress = (url: string): string =>
	url.replace(/^https:\/\//, '').replace(/\/$/, '');
