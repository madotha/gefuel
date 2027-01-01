import { costsOffered } from '#lib/costs/offered.ts';
import { hasBoard } from '#lib/dashboard/board.ts';
import type { Me } from '#lib/api/client.ts';
import type { AdminPath } from '#lib/admin/sections.ts';
import { finderEnabled } from '#lib/finder/enabled.ts';
import { m } from '#lib/paraglide/messages.js';
import { pricesEnabled } from '#lib/prices/enabled.ts';
import type { IconName } from '#lib/ui/icons.ts';

/**
 * What the search in "More" and behind Cmd/Ctrl+K finds: the pages, the options of the settings and of the administration, and a few
 * actions. It is part of the app: nothing typed there leaves the device. Never fuel stops, stations or vehicles; the history has its
 * own search for them.
 */

export type EntryPath =
	| '/'
	| '/history'
	| '/costs'
	| '/costs/plans'
	| '/more'
	| '/vehicles'
	| '/stations'
	| '/prices'
	| '/inbox'
	| '/settings'
	| '/settings/fields'
	| '/settings/board'
	| '/settings/import'
	| '/settings/export'
	| '/install'
	| '/about'
	| AdminPath;

/** What decides whether an entry is there for this person on this device. */
export interface Seen {
	me: Me;
	/** The instance has single sign-on. */
	sso: boolean;
	/** The app runs installed. */
	installed: boolean;
	/** There is a keyboard and a mouse. */
	keyboard: boolean;
}

export interface Entry {
	id: string;
	icon: IconName;
	title: () => string;
	/** Below the title, after the place. */
	hint?: () => string;
	/** Other words for it, German and English whatever the language of the app is. Nobody sees them. */
	words: string;
	path?: EntryPath;
	/** On the desktop some options stand on another page. */
	wide?: EntryPath;
	/** The id of the option on its page. None: the page itself. */
	anchor?: string;
	action?: 'add' | 'keys';
	/** Only for admins. The server checks each of their requests in any case. */
	admin?: true;
	offered?: (seen: Seen) => boolean;
}

const reminds = ({ me }: Seen) => costsOffered(me);

