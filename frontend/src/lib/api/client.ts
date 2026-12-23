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
export type CreatePlate = Schemas['CreatePlate'];
export type UpdatePlate = Schemas['UpdatePlate'];
export type UpdateProfile = Schemas['UpdateProfile'];
export type FuelStop = Schemas['FuelStopResponse'];
export type CreateFuelStop = Schemas['CreateFuelStop'];
export type UpdateFuelStop = Schemas['UpdateFuelStop'];
export type VehicleSummary = Schemas['SummaryResponse'];
export type Station = Schemas['StationResponse'];
export type OdometerNeighbours = Schemas['OdometerNeighbours'];
/** The stop a deletion with a gap can mark. */
export type NextStop = Schemas['NextStop'];
export type FuelStopPage = Schemas['FuelStopPage'];
export type MonthTotal = Schemas['MonthResponse'];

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
			/** Only for consumption_gap: the stop to mark. */
			nextStop?: NextStop;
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
		...(isObject(problem.next_stop) ? { nextStop: problem.next_stop as NextStop } : {})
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
export async function request<T>(
	method: Method,
	path: `/api/v1/${string}`,
	body?: unknown,
	fetchFn: Fetch = fetch,
	/** Give up after this time and count it as a network failure. */
	timeoutMs?: number
): Promise<T> {
	// Relative paths only: the app never talks to another origin.
	if (!path.startsWith('/api/v1/') || path.includes('//')) {
		throw new Error(`not an API path: ${path}`);
	}
	const headers: Record<string, string> = { accept: 'application/json' };
	if (body !== undefined) headers['content-type'] = 'application/json';
	let response: Response;
	try {
		response = await fetchFn(path, {
			method,
			headers,
			body: body === undefined ? undefined : JSON.stringify(body),
			credentials: 'same-origin',
			cache: 'no-store',
			redirect: 'error',
			signal: timeoutMs === undefined ? undefined : AbortSignal.timeout(timeoutMs)
		});
	} catch {
		throw new ApiError({ kind: 'network' });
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
	throw new ApiError(toFailure(response.status, response.headers, parsed));
}

const vehiclePath = (id: string) => `/api/v1/vehicles/${encodeURIComponent(id)}` as const;
const stopPath = (vehicle: string, id: string) =>
	`${vehiclePath(vehicle)}/fuel-stops/${encodeURIComponent(id)}` as const;
const memberPath = (vehicle: string, user: string) =>
	`${vehiclePath(vehicle)}/members/${encodeURIComponent(user)}` as const;

/** Bad reception at a pump: nobody waits longer for an answer. Sending a stop again is safe. */
const PUMP_TIMEOUT_MS = 20_000;

/** What the app asks for at its start: after this the copies on the device stand in, or an error with "try again". */
const START_TIMEOUT_MS = 10_000;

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
	logout: () => request<void>('POST', '/api/v1/auth/logout'),
	updateProfile: (display_name: string) => request<Me>('PATCH', '/api/v1/me', { display_name }),
	/** The theme of the account: system, light or dark. */
	setColorMode: (color_mode: ThemeMode) => request<Me>('PATCH', '/api/v1/me', { color_mode }),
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
	vehicleSummary: (id: string, today: string) =>
		request<VehicleSummary>('GET', `${vehiclePath(id)}/summary?today=${today}`),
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
	/** One page of a vehicle's stops, newest first; `before`: the `next_cursor` of the page above. */
	fuelStops: (vehicle: string, before: string | null = null) =>
		request<FuelStopPage>(
			'GET',
			before === null
				? `${vehiclePath(vehicle)}/fuel-stops`
				: `${vehiclePath(vehicle)}/fuel-stops?before=${encodeURIComponent(before)}`
		),
	/** The stations the vehicle's stops name, the most visited first; `query`: a part of the name. */
	stations: (vehicle: string, query: string, limit: number) =>
		request<Station[]>(
			'GET',
			`${vehiclePath(vehicle)}/stations?limit=${limit}${query.trim() === '' ? '' : `&q=${encodeURIComponent(query.trim())}`}`
		),
	/** The automatic rate a stop of this date would get, or why there is none. May take some seconds for an old date. */
	exchangeRate: (from: string, to: string, date: string) =>
		request<ExchangeRate>(
			'GET',
			`/api/v1/exchange-rates?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}&date=${encodeURIComponent(date)}`,
			undefined,
			undefined,
			PUMP_TIMEOUT_MS
		),
	/** Count and total of every month with stops, in the vehicle's currency. */
	fuelStopMonths: (vehicle: string) =>
		request<MonthTotal[]>('GET', `${vehiclePath(vehicle)}/fuel-stops/months`),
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
