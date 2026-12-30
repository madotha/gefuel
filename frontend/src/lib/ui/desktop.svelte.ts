import { MediaQuery } from 'svelte/reactivity';

/**
 * The one place where the app's code reads the line between the phone layout and the desktop layout. The same widths stand in
 * the media queries of the styles, which do everything that needs no other markup.
 */
export const desktop = new MediaQuery('(min-width: 1100px)');
