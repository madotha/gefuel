//! Encryption of single values in the database with `SECRET_KEY` (XChaCha20-Poly1305): a dump without the
//! key does not tell them.

use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};

/// The first byte of a stored value.
const FORMAT_V1: u8 = 1;
const NONCE_BYTES: usize = 24;

/// Format version, nonce, ciphertext and tag. `place` names the row (and what the value is for): it can be
/// decrypted only with the same.
#[must_use]
pub fn seal(key: &[u8; 32], place: &[u8], value: &[u8]) -> Vec<u8> {
    let cipher = XChaCha20Poly1305::new_from_slice(key).expect("32-byte key");
    let mut nonce = [0u8; NONCE_BYTES];
    rand::fill(&mut nonce);
    let sealed = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: value,
                aad: place,
            },
        )
        .expect("encryption with a valid key does not fail");
    let mut stored = vec![FORMAT_V1];
    stored.extend_from_slice(&nonce);
    stored.extend_from_slice(&sealed);
    stored
}

/// `None`: wrong key (`SECRET_KEY` was changed), another row, an unknown format, or damaged data.
#[must_use]
pub fn open(key: &[u8; 32], place: &[u8], stored: &[u8]) -> Option<Vec<u8>> {
    let (&FORMAT_V1, rest) = stored.split_first()? else {
        return None;
    };
    let (nonce, sealed) = rest.split_at_checked(NONCE_BYTES)?;
    let nonce: [u8; NONCE_BYTES] = nonce.try_into().ok()?;
    XChaCha20Poly1305::new_from_slice(key)
        .ok()?
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: sealed,
                aad: place,
            },
        )
        .ok()
}
