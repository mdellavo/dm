//! Web Push: telling players on their own devices that a round has been played, even
//! with the game closed.
//!
//! Each device that opts in gives the server a subscription: an endpoint at its
//! browser's push service (Google's, Mozilla's, Apple's or Microsoft's) and the keys
//! to encrypt for it. To notify it, the server encrypts a small JSON message for that
//! device (RFC 8291) and POSTs it to the endpoint, signed with the server's own key
//! (VAPID, RFC 8292) so the push service knows who's sending. The service worker
//! (`web/public/sw.js`) shows it.
//!
//! Endpoints come from browsers, so only the push services' own hosts are accepted,
//! or anyone could have the server POST wherever they liked.

use std::time::Duration;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit, Nonce};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// How long a push service keeps trying to deliver: a "your move" from longer ago is
/// no use.
pub const TTL_SECS: u32 = 12 * 60 * 60;
/// The size of the one record a message is sent in. Anything bigger is refused.
const RECORD_SIZE: u32 = 4096;
const MAX_MESSAGE: usize = RECORD_SIZE as usize - 17 - 1;

/// The push services browsers use, and their subdomains.
const PUSH_HOSTS: [&str; 5] = ["fcm.googleapis.com", "android.googleapis.com", "push.services.mozilla.com", "push.apple.com", "notify.windows.com"];

/// A device that wants notifications, as its browser describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub keys: Keys,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    /// The device's P-256 public key, uncompressed, base64url.
    pub p256dh: String,
    /// A 16-byte secret shared with the device, base64url.
    pub auth: String,
}

/// What happened to a notification.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    Delivered,
    /// The device has unsubscribed, or the subscription expired: forget it.
    Gone,
}

#[derive(Clone)]
pub struct Push {
    key: SigningKey,
    public_key: String,
    /// Who to contact about this server's pushes: an https URL or a mailto.
    subject: String,
    /// Tests send to a local fake push service.
    any_endpoint: bool,
    http: reqwest::Client,
}

impl Push {
    /// From the server's private key: 32 bytes, base64url (see `generate_key`).
    pub fn new(private_key: &str, subject: String) -> Result<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(private_key.trim().trim_end_matches('=')).context("DM_VAPID_PRIVATE_KEY isn't base64url")?;
        let secret = SecretKey::from_slice(&bytes).map_err(|_| anyhow!("DM_VAPID_PRIVATE_KEY isn't a P-256 private key"))?;
        let public_key = URL_SAFE_NO_PAD.encode(secret.public_key().to_encoded_point(false).as_bytes());
        let http = reqwest::Client::builder().timeout(Duration::from_secs(15)).build()?;
        Ok(Self { key: SigningKey::from(secret), public_key, subject, any_endpoint: false, http })
    }

    /// Accepts any endpoint, for tests against a local fake push service.
    pub fn allowing_any_endpoint(mut self) -> Self {
        self.any_endpoint = true;
        self
    }

    /// The server's public key, which browsers subscribe with.
    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    /// Whether a subscription can be used: an endpoint at a real push service, and
    /// keys of the right sizes.
    pub fn check(&self, subscription: &Subscription) -> Result<()> {
        let url = reqwest::Url::parse(&subscription.endpoint).context("the endpoint isn't a URL")?;
        let host = url.host_str().unwrap_or_default();
        let known = url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && PUSH_HOSTS.iter().any(|known| host == *known || host.ends_with(&format!(".{known}")));
        if !(known || self.any_endpoint) || subscription.endpoint.len() > 1000 {
            bail!("that isn't a push service this server sends to");
        }
        if decode(&subscription.keys.p256dh)?.len() != 65 || decode(&subscription.keys.auth)?.len() != 16 {
            bail!("the subscription's keys are the wrong size");
        }
        Ok(())
    }

    /// Sends `message` to one device. `topic` stands for what it's about: a newer
    /// message with the same topic replaces one still waiting to be delivered.
    pub async fn send(&self, subscription: &Subscription, message: &[u8], topic: &str) -> Result<Sent> {
        self.check(subscription)?;
        let body = encrypt(&decode(&subscription.keys.p256dh)?, &decode(&subscription.keys.auth)?, message, random_secret(), rand::random())?;
        let url = reqwest::Url::parse(&subscription.endpoint)?;
        let audience = url.origin().ascii_serialization();
        let expires = crate::db::now_ms() / 1000 + 12 * 60 * 60;
        let token = vapid_token(&self.key, &audience, &self.subject, expires);
        let response = self
            .http
            .post(url)
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .header("TTL", TTL_SECS.to_string())
            .header("Urgency", "normal")
            .header("Topic", topic)
            .header("Authorization", format!("vapid t={token}, k={}", self.public_key))
            .body(body)
            .send()
            .await?;
        match response.status().as_u16() {
            200..=299 => Ok(Sent::Delivered),
            404 | 410 => Ok(Sent::Gone),
            status => bail!("the push service answered {status}: {}", response.text().await.unwrap_or_default().chars().take(200).collect::<String>()),
        }
    }
}

