//! What the standards for push messages ask for: encryption for the browser (RFC 8291, RFC 8188) and the
//! signature that names the sender (VAPID, RFC 8292).

use aes_gcm::{Aes128Gcm, Nonce, aead::Aead, aead::KeyInit};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hkdf::Hkdf;
use p256::{
    PublicKey, SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
    elliptic_curve::sec1::ToSec1Point,
};
use serde_json::json;
use sha2::Sha256;
use time::{Duration, OffsetDateTime};

const VAPID_KEY_INFO: &[u8] = b"gefuel-vapid-v1";
/// A public key as browsers write it: 0x04 and two coordinates.
pub const PUBLIC_KEY_BYTES: usize = 65;
/// The browser's shared secret.
pub const AUTH_BYTES: usize = 16;
/// The push services take at most 4096 bytes, all included.
pub const PLAINTEXT_MAX: usize = 3000;
const RECORD_SIZE: u32 = 4096;
/// Push services take at most 24 hours.
const SIGNATURE_LIFETIME: Duration = Duration::hours(12);

fn public_bytes(key: &PublicKey) -> [u8; PUBLIC_KEY_BYTES] {
    key.to_sec1_point(false)
        .as_bytes()
        .try_into()
        .expect("an uncompressed point has 65 bytes")
}

/// Fills `N` bytes from a key and what they are for.
fn derive<const N: usize>(salt: Option<&[u8]>, key: &[u8], info: &[&[u8]]) -> [u8; N] {
    let mut out = [0_u8; N];
    Hkdf::<Sha256>::new(salt, key)
        .expand(&info.concat(), &mut out)
        .expect("a short output");
    out
}

/// The key of this instance for push services.
pub struct Vapid {
    key: SigningKey,
    /// What the browser is given when it subscribes.
    pub public: [u8; PUBLIC_KEY_BYTES],
}

impl Vapid {
    /// Derived from `SECRET_KEY`: nothing more to keep or back up. Another `SECRET_KEY` ends the
    /// subscriptions, which cannot be decrypted any more anyway.
    #[must_use]
    pub fn derive(secret_key: &[u8; 32]) -> Self {
        // Nearly every 32 bytes are a key; the counter is for the others.
        let secret = (0_u8..=255)
            .find_map(|count| {
                let bytes: [u8; 32] = derive(None, secret_key, &[VAPID_KEY_INFO, &[count]]);
                SecretKey::from_slice(&bytes).ok()
            })
            .expect("one of 256 derived keys is valid");
        Self {
            public: public_bytes(&secret.public_key()),
            key: SigningKey::from(&secret),
        }
    }

    /// The header `Authorization` for a request to `audience`, the origin of a push service. `subject`: whom
    /// it can turn to.
    #[must_use]
    pub fn authorization(&self, audience: &str, subject: &str, now: OffsetDateTime) -> String {
        let encode = |value: &serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let expires = (now + SIGNATURE_LIFETIME).unix_timestamp();
        let claims = format!(
            "{}.{}",
            encode(&json!({ "typ": "JWT", "alg": "ES256" })),
            encode(&json!({ "aud": audience, "exp": expires, "sub": subject })),
        );
        let signature: Signature = self.key.sign(claims.as_bytes());
        format!(
            "vapid t={claims}.{}, k={}",
            URL_SAFE_NO_PAD.encode(signature.to_bytes()),
            URL_SAFE_NO_PAD.encode(self.public),
        )
    }
}

/// The keys a browser made for its subscription.
#[derive(Clone)]
pub struct BrowserKeys {
    public: PublicKey,
    auth: [u8; AUTH_BYTES],
}

impl BrowserKeys {
    /// `None`: not a point on the curve, or a wrong length.
    #[must_use]
    pub fn new(public: &[u8], auth: &[u8]) -> Option<Self> {
        if public.len() != PUBLIC_KEY_BYTES {
            return None;
        }
        Some(Self {
            public: PublicKey::from_sec1_bytes(public).ok()?,
            auth: auth.try_into().ok()?,
        })
    }

