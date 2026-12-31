// The API side of `./dev restore-check`, run by Node.js next to the app:
//   restore-api.mjs setup      fills an empty instance with made-up data that needs SECRET_KEY: second factor, push device
//   restore-api.mjs verify     the restored instance with the same SECRET_KEY: everything is there, and codes work
//   restore-api.mjs lost-key   the same data with another SECRET_KEY: passwords work, codes do not
//   restore-api.mjs reset      after `gefuel admin reset-totp`: the password is enough
// STATE_FILE keeps the passwords, codes and cookies of the run. INITIAL_ADMIN_PASSWORD: the admin's first password (setup).
import { createECDH, createHash, createHmac, randomBytes, randomUUID } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';

const BASE = 'http://localhost:8080';
const [mode] = process.argv.slice(2);
const file = process.env.STATE_FILE ?? '/state/restore.json';
const state = mode === 'setup' ? { cookies: {} } : JSON.parse(readFileSync(file, 'utf8'));

let failed = false;
function check(label, right, found = '') {
	if (right) console.log(`  ok   ${label}`);
	else {
		failed = true;
		console.error(`  FAIL ${label}${found === '' ? '' : `: ${found}`}`);
	}
	return right;
}

/** One request with the cookie of `who`, which follows the answer. */
async function call(who, method, path, body) {
	const headers = { origin: BASE };
	if (state.cookies[who]) headers.cookie = state.cookies[who];
	if (body !== undefined) headers['content-type'] = 'application/json';
	const answer = await fetch(`${BASE}/api/v1${path}`, {
		method,
		headers,
		body: body === undefined ? undefined : JSON.stringify(body),
		signal: AbortSignal.timeout(30_000)
	});
	for (const cookie of answer.headers.getSetCookie()) state.cookies[who] = cookie.split(';')[0];
	const text = await answer.text();
	return { status: answer.status, json: text.startsWith('{') || text.startsWith('[') ? JSON.parse(text) : null };
}

async function expect(label, status, ...request) {
	const answer = await call(...request);
	const code = answer.json?.code ?? '';
	check(label, answer.status === status, `expected ${status}, got ${answer.status} ${code}`);
	return answer.json;
}

/** What the rest needs: without it there is nothing to go on with. */
async function need(...args) {
	const answer = await expect(...args);
	if (failed) process.exit(1);
	return answer;
}