/// A new server key pair, base64url: the private key for DM_VAPID_PRIVATE_KEY, and
/// the public key browsers will be given.
pub fn generate_key() -> (String, String) {
    let secret = random_secret();
    let public = secret.public_key().to_encoded_point(false);
    (URL_SAFE_NO_PAD.encode(secret.to_bytes()), URL_SAFE_NO_PAD.encode(public.as_bytes()))
}

fn random_secret() -> SecretKey {
    // Almost every 32 random bytes is a valid key; try again in the rare case not.
    loop {
        if let Ok(secret) = SecretKey::from_slice(&rand::random::<[u8; 32]>()) {
            return secret;
        }
    }
}

fn decode(text: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text.trim().trim_end_matches('=')).context("not base64url")
}

/// Encrypts a message for one device, as one aes128gcm record (RFC 8291, RFC 8188):
/// a header carrying `salt` and the server's one-off public key, then the message.
fn encrypt(device_key: &[u8], auth: &[u8], message: &[u8], one_off: SecretKey, salt: [u8; 16]) -> Result<Vec<u8>> {
    if message.len() > MAX_MESSAGE {
        bail!("a push message can be at most {MAX_MESSAGE} bytes");
    }
    let device = PublicKey::from_sec1_bytes(device_key).map_err(|_| anyhow!("the device's key isn't a P-256 point"))?;
    let one_off_public = one_off.public_key().to_encoded_point(false);
    let shared = p256::ecdh::diffie_hellman(one_off.to_nonzero_scalar(), device.as_affine());

    // The device's auth secret and the shared secret make the key material...
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(device_key);
    info.extend_from_slice(one_off_public.as_bytes());
    let mut material = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes().as_slice()).expand(&info, &mut material).map_err(|_| anyhow!("HKDF failed"))?;
    // ...and that, with the salt, the content key and nonce.
    let keys = Hkdf::<Sha256>::new(Some(&salt), &material);
    let (mut key, mut nonce) = ([0u8; 16], [0u8; 12]);
    keys.expand(b"Content-Encoding: aes128gcm\0", &mut key).map_err(|_| anyhow!("HKDF failed"))?;
    keys.expand(b"Content-Encoding: nonce\0", &mut nonce).map_err(|_| anyhow!("HKDF failed"))?;

    // One record, so it's the last: the message, then the delimiter 2.
    let mut record = message.to_vec();
    record.push(2);
    let sealed = Aes128Gcm::new_from_slice(&key)?.encrypt(Nonce::from_slice(&nonce), record.as_slice()).map_err(|_| anyhow!("encryption failed"))?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + sealed.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(one_off_public.as_bytes().len() as u8);
    body.extend_from_slice(one_off_public.as_bytes());
    body.extend_from_slice(&sealed);
    Ok(body)
}

/// The signed token that tells a push service which server is sending (VAPID): a JWT,
/// ES256, for the endpoint's origin.
fn vapid_token(key: &SigningKey, audience: &str, subject: &str, expires: i64) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = URL_SAFE_NO_PAD.encode(serde_json::json!({"aud": audience, "exp": expires, "sub": subject}).to_string());
    let signed = format!("{header}.{claims}");
    let signature: Signature = key.sign(signed.as_bytes());
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
}