    /// The body of the request, `Content-Encoding: aes128gcm`: only the browser can read it. With a new key
    /// and salt for each message.
    #[must_use]
    pub fn encrypt(&self, plaintext: &[u8]) -> Vec<u8> {
        let key = loop {
            let mut bytes = [0_u8; 32];
            rand::fill(&mut bytes);
            if let Ok(key) = SecretKey::from_slice(&bytes) {
                break key;
            }
        };
        let mut salt = [0_u8; 16];
        rand::fill(&mut salt);
        self.encrypt_with(plaintext, &key, salt)
    }

    fn encrypt_with(&self, plaintext: &[u8], key: &SecretKey, salt: [u8; 16]) -> Vec<u8> {
        assert!(plaintext.len() <= PLAINTEXT_MAX, "messages are short");
        let own = public_bytes(&key.public_key());
        let shared = p256::ecdh::diffie_hellman(key.to_nonzero_scalar(), self.public.as_affine());
        let ikm: [u8; 32] = derive(
            Some(&self.auth),
            shared.raw_secret_bytes(),
            &[b"WebPush: info\0", &public_bytes(&self.public), &own],
        );
        let content_key: [u8; 16] = derive(Some(&salt), &ikm, &[b"Content-Encoding: aes128gcm\0"]);
        let nonce: [u8; 12] = derive(Some(&salt), &ikm, &[b"Content-Encoding: nonce\0"]);
        // One record, the last: ends with 2.
        let record = [plaintext, &[2]].concat();
        let sealed = Aes128Gcm::new_from_slice(&content_key)
            .expect("16 bytes")
            .encrypt(&Nonce::from(nonce), record.as_slice())
            .expect("a short message can be encrypted");
        let mut body = salt.to_vec();
        body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
        body.push(65);
        body.extend_from_slice(&own);
        body.extend_from_slice(&sealed);
        body
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::{VerifyingKey, signature::Verifier};

    use super::*;

    fn decode(text: &str) -> Vec<u8> {
        URL_SAFE_NO_PAD.decode(text).unwrap()
    }

    /// RFC 8291, section 5 and appendix A.
    #[test]
    fn the_example_of_the_standard() {
        let browser = BrowserKeys::new(
            &decode(
                "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            ),
            &decode("BTBZMqHH6r4Tts7J_aSIgg"),
        )
        .unwrap();
        let key = SecretKey::from_slice(&decode("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw"));
        let body = browser.encrypt_with(
            b"When I grow up, I want to be a watermelon",
            &key.unwrap(),
            decode("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap(),
        );
        assert_eq!(
            URL_SAFE_NO_PAD.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6Tlz\
             AC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn wrong_keys_of_a_browser_are_refused() {
        let vapid = Vapid::derive(&[7; 32]);
        assert!(BrowserKeys::new(&vapid.public, &[1; 16]).is_some());
        assert!(BrowserKeys::new(&vapid.public, &[1; 15]).is_none());
        assert!(BrowserKeys::new(&vapid.public[..64], &[1; 16]).is_none());
        let mut off_the_curve = vapid.public;
        off_the_curve[40] ^= 1;
        assert!(BrowserKeys::new(&off_the_curve, &[1; 16]).is_none());
        // The point at infinity.
        assert!(BrowserKeys::new(&[0], &[1; 16]).is_none());
    }

    #[test]
    fn the_signature_names_the_service_and_ends_within_a_day() {
        let vapid = Vapid::derive(&[7; 32]);
        assert_eq!(
            vapid.public,
            Vapid::derive(&[7; 32]).public,
            "stays the same"
        );
        assert_ne!(vapid.public, Vapid::derive(&[8; 32]).public);
        let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
        let header = vapid.authorization(
            "https://push.example.com",
            "https://gefuel.example.org",
            now,
        );
        let (token, key) = header
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(decode(key), vapid.public);
        let (claims, signature) = token.rsplit_once('.').unwrap();
        VerifyingKey::from_sec1_bytes(&vapid.public)
            .unwrap()
            .verify(
                claims.as_bytes(),
                &Signature::from_slice(&decode(signature)).unwrap(),
            )
            .unwrap();
        let claims = decode(claims.split_once('.').unwrap().1);
        let claims: serde_json::Value = serde_json::from_slice(&claims).unwrap();
        assert_eq!(claims["aud"], "https://push.example.com");
        assert_eq!(claims["exp"], 1_800_000_000 + 12 * 3600);
        assert_eq!(claims["sub"], "https://gefuel.example.org");
    }
}
