/**
 * Typed client for the Gefuel API, built on the types generated from backend/openapi.json.
 *
 * Same origin only (relative /api/v1 paths), JSON only, cookies sent by the browser. Errors
 * arrive as application/problem+json with a stable `code`; they are turned into a `Failure`
 * the pages act on: 401 means "log in", 403 password_change_required means "change the
 * password first", 429 and 503 carry the seconds from Retry-After.
 */
import type { components } from './schema';
import type { ThemeMode } from '../appearance/theme.ts';

type Schemas = components['schemas'];
export type Me = Schemas['MeResponse'];
export type InstanceInfo = Schemas['InstanceInfo'];
export type InstanceSettings = Schemas['InstanceSettings'];
export type UpdateInstanceSettings = Schemas['UpdateInstanceSettings'];
export type ChangePassword = Schemas['ChangePassword'];
export type LoginRequest = Schemas['LoginRequest'];
export type ExchangeRate = Schemas['RateResponse'];
export type FieldError = Schemas['FieldError'];
export type SecondFactorRequired = Schemas['SecondFactorRequired'];
export type TotpStatus = Schemas['TotpStatus'];
export type TotpSetup = Schemas['TotpSetup'];
export type RecoveryCodes = Schemas['RecoveryCodes'];
export type DisableTotp = Schemas['DisableTotp'];
export type TotpLoginResponse = Schemas['TotpLoginResponse'];
export type AuthorizationRedirect = Schemas['AuthorizationRedirect'];
export type SingleSignOn = Schemas['SingleSignOn'];
export type LinkReturn = Schemas['LinkReturn'];
export type PasswordLoginMode = Schemas['PasswordLoginMode'];
export type InviteNewUsers = Schemas['InviteNewUsers'];
export type CreatedInvitation = Schemas['CreatedInvitation'];
export type InvitationInfo = Schemas['InvitationInfo'];
export type InvitationPreview = Schemas['InvitationPreview'];
export type MemberRole = Schemas['MemberRole'];
export type MemberInfo = Schemas['MemberInfo'];
export type MemberCandidate = Schemas['MemberCandidate'];
export type MemberCandidates = Schemas['MemberCandidates'];
export type CreatedVehicleInvitation = Schemas['CreatedVehicleInvitation'];
export type VehicleInvitationInfo = Schemas['VehicleInvitationInfo'];
export type JoinedVehicle = Schemas['JoinedVehicle'];
export type AcceptInvitation = Schemas['AcceptInvitation'];
export type AcceptWithProvider = Schemas['AcceptWithProvider'];
export type AdminUserInfo = Schemas['AdminUserInfo'];
export type UserPage = Schemas['UserPage'];
export type OneTimePassword = Schemas['OneTimePassword'];
export type Vehicle = Schemas['VehicleResponse'];
export type Plate = Schemas['PlateResponse'];
export type VehicleKind = Schemas['VehicleKind'];
export type FuelType = Schemas['FuelType'];
export type CreateVehicle = Schemas['CreateVehicle'];
export type UpdateVehicle = Schemas['UpdateVehicle'];
export type ArchiveVehicle = Schemas['ArchiveVehicle'];
export type CreatePlate = Schemas['CreatePlate'];
export type UpdatePlate = Schemas['UpdatePlate'];
export type UpdateProfile = Schemas['UpdateProfile'];
export type FuelStop = Schemas['FuelStopResponse'];
export type CreateFuelStop = Schemas['CreateFuelStop'];
export type UpdateFuelStop = Schemas['UpdateFuelStop'];
export type VehicleSummary = Schemas['SummaryResponse'];
export type TileId = Schemas['TileId'];
export type SummaryTiles = Schemas['SummaryTiles'];
export type Station = Schemas['StationResponse'];
/** A station in the vehicle's own list. */
export type ListedStation = Schemas['ListedStation'];
export type Motorway = Schemas['Motorway'];
export type MapInfo = Schemas['MapInfo'];
export type MapTiles = Schemas['MapTiles'];
export type MapPicture = Schemas['MapPicture'];
export type MapStation = Schemas['MapStationResponse'];
export type AreaStations = Schemas['AreaStations'];
export type FoundOnMap = Schemas['SearchResults'];
export type MapPlace = Schemas['PlaceResponse'];
export type MapAdministration = Schemas['MapAdministration'];
export type MapCountry = Schemas['MapCountry'];
export type OdometerNeighbours = Schemas['OdometerNeighbours'];
/** The stop a deletion with a gap can mark. */
export type NextStop = Schemas['NextStop'];
export type FuelStopPage = Schemas['FuelStopPage'];
/** A stop as the person saw it. */
export type StopVersion = Schemas['StopVersion'];
export type BatchResult = Schemas['BatchResult'];
/** A month of fuel stops, as releases before 0.10.0 have kept it on the device. */
export type MonthTotal = Schemas['MonthResponse'];
/** Something paid or done for a vehicle besides fuel. */
export type Cost = Schemas['CostResponse'];
export type CostCategory = Schemas['CostCategory'];
export type CostGroup = Schemas['CostGroup'];
export type CreateCost = Schemas['CreateCost'];
export type UpdateCost = Schemas['UpdateCost'];
/** What was paid in a month or a year. */
export type CostPeriod = Schemas['CostPeriodResponse'];
export type CostYear = Schemas['CostYearResponse'];
export type CostYears = Schemas['CostYearsResponse'];
/** The history behind each number of the overview, by the name in its address; each further page adds its answer. */
export interface StatAnswers {
	consumption: Schemas['ConsumptionStatResponse'];
	'fuel-costs': Schemas['FuelCostStatResponse'];
	price: Schemas['PriceStatResponse'];
	stops: Schemas['StopStatResponse'];
	distance: Schemas['DistanceStatResponse'];
	savings: Schemas['SavingsStatResponse'];
	stations: Schemas['StationStatResponse'];
}
export type StatName = keyof StatAnswers;
export type ConsumptionStat = StatAnswers['consumption'];
export type FuelCostStat = StatAnswers['fuel-costs'];
export type PriceStat = StatAnswers['price'];
export type StopStat = StatAnswers['stops'];
export type DistanceStat = StatAnswers['distance'];
export type SavingsStat = StatAnswers['savings'];
export type StationsStat = StatAnswers['stations'];
export type StatBucket = Schemas['StatBucket'];
export type StatMedian = Schemas['StatMedian'];
export type StatPrice = Schemas['StatPrice'];
export type StatPriceMark = Schemas['StatPriceMark'];
export type StatTotals = Schemas['StatTotals'];
export type StatStretch = Schemas['StatStretch'];
export type StatPeriod = Schemas['StatPeriod'];
export type StatVerdict = Schemas['StatVerdict'];
/** The period of a statistic: one of the names, or a calendar year. */
export type PeriodChoice = Schemas['StatPeriodName'] | number;
/** A page of the history: fuel stops and costs in one list. */
export type HistoryPage = Schemas['HistoryPage'];
export type HistoryMonth = Schemas['HistoryMonth'];
export type HistoryMatching = Schemas['HistoryMatching'];
/** Something that comes due: a service, an inspection, a repeating payment, a contract. */
export type Plan = Schemas['PlanResponse'];
export type PlanKind = Schemas['PlanKind'];
export type PlanState = Schemas['PlanState'];
/** What would be due next. */
export type NextDue = Schemas['NextDue'];
export type Plans = Schemas['PlansResponse'];
/** The odometer today, estimated from the readings of the vehicle. */
export type OdometerEstimate = Schemas['OdometerEstimate'];
export type CreatePlan = Schemas['CreatePlan'];
export type UpdatePlan = Schemas['UpdatePlan'];
/** What the app said to this person. */
export type Inbox = Schemas['InboxResponse'];
export type InboxEntry = Schemas['InboxEntry'];
/** Push messages: the person's devices, and what a browser needs to subscribe. */
export type PushSettings = Schemas['PushSettings'];
/** One way for reminders besides push: mail, Telegram or Discord. */
export type ReminderChannel = Schemas['ReminderChannel'];
export type ChannelKind = Schemas['ChannelKind'];
export type PushDevice = Schemas['PushDevice'];
export type SessionInfo = Schemas['SessionInfo'];
export type KeyKind = Schemas['KeyKind'];
export type AccessKeyInfo = Schemas['AccessKeyInfo'];
export type NewAccessKey = Schemas['NewAccessKey'];
/** Which entries the history shows. */
export type HistoryKind = 'all' | 'fuel' | 'costs';
/** A year of the fuel stops. */
export type FuelYear = Schemas['YearResponse'];
export type ImportRequest = Schemas['ImportRequest'];
export type ImportAnswer = Schemas['ImportAnswer'];
/** What is wrong with an import on one vehicle. */
export type ImportFindings = Schemas['ImportFindings'];
export type StoredImport = Schemas['ImportResponse'];
export type FileKind = Schemas['FileKind'];