// The codes of an authenticator app (RFC 6238). A code works once: the next one is of a later step.
function codeAt(secret, step) {
	const bits = [...secret].map((c) => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(c).toString(2).padStart(5, '0')).join('');
	const key = Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)));
	const counter = Buffer.alloc(8);
	counter.writeBigUInt64BE(BigInt(step));
	const mac = createHmac('sha1', key).update(counter).digest();
	const at = mac.at(-1) & 0x0f;
	return String((mac.readUInt32BE(at) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}
async function nextCode() {
	const now = () => Math.floor(Date.now() / 30_000);
	const step = Math.max((state.step ?? 0) + 1, now());
	// The server takes the step after the current one, too.
	while (now() + 1 < step) await new Promise((done) => setTimeout(done, 500));
	state.step = step;
	return codeAt(state.secret, step);
}

/** A PNG of one pixel. */
const PIXEL = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
/** The fingerprint of the photo as it is given out. */
async function photo(who) {
	const answer = await fetch(`${BASE}/api/v1/vehicles/${state.vehicle}/photo`, { headers: { cookie: state.cookies[who] } });
	return answer.status === 200 ? createHash('sha256').update(Buffer.from(await answer.arrayBuffer())).digest('hex') : `status ${answer.status}`;
}

const signIn = (who, status, label) =>
	expect(label, status, who, 'POST', '/auth/login', { username: state[who].name, password: state[who].password });
const password = () => randomBytes(18).toString('base64url');

if (mode === 'setup') {
	const first = process.env.INITIAL_ADMIN_PASSWORD;
	state.admin = { name: 'admin', password: password() };
	state.user = { name: 'restore-user', password: password() };
	await need('admin signs in with the first password', 200, 'admin', 'POST', '/auth/login', { username: 'admin', password: first });
	await need('admin sets a new password', 204, 'admin', 'POST', '/me/password', {
		current_password: first,
		new_password: state.admin.password
	});
	await need('instance settings saved', 200, 'admin', 'PUT', '/admin/instance', {
		instance_name: 'Restore check',
		default_language: 'de',
		default_currency: 'CHF',
		share_from_list: true
	});
	await need('setup completed', 200, 'admin', 'POST', '/admin/setup/complete');
	const invitation = await need('invitation created', 201, 'admin', 'POST', '/invitations', { note: 'restore' });
	await need('second user accepts it', 200, 'user', 'POST', '/invitations/accept', {
		token: invitation.link.split('#')[1],
		username: state.user.name,
		display_name: 'Restore User',
		password: state.user.password
	});
	const setup = await need('second factor set up', 200, 'user', 'POST', '/me/totp/setup');
	state.secret = setup.secret;
	const codes = await need('second factor confirmed', 200, 'user', 'POST', '/me/totp/confirm', { code: await nextCode() });
	state.recovery = codes.recovery_codes[0];

	const vehicle = await need('vehicle created', 201, 'user', 'POST', '/vehicles', { name: 'Restore Vehicle', fuel_type: 'petrol', currency: 'CHF' });
	state.vehicle = vehicle.id;
	const stops = `/vehicles/${vehicle.id}/fuel-stops`;
	for (const [day, odometer_km] of [['01', '10000'], ['10', '10500']])
		await need(`fuel stop of March ${day} logged`, 201, 'user', 'POST', stops, {
			occurred_at: `2026-03-${day}T08:00:00+01:00`,
			odometer_km,
			volume_l: '40',
			price_entry: 'total',
			pump_total: '80'
		});
	await need('cost logged', 201, 'user', 'POST', `/vehicles/${vehicle.id}/costs`, {
		occurred_at: '2026-03-11T18:00:00+01:00',
		category: 'service',
		amount: '120',
		note: 'Ölwechsel, "Zündkerzen"\nund Filter'
	});
	// Releases before 0.23.0 have no photos.
	if ((await call('user', 'GET', '/me')).json?.photos_enabled) {
		const answer = await fetch(`${BASE}/api/v1/vehicles/${vehicle.id}/photo`, {
			method: 'PUT',
			headers: { origin: BASE, cookie: state.cookies.user, 'content-type': 'image/png' },
			body: Buffer.from(PIXEL, 'base64')
		});
		check('photo added', answer.status === 200, `got ${answer.status}`);
		state.photo = await photo('user');
	}
	const admin = await need("the admin's own account", 200, 'admin', 'GET', '/me');
	await need('vehicle shared with the admin', 201, 'user', 'POST', `/vehicles/${vehicle.id}/members`, { user_id: admin.id, role: 'member' });

	const keys = createECDH('prime256v1');
	keys.generateKeys();
	await need('push device added', 201, 'user', 'POST', '/me/push/devices', {
		endpoint: `https://updates.push.services.mozilla.com/wpush/v2/${randomUUID()}`,
		keys: { p256dh: keys.getPublicKey().toString('base64url'), auth: randomBytes(16).toString('base64url') },
		language: 'de'
	});
	const push = await need('push settings read', 200, 'user', 'GET', '/me/push');
	state.push = { key: push.public_key, device: push.devices[0].id };
} else if (mode === 'verify') {
	await expect('health answers', 200, 'nobody', 'GET', '/health');
	await expect('the session from before the dump is still valid', 200, 'user', 'GET', '/me');
	delete state.cookies.admin;
	await signIn('admin', 200, 'admin signs in with the password');
	delete state.cookies.user;
	const step = await signIn('user', 202, 'the user signs in with the password');
	check('and is asked for the code', step?.second_factor === 'totp');
	await expect('a code of the authenticator works', 200, 'user', 'POST', '/auth/totp', { code: await nextCode() });

	const history = await expect('the history can be read', 200, 'user', 'GET', `/vehicles/${state.vehicle}/history`);
	check(
		'fuel stops and costs add up',
		history?.sums?.total === '280.00' || JSON.stringify(history).includes('"total":"280.00"'),
		JSON.stringify(history).slice(0, 200)
	);
	const cost = JSON.stringify(history).includes('Ölwechsel, \\"Zündkerzen\\"\\nund Filter');
	check('a note with umlauts, quotes and lines is unharmed', cost);
	if (state.photo) check('the photo is the same, byte for byte', (await photo('user')) === state.photo);
	const shared = await expect('the vehicle is still shared with the admin', 200, 'admin', 'GET', `/vehicles/${state.vehicle}`);
	check('with the same role', shared?.role === 'member', shared?.role);

	const push = await expect('push settings read', 200, 'user', 'GET', '/me/push');
	check('the push device is there', push?.devices?.some(({ id }) => id === state.push.device));
	check('push messages have the same key', push?.public_key === state.push.key);
	// There is no network: an address that could be opened is tried and not reached.
	const sent = await expect('a test message is tried', 200, 'user', 'POST', `/me/push/devices/${state.push.device}/test`);
	check('its sealed address can be opened', sent?.result === 'unreachable', sent?.result);
} else if (mode === 'lost-key') {
	await signIn('admin', 200, 'admin signs in with the password');
	const session = state.cookies.user;
	delete state.cookies.user;
	await signIn('user', 202, 'the user signs in with the password');
	await expect('a code is refused', 422, 'user', 'POST', '/auth/totp', { code: await nextCode() });
	await expect('a recovery code is refused', 422, 'user', 'POST', '/auth/totp', { code: state.recovery });
	state.cookies.user = session;
	const history = await expect('the data is there', 200, 'user', 'GET', `/vehicles/${state.vehicle}/history`);
	check('all of it', JSON.stringify(history).includes('"total":"280.00"'));
	const push = await expect('push settings read', 200, 'user', 'GET', '/me/push');
	check('push messages have another key', push?.public_key !== state.push.key);
	const sent = await expect('a test message is tried', 200, 'user', 'POST', `/me/push/devices/${state.push.device}/test`);
	check('the device has to be switched on again', sent?.result === 'gone', sent?.result);
} else if (mode === 'reset') {
	delete state.cookies.user;
	await signIn('user', 200, 'after the reset the password is enough');
} else {
	console.error(`unknown mode: ${mode}`);
	process.exit(2);
}
writeFileSync(file, JSON.stringify(state), { mode: 0o600 });
process.exit(failed ? 1 : 0);
