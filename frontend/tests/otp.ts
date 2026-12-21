import { createHmac } from 'node:crypto';

/**
 * TOTP codes as an authenticator app computes them (RFC 6238: HMAC-SHA-1, 6 digits, 30 s), so
 * the browser tests can sign in like a person with a phone.
 */

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';

/** RFC 4648 base 32 without padding, as the app shows the key. */
export function base32Decode(text: string): Buffer {
	let bits = 0;
	let value = 0;
	const bytes: number[] = [];
	for (const char of text.replace(/[\s=]/g, '').toUpperCase()) {
		const index = ALPHABET.indexOf(char);
		if (index < 0) throw new Error(`not base 32: ${char}`);
		value = (value << 5) | index;
		bits += 5;
		if (bits >= 8) {
			bytes.push((value >>> (bits - 8)) & 0xff);
			bits -= 8;
		}
	}
	return Buffer.from(bytes);
}

/** The current time step. */
export function nowStep(): number {
	return Math.floor(Date.now() / 1000 / 30);
}

/** The code of one time step. */
export function codeAt(secret: Buffer, step: number): string {
	const counter = Buffer.alloc(8);
	counter.writeBigUInt64BE(BigInt(step));
	const mac = createHmac('sha1', secret).update(counter).digest();
	const offset = mac[mac.length - 1] & 0x0f;
	const value = mac.readUInt32BE(offset) & 0x7fffffff;
	return String(value % 1_000_000).padStart(6, '0');
}

/** The secret from an otpauth:// URI. */
export function secretOf(uri: string): Buffer {
	const secret = new URL(uri).searchParams.get('secret');
	if (!secret) throw new Error(`no secret in ${uri}`);
	return base32Decode(secret);
}