/// The other end: what a device does to read a message. The server never needs it;
/// tests use it to check what was sent.
pub fn decrypt(device: &SecretKey, auth: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    let salt = body.get(..16).context("too short")?;
    let id_len = *body.get(20).context("too short")? as usize;
    let one_off = PublicKey::from_sec1_bytes(body.get(21..21 + id_len).context("too short")?).map_err(|_| anyhow!("bad key"))?;
    let shared = p256::ecdh::diffie_hellman(device.to_nonzero_scalar(), one_off.as_affine());
    let device_public = device.public_key().to_encoded_point(false);
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(device_public.as_bytes());
    info.extend_from_slice(&body[21..21 + id_len]);
    let mut material = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes().as_slice()).expand(&info, &mut material).map_err(|_| anyhow!("HKDF failed"))?;
    let keys = Hkdf::<Sha256>::new(Some(salt), &material);
    let (mut key, mut nonce) = ([0u8; 16], [0u8; 12]);
    keys.expand(b"Content-Encoding: aes128gcm\0", &mut key).map_err(|_| anyhow!("HKDF failed"))?;
    keys.expand(b"Content-Encoding: nonce\0", &mut nonce).map_err(|_| anyhow!("HKDF failed"))?;
    let mut record = Aes128Gcm::new_from_slice(&key)?.decrypt(Nonce::from_slice(&nonce), &body[21 + id_len..]).map_err(|_| anyhow!("decryption failed"))?;
    if record.pop() != Some(2) {
        bail!("not a last record");
    }
    Ok(record)
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::VerifyingKey;
    use p256::ecdsa::signature::Verifier;

    use super::*;

    fn device() -> (SecretKey, Subscription, Vec<u8>) {
        let secret = random_secret();
        let auth: [u8; 16] = rand::random();
        let keys = Keys { p256dh: URL_SAFE_NO_PAD.encode(secret.public_key().to_encoded_point(false).as_bytes()), auth: URL_SAFE_NO_PAD.encode(auth) };
        (secret, Subscription { endpoint: "https://fcm.googleapis.com/fcm/send/abc".to_string(), keys }, auth.to_vec())
    }

    #[test]
    fn a_device_can_read_what_is_sent_to_it() {
        let (secret, subscription, auth) = device();
        let message = br#"{"title":"Your move"}"#;
        let body = encrypt(&decode(&subscription.keys.p256dh).unwrap(), &auth, message, random_secret(), rand::random()).unwrap();
        assert_eq!(&body[16..20], &4096u32.to_be_bytes(), "the record size");
        assert_eq!(body[20], 65, "the one-off key's length");
        assert_eq!(decrypt(&secret, &auth, &body).unwrap(), message);
        // Another device, or the wrong auth secret, can't.
        let (other, _, _) = device();
        assert!(decrypt(&other, &auth, &body).is_err());
        assert!(decrypt(&secret, &[0; 16], &body).is_err());
        assert!(encrypt(&decode(&subscription.keys.p256dh).unwrap(), &auth, &[b'x'; 5000], random_secret(), rand::random()).is_err(), "too big");
    }

    /// RFC 8291's own worked example (Section 5 and Appendix A), byte for byte, so
    /// what's sent is what browsers expect, not only what this file can read back.
    #[test]
    fn matches_the_rfc_example() {
        let bytes = |text: &str| decode(text).unwrap();
        let server = SecretKey::from_slice(&bytes("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw")).unwrap();
        let device_public = bytes("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4");
        let auth = bytes("BTBZMqHH6r4Tts7J_aSIgg");
        let salt: [u8; 16] = bytes("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let body = encrypt(&device_public, &auth, b"When I grow up, I want to be a watermelon", server, salt).unwrap();
        let mut expected = bytes("DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8");
        expected.extend(bytes("8pfeW0KbunFT06SuDKoJH9Ql87S1QUrdirN6GcG7sFz1y1sqLgVi1VhjVkHsUoEsbI_0LpXMuGvnzQ"));
        assert_eq!(body, expected);
        let device = SecretKey::from_slice(&bytes("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94")).unwrap();
        assert_eq!(decrypt(&device, &auth, &body).unwrap(), b"When I grow up, I want to be a watermelon");
    }

    #[test]
    fn signs_for_the_push_service() {
        let (private, public) = generate_key();
        let push = Push::new(&private, "https://dm.example.com".to_string()).unwrap();
        assert_eq!(push.public_key(), public);
        let token = vapid_token(&push.key, "https://fcm.googleapis.com", "https://dm.example.com", 2_000_000_000);
        let (signed, signature) = token.rsplit_once('.').unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(signed.split('.').nth(1).unwrap()).unwrap()).unwrap();
        assert_eq!(claims, serde_json::json!({"aud": "https://fcm.googleapis.com", "exp": 2_000_000_000, "sub": "https://dm.example.com"}));
        let verifying = VerifyingKey::from_sec1_bytes(&URL_SAFE_NO_PAD.decode(&public).unwrap()).unwrap();
        let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap();
        assert!(verifying.verify(signed.as_bytes(), &signature).is_ok());
    }

    #[test]
    fn sends_only_to_push_services() {
        let (private, _) = generate_key();
        let push = Push::new(&private, "https://dm.example.com".to_string()).unwrap();
        let (_, good, _) = device();
        assert!(push.check(&good).is_ok());
        for endpoint in [
            "https://updates.push.services.mozilla.com/wpush/v2/abc",
            "https://web.push.apple.com/abc",
            "https://wns2-par02p.notify.windows.com/w/?token=abc",
        ] {
            assert!(push.check(&Subscription { endpoint: endpoint.to_string(), ..good.clone() }).is_ok(), "{endpoint}");
        }
        for endpoint in [
            "http://fcm.googleapis.com/fcm/send/abc",
            "https://fcm.googleapis.com.evil.example/abc",
            "https://evilfcm.googleapis.com.example/abc",
            "https://169.254.169.254/latest/meta-data",
            "https://fcm.googleapis.com:8443/abc",
            "https://user@fcm.googleapis.com/abc",
            "https://localhost/abc",
            "not a url",
        ] {
            assert!(push.check(&Subscription { endpoint: endpoint.to_string(), ..good.clone() }).is_err(), "{endpoint}");
        }
        let short = Subscription { keys: Keys { auth: URL_SAFE_NO_PAD.encode([0u8; 8]), ..good.keys.clone() }, ..good.clone() };
        assert!(push.check(&short).is_err());
        assert!(Push::new("not-a-key", String::new()).is_err());
    }
}
