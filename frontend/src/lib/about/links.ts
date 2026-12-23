/**
 * The addresses the app links to about itself. They are only links: the app never asks GitHub for anything. The source
 * code is not here, it comes from the server (`source_url`), because a modified version has one of its own.
 */
export const PROJECT = 'https://github.com/madotha/gefuel';

/** The user guide. `scripts/wiki.sh check` looks whether docs/wiki/ has this page. */
export const GUIDE = `${PROJECT}/wiki/User-Guide`;
export const LICENCE = `${PROJECT}/blob/main/LICENSE`;
export const ISSUES = `${PROJECT}/issues`;

/** The release notes of this version; a version that is not released has none, so the list of all. */
export const releaseNotes = (version: string): string =>
	/^\d+\.\d+\.\d+$/.test(version) ? `${PROJECT}/releases/tag/v${version}` : `${PROJECT}/releases`;

/** An address as people read it: without the scheme and a slash at the end. */
export const plainAddress = (url: string): string =>
	url.replace(/^https:\/\//, '').replace(/\/$/, '');