/** Which stops of a vehicle: of one year, with a text in the station, the note or a tag, at one station. */
export interface StopFilter {
	year?: number | null;
	text?: string;
	/** A stop there stands for the station, which has no ID of its own. Only for the history. */
	station?: string | null;
}

/** The station for several stops; without a pin they have none afterwards. */
export interface StationChoice {
	name: string;
	/** Latitude and longitude as decimal strings. */
	pin?: { lat: string; lon: string } | null;
	/** The station of OpenStreetMap, when it was taken over from the map. */
	osmId?: string | null;
}

/** A part of the map, in degrees with up to 6 decimals. */
export interface MapArea {
	south: string;
	west: string;
	north: string;
	east: string;
}

/** Most stops `changeFuelStops` takes at once, and the most per page of `fuelStops`. */
export const BATCH_MAX = 200;

export type Failure =
	/**
	 * No (valid) session: go to the login page. `code` says why: `unauthorized`, or at the TOTP
	 * step `totp_attempts_used_up` or `totp_reset`.
	 */
	| { kind: 'unauthorized'; code: string }
	/** The session may only change its password. */
	| { kind: 'password_change_required' }
	/** 429 (rate limit, login pause) or 503 (busy, unavailable); retry after `seconds` if known. */
	| { kind: 'retry'; status: number; code: string; seconds: number | null }
	/** 422 with the rejected fields. */
	| { kind: 'validation'; errors: FieldError[] }
	/** Any other answer, e.g. invalid_credentials, forbidden, not_found, internal. */
	| {
			kind: 'problem';
			status: number;
			code: string;
			requestId: string | null;
			/** Only for users_without_single_sign_on: how many users it concerns. */
			affectedUsers?: number;
			/** Only for version_conflict: the entry as it is now. */
			current?: unknown;
			/** Only for odometer_out_of_order: the stops the odometer does not fit between. */
			neighbours?: OdometerNeighbours;
			/** Only for consumption_gap when one stop is deleted: the stop to mark. */
			nextStop?: NextStop;
			/** Only for consumption_gap when several stops are deleted: the stops to mark, oldest first. */
			nextStops?: NextStop[];
			/** Only for import_refused: what is wrong, by vehicle and row. */
			findings?: ImportFindings[];
	  }
	/** No answer at all (offline, server down, blocked). */
	| { kind: 'network' };

export class ApiError extends Error {
	constructor(readonly failure: Failure) {
		super(`API request failed: ${failure.kind}`);
		this.name = 'ApiError';
	}
}

/** The failure behind an error thrown by `request`; anything else counts as a network failure. */
export function failureOf(error: unknown): Failure {
	return error instanceof ApiError ? error.failure : { kind: 'network' };
}

/** Seconds from a Retry-After header: delta-seconds or an HTTP date; null if missing or invalid. */
export function parseRetryAfter(value: string | null, now: number = Date.now()): number | null {
	if (value === null) return null;
	const text = value.trim();
	if (/^\d+$/.test(text)) return Number(text);
	// An HTTP date ("Sun, 20 Dec 2026 12:00:30 GMT"), not some other number.
	if (!/^[A-Za-z]{3}, /.test(text)) return null;
	const at = Date.parse(text);
	if (Number.isNaN(at)) return null;
	return Math.max(0, Math.ceil((at - now) / 1000));
}

interface ProblemBody {
	code?: unknown;
	errors?: unknown;
	request_id?: unknown;
	affected_users?: unknown;
	current?: unknown;
	neighbours?: unknown;
	next_stop?: unknown;
	next_stops?: unknown;
	vehicles?: unknown;
}

const isObject = (value: unknown): value is Record<string, unknown> =>
	typeof value === 'object' && value !== null && !Array.isArray(value);

