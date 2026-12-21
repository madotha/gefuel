/**
 * A tiny OpenID Connect provider for the browser tests, and nothing else: never part of an
 * install. `./dev e2e` runs it inside the Playwright container (reachable as `oidc` on the
 * install's network, by the app and by the browser alike) with Node's own type stripping:
 *
 *   node tests/oidc-provider.ts
 *
 * Settings (environment): OIDC_TEST_ISSUER (e.g. http://oidc:9090), OIDC_TEST_CLIENT_ID,
 * OIDC_TEST_CLIENT_SECRET, OIDC_TEST_REDIRECT_URI. It does what a real provider does on
 * the code flow and checks what the app must send: discovery, keys (RS256, a fresh key
 * at every start), a sign-in page where the tester types a subject, the code with PKCE
 * (S256) and the client secret (HTTP Basic) at the token endpoint, and an ID token with
 * issuer, audience, expiry, the nonce of the request and `auth_time` (the moment the
 * tester continued on the sign-in page; so `prompt=login` is always honoured).
 */
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';

function setting(name: string): string {
	const value = process.env[name];
	if (!value) throw new Error(`${name} is not set`);
	return value;
}

const issuer = setting('OIDC_TEST_ISSUER');
const clientId = setting('OIDC_TEST_CLIENT_ID');
const clientSecret = setting('OIDC_TEST_CLIENT_SECRET');
const redirectUri = setting('OIDC_TEST_REDIRECT_URI');
const port = Number(new URL(issuer).port || 80);

const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const kid = randomBytes(8).toString('hex');
const jwk = { ...publicKey.export({ format: 'jwk' }), kid, alg: 'RS256', use: 'sig' };

interface Grant {
	subject: string;
	nonce: string;
	challenge: string;
	/** When the tester signed in (seconds): every sign-in here is a new one. */
	authTime: number;
}
/** Codes handed out and not used yet (each works once, for a minute). */
const grants = new Map<string, Grant>();

const base64url = (data: Buffer | string) => Buffer.from(data).toString('base64url');

function idToken(grant: Grant): string {
	const now = Math.floor(Date.now() / 1000);
	const header = base64url(JSON.stringify({ alg: 'RS256', typ: 'JWT', kid }));
	const claims = base64url(
		JSON.stringify({
			iss: issuer,
			sub: grant.subject,
			aud: clientId,
			iat: now,
			exp: now + 300,
			nonce: grant.nonce,
			auth_time: grant.authTime,
			preferred_username: grant.subject,
			// A full name, as real providers send it.
			name: `${grant.subject} Example`
		})
	);
	const signature = sign('sha256', Buffer.from(`${header}.${claims}`), privateKey);
	return `${header}.${claims}.${base64url(signature)}`;
}

function send(response: ServerResponse, status: number, body: unknown, type = 'application/json') {
	response.writeHead(status, { 'content-type': type, 'cache-control': 'no-store' });
	response.end(typeof body === 'string' ? body : JSON.stringify(body));
}

const escape = (text: string) =>
	text.replace(
		/[&<>"']/g,
		(c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c] ?? c
	);

/** The sign-in page: the tester types who they are. */
function signInPage(query: URLSearchParams): string {
	const hidden = ['state', 'nonce', 'code_challenge']
		.map((name) => `<input type="hidden" name="${name}" value="${escape(query.get(name) ?? '')}">`)
		.join('');
	return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Test provider</title></head>
<body><main><h1>Test provider</h1>
<form method="get" action="/approve">${hidden}
<p><label for="subject">Subject</label><br><input id="subject" name="subject" required></p>
<p><button type="submit">Continue</button></p>
</form></main></body></html>`;
}

async function body(request: IncomingMessage): Promise<URLSearchParams> {
	const chunks: Buffer[] = [];
	for await (const chunk of request) chunks.push(chunk as Buffer);
	return new URLSearchParams(Buffer.concat(chunks).toString('utf8'));
}

const server = createServer((request, response) => {
	const url = new URL(request.url ?? '/', issuer);
	const query = url.searchParams;
	void (async () => {
		if (request.method === 'GET' && url.pathname === '/.well-known/openid-configuration') {
			return send(response, 200, {
				issuer,
				authorization_endpoint: `${issuer}/authorize`,
				token_endpoint: `${issuer}/token`,
				jwks_uri: `${issuer}/jwks`,
				response_types_supported: ['code'],
				subject_types_supported: ['public'],
				id_token_signing_alg_values_supported: ['RS256'],
				token_endpoint_auth_methods_supported: ['client_secret_basic'],
				code_challenge_methods_supported: ['S256'],
				scopes_supported: ['openid', 'profile', 'email']
			});
		}
		if (request.method === 'GET' && url.pathname === '/jwks') {
			return send(response, 200, { keys: [jwk] });
		}
		if (request.method === 'GET' && url.pathname === '/authorize') {
			const valid =
				query.get('response_type') === 'code' &&
				query.get('client_id') === clientId &&
				query.get('redirect_uri') === redirectUri &&
				query.get('code_challenge_method') === 'S256' &&
				(query.get('scope') ?? '').split(' ').includes('openid') &&
				query.get('state') &&
				query.get('nonce') &&
				query.get('code_challenge');
			if (!valid) return send(response, 400, 'invalid authorization request', 'text/plain');
			return send(response, 200, signInPage(query), 'text/html; charset=utf-8');
		}
		if (request.method === 'GET' && url.pathname === '/approve') {
			const code = randomBytes(24).toString('base64url');
			grants.set(code, {
				subject: query.get('subject') ?? '',
				nonce: query.get('nonce') ?? '',
				challenge: query.get('code_challenge') ?? '',
				authTime: Math.floor(Date.now() / 1000)
			});
			setTimeout(() => grants.delete(code), 60_000).unref();
			const back = new URL(redirectUri);
			back.searchParams.set('code', code);
			back.searchParams.set('state', query.get('state') ?? '');
			back.searchParams.set('iss', issuer);
			response.writeHead(303, { location: back.toString(), 'cache-control': 'no-store' });
			return response.end();
		}
		if (request.method === 'POST' && url.pathname === '/token') {
			const expected = `Basic ${Buffer.from(
				`${encodeURIComponent(clientId)}:${encodeURIComponent(clientSecret)}`
			).toString('base64')}`;
			if (request.headers.authorization !== expected) {
				return send(response, 401, { error: 'invalid_client' });
			}
			const form = await body(request);
			const grant = grants.get(form.get('code') ?? '');
			grants.delete(form.get('code') ?? '');
			const verifier = form.get('code_verifier') ?? '';
			const challenge = createHash('sha256').update(verifier).digest('base64url');
			if (
				!grant ||
				form.get('grant_type') !== 'authorization_code' ||
				form.get('redirect_uri') !== redirectUri ||
				challenge !== grant.challenge
			) {
				return send(response, 400, { error: 'invalid_grant' });
			}
			return send(response, 200, {
				access_token: randomBytes(24).toString('base64url'),
				token_type: 'Bearer',
				expires_in: 300,
				id_token: idToken(grant)
			});
		}
		// The browser asks every origin for an icon; no error in the console for it.
		if (url.pathname === '/favicon.ico') {
			response.writeHead(204);
			return response.end();
		}
		return send(response, 404, 'not found', 'text/plain');
	})().catch((error: unknown) => {
		console.error(error);
		send(response, 500, 'error', 'text/plain');
	});
});

server.listen(port, '0.0.0.0', () => console.log(`test provider on ${issuer}`));
