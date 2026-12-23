import { OfflineStore } from './store.ts';

/** The one store of the app on this device. */
export const device = new OfflineStore();