export const entries: readonly Entry[] = [
	// ---- What the empty search of the desktop starts with, in this order (`firstIds`) ----
	{
		id: 'add',
		icon: 'plus',
		title: m.nav_add,
		words: 'neu tanken neuer eintrag add new fuel stop log refuel',
		action: 'add'
	},
	{
		id: 'history',
		icon: 'list',
		title: m.nav_history,
		words: 'tankstopps liste history stops list',
		path: '/history'
	},
	{
		id: 'export',
		icon: 'download',
		title: m.export_section,
		words: 'sicherung backup daten herunterladen csv json excel data download',
		path: '/settings',
		wide: '/settings/export',
		anchor: 'export-all'
	},
	{
		id: 'appearance',
		icon: 'moon',
		title: m.appearance_label,
		hint: () => `${m.appearance_light()}, ${m.appearance_dark()}, ${m.appearance_system()}`,
		words: 'dunkelmodus nachtmodus thema farben dunkel hell dark light mode theme appearance night',
		path: '/more',
		anchor: 'appearance'
	},
	{
		id: 'keys',
		icon: 'keyboard',
		title: m.keys_title,
		words: 'tastatur kürzel shortcut hotkey keyboard keys',
		action: 'keys',
		offered: ({ keyboard }) => keyboard
	},

	// ---- Pages ----
	{
		id: 'home',
		icon: 'home',
		title: m.home_title,
		words: 'start startseite dashboard overview home',
		path: '/'
	},
	{
		id: 'costs',
		icon: 'coin',
		title: m.nav_costs,
		words: 'ausgaben geld rechnung werkstatt costs money expenses',
		path: '/costs'
	},
	{
		id: 'plans',
		icon: 'calendar',
		title: m.plans_title,
		words: 'service inspektion tüv vertrag versicherung dates due insurance contract',
		path: '/costs/plans',
		offered: reminds
	},
	{
		id: 'vehicles',
		icon: 'vehicle',
		title: m.vehicles_title,
		words: 'auto motorrad archiv teilen kennzeichen car motorbike archive share plate vehicles',
		path: '/vehicles'
	},
	{
		id: 'stations',
		icon: 'fuel',
		title: m.finder_entry,
		words: 'tankstelle finden nähe autobahn find petrol gas station nearby motorway',
		path: '/stations',
		offered: ({ me }) => finderEnabled(me)
	},
	{
		id: 'prices',
		icon: 'pin',
		title: m.prices_title,
		words: 'spritpreise benzinpreis günstig links fuel prices cheap',
		path: '/prices',
		offered: ({ me }) => pricesEnabled(me)
	},
	{
		id: 'inbox',
		icon: 'bell',
		title: m.inbox_title,
		words: 'glocke nachrichten benachrichtigungen inbox messages notifications bell',
		path: '/inbox'
	},

	// ---- The settings ----
	{
		id: 'display-name',
		icon: 'user',
		title: m.profile_display_name,
		words: 'profil name benutzername profile username display',
		path: '/settings',
		anchor: 'display-name'
	},
	{
		id: 'password',
		icon: 'lock',
		title: m.password_section,
		words: 'kennwort passwort ändern login change password',
		path: '/settings',
		anchor: 'password'
	},
	{
		id: 'two-factor',
		icon: 'shield',
		title: m.totp_section,
		words:
			'2fa mfa totp zweiter faktor authenticator code wiederherstellungscodes sicherheit two factor recovery codes security',
		path: '/settings',
		anchor: 'two-factor'
	},
	{
		id: 'single-sign-on',
		icon: 'link',
		title: m.sso_section,
		words: 'sso oidc single sign-on verbinden trennen connect disconnect provider',
		path: '/settings',
		anchor: 'single-sign-on',
		offered: ({ sso }) => sso
	},
	{
		id: 'devices',
		icon: 'monitor',
		title: m.devices_title,
		words: 'sitzungen geräte abmelden angemeldet handy browser sessions devices signed in sign out',
		path: '/settings',
		anchor: 'devices'
	},
	{
		id: 'access-keys',
		icon: 'link',
		title: m.program_title,
		words:
			'api schlüssel key token dashboard homepage widget home assistant schnittstelle script programm',
		path: '/settings',
		anchor: 'access-keys',
		offered: ({ me }) => me.access_keys_enabled
	},
	{
		id: 'invitations',
		icon: 'user-plus',
		title: m.invitations_section,
		words: 'einladen freunde familie link invite friends family',
		path: '/settings',
		anchor: 'invitations',
		offered: ({ me }) => me.can_invite && !me.is_admin
	},
	{
		id: 'default-vehicle',
		icon: 'vehicle',
		title: m.defaults_vehicle,
		words: 'standard fahrzeug auto vorauswahl default vehicle car',
		path: '/settings',
		wide: '/vehicles',
		anchor: 'default-vehicle'
	},
	{
		id: 'default-currency',
		icon: 'coin',
		title: m.defaults_currency,
		words: 'standard währung euro franken geld chf eur default currency money',
		path: '/settings',
		wide: '/vehicles',
		anchor: 'default-currency'
	},
	{
		id: 'fields',
		icon: 'list',
		title: m.fields_title,
		words:
			'formular eingabe ausblenden notiz tags rabatt tageskilometer form fields hide note discount',
		path: '/settings/fields'
	},
	{
		id: 'board',
		icon: 'chart',
		title: m.board_title,
		words: 'kacheln dashboard startseite anordnen widgets tiles overview arrange',
		path: '/settings/board',
		offered: ({ me }) => hasBoard(me)
	},
	{
		id: 'offer-costs',
		icon: 'coin',
		title: m.costs_offer,
		words: 'fahrzeugkosten ausgaben ausblenden costs expenses hide',
		path: '/settings',
		wide: '/settings/fields',
		anchor: 'costs',
		offered: ({ me }) => me.costs_enabled
	},
	{
		id: 'reminders',
		icon: 'calendar',
		title: m.reminders_title,
		words: 'erinnern vorwarnung termine zeitzone tage reminders dates time zone days before',
		path: '/settings',
		wide: '/vehicles',
		anchor: 'reminders',
		offered: reminds
	},
	{
		id: 'push',
		icon: 'bell',
		title: m.push_title,
		words: 'benachrichtigung mitteilung handy notification push alert phone',
		path: '/settings',
		wide: '/vehicles',
		anchor: 'push',
		offered: (seen) => seen.me.push_enabled && reminds(seen)
	},
	{
		id: 'channels',
		icon: 'share',
		title: m.search_channels,
		words: 'telegram discord mail email e-mail benachrichtigung notification channels',
		path: '/settings',
		wide: '/vehicles',
		anchor: 'channels',
		offered: (seen) => seen.me.reminder_channels && reminds(seen)
	},
	{
		id: 'import',
		icon: 'upload',
		title: m.import_title,
		words: 'einlesen tabelle excel xlsx ods csv übernehmen umzug import spreadsheet move',
		path: '/settings/import'
	},

	// ---- The rest of "More" ----
	{
		id: 'language',
		icon: 'settings',
		title: m.language_label,
		words: 'deutsch englisch sprache language german english',
		path: '/more',
		anchor: 'language'
	},
	{
		id: 'sign-out',
		icon: 'sign-out',
		title: m.action_logout,
		words: 'ausloggen logout log out sign out abmelden',
		path: '/more',
		anchor: 'sign-out'
	},
	{
		id: 'help',
		icon: 'help',
		title: m.help_guide,
		words: 'hilfe handbuch wiki help guide manual',
		path: '/more',
		anchor: 'help'
	},
	{
		id: 'install',
		icon: 'install',
		title: m.install_title,
		words: 'installieren app homescreen startbildschirm install home screen',
		path: '/install',
		offered: ({ installed }) => !installed
	},
	{
		id: 'about',
		icon: 'info',
		title: m.about_title,
		words:
			'version neu änderungen quellcode lizenz fehler melden about news changes source licence bug',
		path: '/about'
	},

	// ---- The administration ----
	{
		id: 'admin-users',
		icon: 'users',
		title: m.admin_users_section,
		words: 'konten accounts sperren rolle admin passwort zurücksetzen users disable role reset',
		path: '/admin/users',
		admin: true
	},
	{
		id: 'admin-invite',
		icon: 'user-plus',
		title: m.invitations_section,
		words: 'einladen neue benutzer link freunde invite new users friends',
		path: '/admin/access',
		anchor: 'invite',
		admin: true
	},
	{
		id: 'admin-who-invites',
		icon: 'users',
		title: m.invite_new_users_label,
		words: 'einladen registrierung wer darf invite registration who may',
		path: '/admin/access',
		anchor: 'invite-new-users',
		admin: true
	},
	{
		id: 'admin-password-login',
		icon: 'lock',
		title: m.password_login_label,
		words: 'kennwort sso oidc login beschränken password sign-in restrict',
		path: '/admin/access',
		anchor: 'password-login',
		admin: true,
		offered: ({ sso }) => sso
	},
	{
		id: 'admin-share-list',
		icon: 'share',
		title: () => `${m.sharing_admin_title()}: ${m.sharing_list()}`,
		words: 'teilen personen liste sharing people list vehicles',
		path: '/admin/features',
		anchor: 'sharing-list',
		admin: true
	},
	{
		id: 'admin-share-link',
		icon: 'link',
		title: () => `${m.sharing_admin_title()}: ${m.sharing_link_way()}`,
		words: 'teilen link sharing vehicles',
		path: '/admin/features',
		anchor: 'sharing-link',
		admin: true
	},
	{
		id: 'admin-costs',
		icon: 'coin',
		title: m.admin_costs_header,
		words: 'kosten ausgaben costs expenses',
		path: '/admin/features',
		anchor: 'costs',
		admin: true
	},
	{
		id: 'admin-photos',
		icon: 'camera',
		title: m.admin_photos_label,
		words: 'foto bild fahrzeug photo picture image vehicle',
		path: '/admin/features',
		anchor: 'photos',
		admin: true
	},
	{
		id: 'admin-keys',
		icon: 'link',
		title: m.admin_keys_label,
		words: 'api schlüssel key token dashboard homepage widget programm program',
		path: '/admin/features',
		anchor: 'access-keys',
		admin: true
	},
	{
		id: 'admin-push',
		icon: 'bell',
		title: m.admin_push_label,
		words: 'benachrichtigung notification push',
		path: '/admin/features',
		anchor: 'push',
		admin: true
	},
	{
		id: 'admin-mail',
		icon: 'bell',
		title: m.admin_mail_label,
		words: 'mail email smtp erinnerung reminder',
		path: '/admin/features',
		anchor: 'mail',
		admin: true
	},
	{
		id: 'admin-telegram',
		icon: 'bell',
		title: m.admin_telegram_label,
		words: 'bot erinnerung reminder',
		path: '/admin/features',
		anchor: 'telegram',
		admin: true
	},
	{
		id: 'admin-discord',
		icon: 'bell',
		title: m.admin_discord_label,
		words: 'webhook erinnerung reminder',
		path: '/admin/features',
		anchor: 'discord',
		admin: true
	},
	{
		id: 'admin-stations',
		icon: 'fuel',
		title: m.admin_finder_label,
		words: 'tankstellen finden suche stations finder',
		path: '/admin/features',
		anchor: 'stations',
		admin: true
	},
	{
		id: 'admin-prices',
		icon: 'pin',
		title: m.admin_prices_label,
		words: 'spritpreise links fuel prices',
		path: '/admin/features',
		anchor: 'fuel-prices',
		admin: true
	},
	{
		id: 'admin-map',
		icon: 'map',
		title: m.admin_map_title,
		words: 'karte kartenbild länder openstreetmap herunterladen map picture countries download',
		path: '/admin/map',
		anchor: 'map-picture',
		admin: true
	},
	{
		id: 'admin-name',
		icon: 'home',
		title: m.setup_instance_name,
		words: 'instanz name titel instance title',
		path: '/admin/instance',
		anchor: 'instance-name',
		admin: true
	},
	{
		id: 'admin-language',
		icon: 'settings',
		title: m.setup_language,
		words: 'instanz sprache instance language default',
		path: '/admin/instance',
		anchor: 'instance-language',
		admin: true
	},
	{
		id: 'admin-currency',
		icon: 'coin',
		title: m.setup_currency,
		words: 'instanz währung instance currency default',
		path: '/admin/instance',
		anchor: 'instance-currency',
		admin: true
	}
];