function fieldErrorsOf(value: unknown): FieldError[] {
	if (!Array.isArray(value)) return [];
	return value
		.filter(isObject)
		.filter((e) => typeof e.field === 'string' && typeof e.code === 'string')
		.map((e) => ({ field: e.field as string, code: e.code as string }));
}

/** Maps an error answer (status, headers, parsed body or null) to a Failure. */
export function toFailure(status: number, headers: Headers, body: unknown): Failure {
	const problem: ProblemBody = isObject(body) ? body : {};
	const code = typeof problem.code === 'string' ? problem.code : '';
	// invalid_credentials is a wrong login, not a missing session.
	if (status === 401 && code !== 'invalid_credentials') {
		return { kind: 'unauthorized', code: code || 'unauthorized' };
	}
	if (status === 403 && code === 'password_change_required') {
		return { kind: 'password_change_required' };
	}
	if (status === 429 || status === 503) {
		return { kind: 'retry', status, code, seconds: parseRetryAfter(headers.get('retry-after')) };
	}
	if (status === 422 && code === 'validation') {
		return { kind: 'validation', errors: fieldErrorsOf(problem.errors) };
	}
	return {
		kind: 'problem',
		status,
		code,
		requestId: typeof problem.request_id === 'string' ? problem.request_id : null,
		...(typeof problem.affected_users === 'number'
			? { affectedUsers: problem.affected_users }
			: {}),
		...(isObject(problem.current) ? { current: problem.current } : {}),
		...(isObject(problem.neighbours)
			? { neighbours: problem.neighbours as OdometerNeighbours }
			: {}),
		...(isObject(problem.next_stop) ? { nextStop: problem.next_stop as NextStop } : {}),
		...(Array.isArray(problem.next_stops)
			? { nextStops: problem.next_stops.filter(isObject) as NextStop[] }
			: {}),
		...(code === 'import_refused' && Array.isArray(problem.vehicles)
			? { findings: problem.vehicles.filter(isObject) as ImportFindings[] }
			: {})
	};
}

/** Where a failure sends the user, if anywhere. */
export function redirectFor(failure: Failure): '/login' | '/password' | null {
	switch (failure.kind) {
		case 'unauthorized':
			return '/login';
		case 'password_change_required':
			return '/password';
		default:
			return null;
	}
}

/** Whether a login answer asks for the second factor. */
export function needsSecondFactor(
	answer: Me | SecondFactorRequired
): answer is SecondFactorRequired {
	return 'second_factor' in answer;
}

/** Field name to error code, for showing errors next to the inputs. */
export function fieldErrors(failure: Failure): Record<string, string> {
	if (failure.kind !== 'validation') return {};
	return Object.fromEntries(failure.errors.map((e) => [e.field, e.code]));
}

export type Fetch = typeof fetch;
type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/** One API call. Throws ApiError for anything but a 2xx answer. */
/** Counts requests that change something, when they are sent and again when they are through. */
let writing = 0;
export const writes = (): number => writing;

/** Counts the answers "not signed in": what the server said about the account before one no longer holds. */
let turnedAway = 0;
export const refusals = (): number => turnedAway;

export async function request<T>(
	method: Method,
	path: `/api/v1/${string}`,
	body?: unknown,
	fetchFn: Fetch = fetch,
	/** Give up after this time and count it as a network failure. */
	timeoutMs?: number,
	/** Ends the request when its answer is not needed any more; counts as a network failure, too. */
	cancel?: AbortSignal,
	/** Goes on when the app is closed meanwhile. */
	keepalive = false
): Promise<T> {
	// Relative paths only: the app never talks to another origin.
	if (!path.startsWith('/api/v1/') || path.includes('//')) {
		throw new Error(`not an API path: ${path}`);
	}
	const headers: Record<string, string> = { accept: 'application/json' };
	const file = body instanceof Blob;
	if (body !== undefined) headers['content-type'] = file ? body.type : 'application/json';
	let response: Response;
	if (method !== 'GET') writing += 1;
	try {
		response = await fetchFn(path, {
			method,
			headers,
			body: body === undefined ? undefined : file ? body : JSON.stringify(body),
			credentials: 'same-origin',
			cache: 'no-store',
			redirect: 'error',
			...(keepalive ? { keepalive } : {}),
			signal: cancel ?? (timeoutMs === undefined ? undefined : AbortSignal.timeout(timeoutMs))
		});
	} catch {
		throw new ApiError({ kind: 'network' });
	} finally {
		if (method !== 'GET') writing += 1;
	}
	if (response.ok) {
		if (response.status === 204) return undefined as T;
		return (await response.json()) as T;
	}
	let parsed: unknown = null;
	try {
		parsed = await response.json();
	} catch {
		// Not JSON (e.g. a proxy's error page): the status alone decides.
	}
	if (response.status === 401) turnedAway += 1;
	throw new ApiError(toFailure(response.status, response.headers, parsed));
}

const vehiclePath = (id: string) => `/api/v1/vehicles/${encodeURIComponent(id)}` as const;
const stopPath = (vehicle: string, id: string) =>
	`${vehiclePath(vehicle)}/fuel-stops/${encodeURIComponent(id)}` as const;

const costPath = (vehicle: string, id: string) =>
	`${vehiclePath(vehicle)}/costs/${encodeURIComponent(id)}` as const;

const planPath = (vehicle: string, id: string) =>
	`${vehiclePath(vehicle)}/plans/${encodeURIComponent(id)}` as const;

const countryPath = (code: string) =>
	`/api/v1/admin/map/countries/${encodeURIComponent(code)}` as const;

/** The filter as query parameters; an empty text is no filter. */
function filterQuery(filter: StopFilter): URLSearchParams {
	const query = new URLSearchParams();
	if (filter.year != null) query.set('year', String(filter.year));
	const text = filter.text?.trim();
	if (text) query.set('q', text);
	if (filter.station != null) query.set('station', filter.station);
	return query;
}

const withQuery = (path: `/api/v1/${string}`, query: URLSearchParams): `/api/v1/${string}` =>
	query.size === 0 ? path : `${path}?${query}`;

const memberPath = (vehicle: string, user: string) =>
	`${vehiclePath(vehicle)}/members/${encodeURIComponent(user)}` as const;

/** Bad reception at a pump: nobody waits longer for an answer. Sending a stop again is safe. */
const PUMP_TIMEOUT_MS = 20_000;

