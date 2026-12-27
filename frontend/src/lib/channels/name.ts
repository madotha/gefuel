import type { ChannelKind } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/** What a channel is called: Telegram and Discord are names. */
export const channelName = (kind: ChannelKind): string =>
	({ mail: m.channel_mail(), telegram: 'Telegram', discord: 'Discord' })[kind];