/** On the desktop's empty search. */
export const firstIds = ['add', 'history', 'export', 'appearance', 'keys'];

export const pathOf = (entry: Entry, wide: boolean): EntryPath | undefined =>
	(wide ? entry.wide : undefined) ?? entry.path;

/** The page an option stands on, in words; null for what is a page or an action itself. */
export function placeOf(entry: Entry, wide: boolean): string | null {
	const path = pathOf(entry, wide);
	if (path === undefined || entry.anchor === undefined) return entry.admin ? m.admin_title() : null;
	switch (path) {
		case '/more':
			return m.more_title();
		case '/vehicles':
			return m.vehicles_title();
		case '/settings':
			return wide ? m.more_account() : m.settings_title();
		case '/settings/fields':
			return m.fields_title();
		case '/settings/export':
			return m.settings_title();
		case '/admin/access':
			return `${m.admin_title()} · ${m.admin_group_access()}`;
		case '/admin/features':
			return `${m.admin_title()} · ${m.admin_group_features()}`;
		case '/admin/instance':
			return `${m.admin_title()} · ${m.admin_section()}`;
		default:
			return entry.admin ? m.admin_title() : null;
	}
}

/** What this person has on this device. */
export const entriesFor = (seen: Seen): Entry[] =>
	entries.filter((entry) => (!entry.admin || seen.me.is_admin) && (entry.offered?.(seen) ?? true));