/** What the app asks for at its start and for its screens: after this the copies on the device stand in, or an error with "try again". */
const START_TIMEOUT_MS = 10_000;
/** The server waits as long for a picture. */
const PHOTO_TIMEOUT_MS = 60_000;
/** A page of the history; one of up to 200 entries is larger, and weak reception takes longer for it. */
const pageTimeout = (limit = 0) => (limit > 50 ? PUMP_TIMEOUT_MS : START_TIMEOUT_MS);

/** Changing up to 200 stops takes the server longer than one. */
const BATCH_TIMEOUT_MS = 60_000;

/** Up to 5000 stops, and exchange rates that have to be fetched before. */
const IMPORT_TIMEOUT_MS = 120_000;

/** The results of a batch, in the order of `body.stops`. */
const batch = async (vehicle: string, body: Schemas['BatchFuelStops']): Promise<BatchResult[]> => {
	const path = `${vehiclePath(vehicle)}/fuel-stops/batch` as const;
	const answer = await request<Schemas['BatchResponse']>(
		'POST',
		path,
		body,
		undefined,
		BATCH_TIMEOUT_MS
	);
	return answer.results;
};

/** The same for costs. The server never refuses a single one. */
const costBatch = async (
	vehicle: string,
	body: Schemas['BatchCosts']
): Promise<Schemas['CostBatchResult'][]> => {
	const path = `${vehiclePath(vehicle)}/costs/batch` as const;
	const answer = await request<Schemas['CostBatchResponse']>(
		'POST',
		path,
		body,
		undefined,
		BATCH_TIMEOUT_MS
	);
	return answer.results;
};

/** The endpoints the app uses. `fetchFn` lets SvelteKit load functions pass their own fetch. */
export const api = {
	instance: (fetchFn?: Fetch) =>
		request<InstanceInfo>('GET', '/api/v1/instance', undefined, fetchFn, START_TIMEOUT_MS),
	me: (fetchFn?: Fetch) => request<Me>('GET', '/api/v1/me', undefined, fetchFn, START_TIMEOUT_MS),
	/** A `SecondFactorRequired` answer means: send the TOTP code next (`loginTotp`). */
	login: (body: LoginRequest) =>
		request<Me | SecondFactorRequired>('POST', '/api/v1/auth/login', body),
	loginTotp: (code: string) => request<TotpLoginResponse>('POST', '/api/v1/auth/totp', { code }),
	/** Also ends a login that waits for its TOTP code. */
	logout: () =>
		request<void>('POST', '/api/v1/auth/logout', undefined, undefined, START_TIMEOUT_MS),
	/** Where the account is signed in, the one used last first. */
	sessions: () => request<SessionInfo[]>('GET', '/api/v1/me/sessions'),
	endSession: (id: string) =>
		request<void>('DELETE', `/api/v1/me/sessions/${encodeURIComponent(id)}`),
	/** Signs out every device but this one. */
	endOtherSessions: () => request<void>('DELETE', '/api/v1/me/sessions'),
	/** The keys of other programs. */
	accessKeys: () => request<AccessKeyInfo[]>('GET', '/api/v1/me/access-keys'),
	createAccessKey: (body: Schemas['CreateAccessKey']) =>
		request<NewAccessKey>('POST', '/api/v1/me/access-keys', body),
	renewAccessKey: (id: string) =>
		request<AccessKeyInfo>('POST', `/api/v1/me/access-keys/${encodeURIComponent(id)}/renew`),
	revokeAccessKey: (id: string) =>
		request<void>('DELETE', `/api/v1/me/access-keys/${encodeURIComponent(id)}`),
	updateProfile: (display_name: string) => request<Me>('PATCH', '/api/v1/me', { display_name }),
	/** The theme of the account: system, light or dark. */
	setColorMode: (color_mode: ThemeMode) => request<Me>('PATCH', '/api/v1/me', { color_mode }),
	/** Where one field of the form for a fuel stop stands from now on; null: all of them as in the standard. */
	setStopFields: (fuel_stop: Schemas['ChangeFormFields']['fuel_stop']) =>
		request<Me>('PATCH', '/api/v1/me', { form_fields: { fuel_stop } }),
	/** The columns of the history as a table besides the day, always the whole list; `null`: back to the standard. */
	setHistoryColumns: (history_columns: (Me['history_columns'] & object) | null) =>
		request<Me>('PATCH', '/api/v1/me', { history_columns }),
	/** The tiles of the overview, always the whole list in its order; `null`: back to the standard. */
	setBoard: (tiles: readonly TileId[] | null) =>
		request<Me>('PATCH', '/api/v1/me/board', { tiles: tiles === null ? null : [...tiles] }),
	/** A small JPEG (`photo.ts`); the one before is gone. */
	setVehiclePhoto: (vehicle: string, picture: Blob) =>
		request<Vehicle>('PUT', `${vehiclePath(vehicle)}/photo`, picture, fetch, PHOTO_TIMEOUT_MS),
	removeVehiclePhoto: (vehicle: string) =>
		request<Vehicle>('DELETE', `${vehiclePath(vehicle)}/photo`),
	/** The tiles of the overview for this vehicle only; `null`: the choice for all vehicles counts again. */
	setVehicleBoard: (vehicle: string, tiles: readonly TileId[] | null) =>
		request<Vehicle>('PATCH', `${vehiclePath(vehicle)}/board`, {
			tiles: tiles === null ? null : [...tiles]
		}),
	/** The person closed the list of changes of this release (`X.Y.Z`); an older one than the stored one changes nothing. */
	setNewsSeen: (news_seen: string) => request<Me>('PATCH', '/api/v1/me', { news_seen }),
	/** No hint to install the app any more, on every device. */
	closeInstallHint: () => request<Me>('PATCH', '/api/v1/me', { install_hint_closed: true }),
	/** Whether the app offers this person costs besides fuel. */
	setCostsHidden: (costs_hidden: boolean) => request<Me>('PATCH', '/api/v1/me', { costs_hidden }),
	/** The person's day and hours for reminders, by the name of the browser's time zone. */
	setTimeZone: (time_zone: string) => request<Me>('PATCH', '/api/v1/me', { time_zone }),
	/** How early to remind; `null`: the app's default. */
	setLead: (body: Pick<UpdateProfile, 'lead_days' | 'lead_km'>) =>
		request<Me>('PATCH', '/api/v1/me', body),
	/** What a push message says on the lock screen. */
	setNotifyDetail: (notify_detail: 'hint' | 'detail') =>
		request<Me>('PATCH', '/api/v1/me', { notify_detail }),
	/** The devices with push messages, and the key a browser needs to subscribe. */
	push: () => request<PushSettings>('GET', '/api/v1/me/push'),
	/** Switches push messages on for this browser, or confirms them: a repeat changes nothing. */
	addPushDevice: (body: Schemas['NewPushDevice']) =>
		request<PushDevice>('POST', '/api/v1/me/push/devices', body),
	removePushDevice: (id: string) => request<void>('DELETE', `/api/v1/me/push/devices/${id}`),
	testPushDevice: (id: string) =>
		request<Schemas['PushTest']>('POST', `/api/v1/me/push/devices/${id}/test`),
	/** Mail, Telegram and Discord for this person's reminders: which there are, and how far each is. */
	channels: () => request<Schemas['ReminderChannels']>('GET', '/api/v1/me/channels'),
	/** Sets one up. Mail: a code is sent; Telegram: the answer has the link to the bot; Discord counts at once. */
	addChannel: (kind: ChannelKind, body: Schemas['NewReminderChannel']) =>
		request<Schemas['AddedReminderChannel']>('POST', `/api/v1/me/channels/${kind}`, body),
	confirmMail: (code: string) =>
		request<ReminderChannel>('POST', '/api/v1/me/channels/mail/confirm', { code }),
	testChannel: (kind: ChannelKind) =>
		request<Schemas['ChannelTest']>('POST', `/api/v1/me/channels/${kind}/test`),
	removeChannel: (kind: ChannelKind) => request<void>('DELETE', `/api/v1/me/channels/${kind}`),
	/** No reminders by mail any more, by the link in one; the answer is the same for every token. */
	unsubscribe: (token: string) =>
		request<void>('POST', `/api/v1/channels/unsubscribe/${encodeURIComponent(token)}`),
	/** The vehicles the user can see (own and shared), by name. */
	vehicles: (fetchFn?: Fetch) =>
		request<Vehicle[]>('GET', '/api/v1/vehicles', undefined, fetchFn, START_TIMEOUT_MS),
	/** The vehicle the app shows and logs stops for. */
	setDefaultVehicle: (id: string, fetchFn?: Fetch) =>
		request<Me>('PATCH', '/api/v1/me', { default_vehicle_id: id }, fetchFn, START_TIMEOUT_MS),
	/** The default vehicle and the currency of new vehicles; `null`: none chosen, the instance's. */
	updateVehicleDefaults: (body: Pick<UpdateProfile, 'default_vehicle_id' | 'default_currency'>) =>
		request<Me>('PATCH', '/api/v1/me', body),
	createVehicle: (body: CreateVehicle) => request<Vehicle>('POST', '/api/v1/vehicles', body),
	/** Refused with version_conflict (and the vehicle as it is now) unless `version` is the current one. */
	updateVehicle: (id: string, body: UpdateVehicle) =>
		request<Vehicle>('PUT', vehiclePath(id), body),
	/** For everyone who sees it. There is no way back in the app. */
	deleteVehicle: (id: string) => request<void>('DELETE', vehiclePath(id)),
	/** Sold or scrapped: it stays, only to look at (owner only). Refused with version_conflict like a change. */
	archiveVehicle: (id: string, body: ArchiveVehicle) =>
		request<Vehicle>('POST', `${vehiclePath(id)}/archive`, body),
	/** Back into use; what was typed for the archive goes. */
	reactivateVehicle: (id: string, version: number) =>
		request<Vehicle>('POST', `${vehiclePath(id)}/reactivate`, { version }),
	/** Who the vehicle is shared with, by name; the owner is not in it. */
	members: (vehicle: string) => request<MemberInfo[]>('GET', `${vehiclePath(vehicle)}/members`),
	/** Accounts the vehicle can be shared with, at most 50 (owner only, while the list is on). */
	memberCandidates: (vehicle: string, search: string) =>
		request<MemberCandidates>(
			'GET',
			`${vehiclePath(vehicle)}/member-candidates?search=${encodeURIComponent(search)}`
		),
	/** They have access at once (step-up). */
	addMember: (vehicle: string, user_id: string, role: MemberRole) =>
		request<MemberInfo>('POST', `${vehiclePath(vehicle)}/members`, { user_id, role }),
	setMemberRole: (vehicle: string, user: string, role: MemberRole) =>
		request<MemberInfo>('PUT', memberPath(vehicle, user), { role }),
	removeMember: (vehicle: string, user: string) =>
		request<void>('DELETE', memberPath(vehicle, user)),
	/** A link that gives access (step-up); it is in this answer only. */
	createVehicleInvitation: (vehicle: string, role: MemberRole) =>
		request<CreatedVehicleInvitation>('POST', `${vehiclePath(vehicle)}/invitations`, { role }),
	/** The open links of the vehicle, newest first (owner only). */
	vehicleInvitations: (vehicle: string) =>
		request<VehicleInvitationInfo[]>('GET', `${vehiclePath(vehicle)}/invitations`),
	revokeVehicleInvitation: (vehicle: string, id: string) =>
		request<void>('DELETE', `${vehiclePath(vehicle)}/invitations/${encodeURIComponent(id)}`),
	/** Gives up one's own access. */
	leaveVehicle: (vehicle: string) => request<void>('POST', `${vehiclePath(vehicle)}/leave`),
	/** Makes a member the owner (step-up); the old owner stays as a member. */
	transferVehicle: (vehicle: string, user_id: string) =>
		request<Vehicle>('POST', `${vehiclePath(vehicle)}/transfer`, { user_id }),
	addPlate: (vehicle: string, body: CreatePlate) =>
		request<Plate>('POST', `${vehiclePath(vehicle)}/plates`, body),
	updatePlate: (vehicle: string, id: string, body: UpdatePlate) =>
		request<Plate>('PUT', `${vehiclePath(vehicle)}/plates/${encodeURIComponent(id)}`, body),
	deletePlate: (vehicle: string, id: string) =>
		request<void>('DELETE', `${vehiclePath(vehicle)}/plates/${encodeURIComponent(id)}`),
	/** The dashboard's numbers. `today`: the user's local date, which the server cannot know. */
	vehicleSummary: (id: string, today: string, tiles?: readonly TileId[]) =>
		request<VehicleSummary>(
			'GET',
			`${vehiclePath(id)}/summary?today=${today}${tiles && tiles.length > 0 ? `&tiles=${tiles.join(',')}` : ''}`,
			undefined,
			undefined,
			START_TIMEOUT_MS
		),
	/** With an ID made by the app, sending it again never creates a second stop. */
	createFuelStop: (vehicle: string, body: CreateFuelStop) =>
		request<FuelStop>(
			'POST',
			`${vehiclePath(vehicle)}/fuel-stops`,
			body,
			undefined,
			PUMP_TIMEOUT_MS
		),
	fuelStop: (vehicle: string, id: string) =>
		request<FuelStop>('GET', stopPath(vehicle, id), undefined, undefined, PUMP_TIMEOUT_MS),
	/** Refused with version_conflict (and the stop as it is now) unless `version` is the current one. */
	updateFuelStop: (vehicle: string, id: string, body: UpdateFuelStop) =>
		request<FuelStop>('PUT', stopPath(vehicle, id), body, undefined, PUMP_TIMEOUT_MS),
	/**
	 * `ask`: refused with consumption_gap (and the stop to mark) when the consumption would look too low without it.
	 * `just_delete`: whatever it does to the consumption. A `NextStop`: marks that stop along with the deletion.
	 */
	deleteFuelStop: (vehicle: string, id: string, onGap: 'ask' | 'just_delete' | NextStop) => {
		const query =
			onGap === 'just_delete'
				? ''
				: onGap === 'ask'
					? '?on_gap=ask'
					: `?on_gap=mark&next_stop=${encodeURIComponent(onGap.id)}&next_version=${onGap.version}`;
		return request<void>(
			'DELETE',
			`${stopPath(vehicle, id)}${query}`,
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		);
	},
	/** Undoes a delete, and takes back the mark it set. Refused with odometer_out_of_order when it no longer fits between the other stops. */
	restoreFuelStop: (vehicle: string, id: string) =>
		request<FuelStop>(
			'POST',
			`${stopPath(vehicle, id)}/restore`,
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		),
	/**
	 * One page of a vehicle's stops, newest first; `before`: the `next_cursor` of the page above, with the same
	 * filter. `limit`: up to `BATCH_MAX`, 50 unless given.
	 */
	fuelStops: (
		vehicle: string,
		before: string | null = null,
		filter: StopFilter = {},
		limit?: number
	) => {
		const query = filterQuery(filter);
		if (before !== null) query.set('before', before);
		if (limit !== undefined) query.set('limit', String(limit));
		return request<FuelStopPage>(
			'GET',
			withQuery(`${vehiclePath(vehicle)}/fuel-stops`, query),
			undefined,
			undefined,
			pageTimeout(limit)
		);
	},
	/**
	 * Deletes up to `BATCH_MAX` stops; one result per stop. `onGap` as for one stop, for the consumption without all of
	 * them together: a list of stops marks these along with the deletion.
	 */
	deleteFuelStops: (
		vehicle: string,
		stops: StopVersion[],
		onGap: 'ask' | 'just_delete' | NextStop[]
	) =>
		batch(vehicle, {
			action: 'delete',
			stops,
			...(onGap === 'just_delete'
				? {}
				: onGap === 'ask'
					? { on_gap: 'ask' }
					: { on_gap: 'mark', next_stops: onGap.map(({ id, version }) => ({ id, version })) })
		}),
	/**
	 * The stops to mark when all of these are deleted, oldest first, for more than `BATCH_MAX` stops (up to 5000).
	 * Changes nothing.
	 */
	gapsWithout: async (vehicle: string, stops: StopVersion[]): Promise<NextStop[]> =>
		(
			await request<Schemas['GapAnswer']>(
				'POST',
				`${vehiclePath(vehicle)}/fuel-stops/gaps`,
				{ stops },
				undefined,
				BATCH_TIMEOUT_MS
			)
		).next_stops,
	/** Undoes `deleteFuelStops`: `stops` with the versions its results hold. */
	restoreFuelStops: (vehicle: string, stops: StopVersion[]) =>
		batch(vehicle, { action: 'restore', stops }),
	/** Replaces the station of up to `BATCH_MAX` stops and leaves everything else. */
	setFuelStopStation: (vehicle: string, stops: StopVersion[], station: StationChoice) =>
		batch(vehicle, {
			action: 'set_station',
			stops,
			station_name: station.name,
			...(station.pin ? { station_lat: station.pin.lat, station_lon: station.pin.lon } : {}),
			...(station.osmId ? { station_osm_id: station.osmId } : {})
		}),
	/** The stations the vehicle's stops name, the most visited first; `query`: a part of the name. */
	stations: (vehicle: string, query: string, limit: number) =>
		request<Station[]>(
			'GET',
			`${vehiclePath(vehicle)}/stations?limit=${limit}${query.trim() === '' ? '' : `&q=${encodeURIComponent(query.trim())}`}`,
			undefined,
			undefined,
			START_TIMEOUT_MS
		),
	/** What the map can show: its picture and the station data. */
	mapInfo: () => request<MapInfo>('GET', '/api/v1/map', undefined, undefined, START_TIMEOUT_MS),
	/**
	 * The stations of OpenStreetMap in an area of at most 6 degrees each way, with the vehicle's own names. `motorway` only when
	 * `/map` says that the data has it: a server before 0.19.0 refuses it.
	 */
	mapStations: (vehicle: string, area: MapArea, cancel?: AbortSignal, motorway?: Motorway) =>
		request<AreaStations>(
			'GET',
			`${vehiclePath(vehicle)}/map-stations?${new URLSearchParams({ ...area, ...(motorway && { motorway }) })}`,
			undefined,
			undefined,
			undefined,
			cancel
		),
	/** Places and stations by name; `near`: the nearest stations come first. */
	searchMap: (
		vehicle: string,
		text: string,
		near: { lat: string; lon: string } | null,
		cancel?: AbortSignal,
		motorway?: Motorway
	) =>
		request<FoundOnMap>(
			'GET',
			`${vehiclePath(vehicle)}/map-stations/search?${new URLSearchParams({ q: text, ...near, ...(motorway && { motorway }) })}`,
			undefined,
			undefined,
			undefined,
			cancel
		),
	/** The countries whose maps can be fetched, and the folder they lie in (admins). */
	mapAdministration: () => request<MapAdministration>('GET', '/api/v1/admin/map'),
	startMapDownload: (code: string) =>
		request<MapAdministration>('POST', `${countryPath(code)}/download`),
	cancelMapDownload: (code: string) =>
		request<MapAdministration>('DELETE', `${countryPath(code)}/download`),
	removeMap: (code: string) => request<MapAdministration>('DELETE', countryPath(code)),
	/** The automatic rate a stop of this date would get, or why there is none. May take some seconds for an old date. */
	exchangeRate: (from: string, to: string, date: string) =>
		request<ExchangeRate>(
			'GET',
			`/api/v1/exchange-rates?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}&date=${encodeURIComponent(date)}`,
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		),
	/** One page of fuel stops and costs, newest first; `before` and `filter` as in `fuelStops`. */
	history: (
		vehicle: string,
		kind: HistoryKind,
		before: string | null = null,
		filter: StopFilter = {},
		limit?: number
	) => {
		const query = filterQuery(filter);
		query.set('kind', kind);
		if (before !== null) query.set('before', before);
		if (limit !== undefined) query.set('limit', String(limit));
		return request<HistoryPage>(
			'GET',
			withQuery(`${vehiclePath(vehicle)}/history`, query),
			undefined,
			undefined,
			pageTimeout(limit)
		);
	},
	/** Count and totals of every month with such entries. */
	historyMonths: (vehicle: string, kind: HistoryKind, filter: StopFilter = {}) => {
		const query = filterQuery(filter);
		query.set('kind', kind);
		return request<HistoryMonth[]>(
			'GET',
			withQuery(`${vehiclePath(vehicle)}/history/months`, query),
			undefined,
			undefined,
			START_TIMEOUT_MS
		);
	},
	/** With an ID made by the app, sending it again never creates a second cost. */
	createCost: (vehicle: string, body: CreateCost) =>
		request<Cost>('POST', `${vehiclePath(vehicle)}/costs`, body, undefined, PUMP_TIMEOUT_MS),
	cost: (vehicle: string, id: string) =>
		request<Cost>('GET', costPath(vehicle, id), undefined, undefined, PUMP_TIMEOUT_MS),
	/** Refused with version_conflict (and the cost as it is now) unless `version` is the current one. */
	updateCost: (vehicle: string, id: string, body: UpdateCost) =>
		request<Cost>('PUT', costPath(vehicle, id), body, undefined, PUMP_TIMEOUT_MS),
	deleteCost: (vehicle: string, id: string) =>
		request<void>('DELETE', costPath(vehicle, id), undefined, undefined, PUMP_TIMEOUT_MS),
	restoreCost: (vehicle: string, id: string) =>
		request<Cost>(
			'POST',
			`${costPath(vehicle, id)}/restore`,
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		),
	/** Deletes or restores up to `BATCH_MAX` costs, as for stops. */
	deleteCosts: (vehicle: string, costs: StopVersion[]) =>
		costBatch(vehicle, { action: 'delete', costs }),
	restoreCosts: (vehicle: string, costs: StopVersion[]) =>
		costBatch(vehicle, { action: 'restore', costs }),
	/** Parts, tyres and whatever has a warranty, newest first. */
	parts: (vehicle: string, before: string | null = null, limit?: number) => {
		const query = new URLSearchParams({ kind: 'parts' });
		if (before !== null) query.set('before', before);
		if (limit !== undefined) query.set('limit', String(limit));
		return request<HistoryPage>(
			'GET',
			withQuery(`${vehiclePath(vehicle)}/history`, query),
			undefined,
			undefined,
			pageTimeout(limit)
		);
	},
	/** All plans the person may know of, ended ones too, by the day they come due; and the odometer with its estimate. */
	plans: (vehicle: string) =>
		request<Plans>('GET', `${vehiclePath(vehicle)}/plans`, undefined, undefined, PUMP_TIMEOUT_MS),
	plan: (vehicle: string, id: string) =>
		request<Plan>('GET', planPath(vehicle, id), undefined, undefined, PUMP_TIMEOUT_MS),
	/** With an ID made by the app, sending it again never creates a second plan. */
	createPlan: (vehicle: string, body: CreatePlan) =>
		request<Plan>('POST', `${vehiclePath(vehicle)}/plans`, body, undefined, PUMP_TIMEOUT_MS),
	/** Refused with version_conflict (and the plan as it is now) unless `version` is the current one. */
	updatePlan: (vehicle: string, id: string, body: UpdatePlan) =>
		request<Plan>('PUT', planPath(vehicle, id), body, undefined, PUMP_TIMEOUT_MS),
	deletePlan: (vehicle: string, id: string) =>
		request<void>('DELETE', planPath(vehicle, id), undefined, undefined, PUMP_TIMEOUT_MS),
	restorePlan: (vehicle: string, id: string) =>
		request<Plan>(
			'POST',
			`${planPath(vehicle, id)}/restore`,
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		),
	/** "Remind me later", for oneself: no reminder before that day. `null` ends it. */
	snoozePlan: (vehicle: string, id: string, until: string | null) =>
		request<Plan>(
			until === null ? 'DELETE' : 'PUT',
			`${planPath(vehicle, id)}/snooze`,
			until === null ? undefined : { until },
			undefined,
			PUMP_TIMEOUT_MS
		),
	/** One's own reminders for this vehicle. */
	setReminders: (vehicle: string, enabled: boolean) =>
		request<Schemas['VehicleReminders']>('PUT', `${vehiclePath(vehicle)}/reminders`, { enabled }),
	inbox: () => request<Inbox>('GET', '/api/v1/inbox', undefined, undefined, PUMP_TIMEOUT_MS),
	/** The number on the bell. */
	inboxCount: () =>
		request<Schemas['InboxCount']>(
			'GET',
			'/api/v1/inbox/count',
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		),
	/** Marks 1 to 200 entries as read, each as it was shown: one that says something new since stays unread. The answer is what is left. */
	inboxSeen: (entries: StopVersion[]) =>
		request<Schemas['InboxCount']>(
			'POST',
			'/api/v1/inbox/seen',
			{ entries },
			undefined,
			undefined,
			undefined,
			true
		),
	/** The history behind a number of the overview. `today`: the user's date. */
	stat: <N extends StatName>(vehicle: string, name: N, today: string, period: PeriodChoice) =>
		request<StatAnswers[N]>(
			'GET',
			`${vehiclePath(vehicle)}/stats/${name}?today=${today}&${typeof period === 'number' ? 'year' : 'period'}=${period}`,
			undefined,
			undefined,
			START_TIMEOUT_MS
		),
	/** Everything paid per year and month, fuel apart from the rest. */
	costYears: (vehicle: string) =>
		request<CostYears>(
			'GET',
			`${vehiclePath(vehicle)}/costs/years`,
			undefined,
			undefined,
			START_TIMEOUT_MS
		),
	/**
	 * Checks or stores fuel stops from a spreadsheet. Storing is all or nothing: refused with import_refused and what is wrong. With the ID
	 * of a stored import it answers with that one and stores nothing again.
	 */
	importStops: (body: ImportRequest) =>
		request<ImportAnswer>('POST', '/api/v1/imports', body, undefined, IMPORT_TIMEOUT_MS),
	/** The own imports, and those of others into the own vehicles, newest first. */
	imports: () => request<StoredImport[]>('GET', '/api/v1/imports'),
	storedImport: (id: string) =>
		request<StoredImport>('GET', `/api/v1/imports/${encodeURIComponent(id)}`),
	/** Deletes what is left of an import, and a vehicle it created when nothing else is on it. */
	undoImport: (id: string) =>
		request<StoredImport>(
			'POST',
			`/api/v1/imports/${encodeURIComponent(id)}/undo`,
			undefined,
			undefined,
			IMPORT_TIMEOUT_MS
		),
	changePassword: (body: ChangePassword) => request<void>('POST', '/api/v1/me/password', body),
	reauthenticate: (password: string) =>
		request<void>('POST', '/api/v1/me/reauthenticate', { password }),
	totpStatus: () => request<TotpStatus>('GET', '/api/v1/me/totp'),
	totpSetup: () => request<TotpSetup>('POST', '/api/v1/me/totp/setup'),
	totpConfirm: (code: string) =>
		request<RecoveryCodes>('POST', '/api/v1/me/totp/confirm', { code }),
	totpDisable: (body: DisableTotp) => request<void>('POST', '/api/v1/me/totp/disable', body),
	totpRenewRecoveryCodes: (code: string) =>
		request<RecoveryCodes>('POST', '/api/v1/me/totp/recovery-codes', { code }),
	instanceSettings: () => request<InstanceSettings>('GET', '/api/v1/admin/instance'),
	updateInstanceSettings: (body: UpdateInstanceSettings) =>
		request<InstanceSettings>('PUT', '/api/v1/admin/instance', body),
	completeSetup: () => request<InstanceSettings>('POST', '/api/v1/admin/setup/complete'),
	/** Starts a sign-in through the identity provider: go to `authorization_url` next. */
	oidcStart: () => request<AuthorizationRedirect>('POST', '/api/v1/auth/oidc/start'),
	oidcStatus: () => request<SingleSignOn>('GET', '/api/v1/me/oidc'),
	/** Starts linking the provider to this account (step-up): go to `authorization_url` next. */
	oidcLink: (returnTo: LinkReturn) =>
		request<AuthorizationRedirect>('POST', '/api/v1/me/oidc/link', { return_to: returnTo }),
	/** Step-up through the provider instead of the password: go to `authorization_url` next. */
	oidcReauthenticate: (returnTo: LinkReturn) =>
		request<AuthorizationRedirect>('POST', '/api/v1/me/oidc/reauthenticate', {
			return_to: returnTo
		}),
	oidcUnlink: (id: string) => request<void>('DELETE', `/api/v1/me/oidc/${encodeURIComponent(id)}`),
	/** `confirm`: switch to break_glass although users without single sign-on are locked out. */
	setPasswordLogin: (mode: PasswordLoginMode, confirm = false) =>
		request<InstanceSettings>('PUT', '/api/v1/admin/instance/password-login', {
			password_login: mode,
			confirm
		}),
	setInviteNewUsers: (value: InviteNewUsers) =>
		request<InstanceSettings>('PUT', '/api/v1/admin/instance/invite-new-users', {
			invite_new_users: value
		}),
	/** A new invitation (step-up); its link is in this answer only. */
	createInvitation: (note: string) =>
		request<CreatedInvitation>('POST', '/api/v1/invitations', { note: note.trim() || null }),
	/** Open invitations: an admin sees all, everyone else their own. */
	invitations: () => request<InvitationInfo[]>('GET', '/api/v1/invitations'),
	revokeInvitation: (id: string) =>
		request<void>('DELETE', `/api/v1/invitations/${encodeURIComponent(id)}`),
	/** Public: whether an invitation link works, and who sent it. */
	checkInvitation: (token: string) =>
		request<InvitationPreview>('POST', '/api/v1/invitations/check', { token }),
	/** Accepts a link to a vehicle with the signed-in account. */
	joinVehicle: (token: string) =>
		request<JoinedVehicle>('POST', '/api/v1/invitations/join', { token }),
	/** Public: creates the account with a password and signs it in. */
	acceptInvitation: (body: AcceptInvitation) =>
		request<Me>('POST', '/api/v1/invitations/accept', body),
	/** Public: starts the sign-up through the provider: go to `authorization_url` next. */
	acceptInvitationWithProvider: (body: AcceptWithProvider) =>
		request<AuthorizationRedirect>('POST', '/api/v1/invitations/accept/oidc', body),
	users: (after: string | null = null) =>
		request<UserPage>(
			'GET',
			after === null
				? '/api/v1/admin/users'
				: `/api/v1/admin/users?after=${encodeURIComponent(after)}`
		),
	setUserDisabled: (id: string, disabled: boolean) =>
		request<void>('PUT', `/api/v1/admin/users/${encodeURIComponent(id)}/disabled`, { disabled }),
	setUserAdmin: (id: string, isAdmin: boolean) =>
		request<void>('PUT', `/api/v1/admin/users/${encodeURIComponent(id)}/admin`, {
			is_admin: isAdmin
		}),
	/** A one-time password the user must change at the next sign-in; shown only now. */
	resetUserPassword: (id: string) =>
		request<OneTimePassword>(
			'POST',
			`/api/v1/admin/users/${encodeURIComponent(id)}/password-reset`
		),
	resetUserTotp: (id: string) =>
		request<void>('DELETE', `/api/v1/admin/users/${encodeURIComponent(id)}/totp`)
};
