//! The licence the server signs for each farm (`src/lib/desktop/license-blob.ts`
//! in the web app): `<payload>.<signature>`, base64url, Ed25519.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ed25519_dalek::pkcs8::DecodePublicKey;
use ed25519_dalek::{Signature, VerifyingKey};
use pl_domain::time;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct License {
    pub farm_id: String,
    pub hardware_id: String,
    /// TRIAL, PAID, GRACE or LOCKED.
    pub status: String,
    pub tier: String,
    pub expires_at: Option<String>,
    pub grace_ends_at: Option<String>,
    pub issued_at: String,
}

pub const RENEW: &str =
    "The farm's plan has ended, so records can be read but not changed. Renew it on the website, then sync.";

/// The licence, if the signature is the server's. `public_key` is base64 of the
/// key's DER (SPKI) form.
pub fn read(blob: &str, public_key: &str) -> Option<License> {
    let key = VerifyingKey::from_public_key_der(&STANDARD.decode(public_key).ok()?).ok()?;
    let (payload, signature) = blob.split_once('.')?;
    let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).ok()?).ok()?;
    key.verify_strict(payload.as_bytes(), &signature).ok()?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()
}

impl License {
    /// Why records may not be changed now, if so. Reading always stays possible.
    pub fn read_only(&self, now: &str) -> Option<&'static str> {
        // Turning the clock back does not make a licence younger than its issue.
        let now = time::normalize(now)
            .unwrap_or_default()
            .max(self.issued_at.clone());
        let ended = self.grace_ends_at.as_ref().is_some_and(|end| *end <= now);
        (self.status == "LOCKED" || ended).then_some(RENEW)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn signed(license: &License, key: &SigningKey) -> String {
        let payload = URL_SAFE_NO_PAD.encode(serde_json::to_string(license).unwrap());
        let signature = URL_SAFE_NO_PAD.encode(key.sign(payload.as_bytes()).to_bytes());
        format!("{payload}.{signature}")
    }
    fn public(key: &SigningKey) -> String {
        // The fixed start of an Ed25519 key in DER form, as openssl writes it.
        let mut der = vec![48, 42, 48, 5, 6, 3, 43, 101, 112, 3, 33, 0];
        der.extend(key.verifying_key().to_bytes());
        STANDARD.encode(der)
    }
    fn trial() -> License {
        License {
            farm_id: "f1".into(),
            hardware_id: "PC".into(),
            status: "TRIAL".into(),
            tier: "PREMIUM".into(),
            expires_at: Some("2026-12-30T00:00:00.000Z".into()),
            grace_ends_at: Some("2027-01-02T00:00:00.000Z".into()),
            issued_at: "2026-12-22T00:00:00.000Z".into(),
        }
    }

    #[test]
    fn only_the_servers_signature_counts() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let blob = signed(&trial(), &key);
        assert_eq!(read(&blob, &public(&key)), Some(trial()));
        assert_eq!(
            read(&blob, &public(&SigningKey::from_bytes(&[8; 32]))),
            None
        );
        let (_, signature) = blob.split_once('.').unwrap();
        let better = License {
            status: "PAID".into(),
            grace_ends_at: None,
            ..trial()
        };
        let forged = URL_SAFE_NO_PAD.encode(serde_json::to_string(&better).unwrap());
        assert_eq!(read(&format!("{forged}.{signature}"), &public(&key)), None);
        assert_eq!(read("nonsense", &public(&key)), None);
    }

    #[test]
    fn records_stay_readable_only_after_the_grace_days() {
        let l = trial();
        assert_eq!(l.read_only("2026-12-31T00:00:00.000Z"), None);
        assert_eq!(l.read_only("2027-01-02T00:00:00.000Z"), Some(RENEW));
        // A plan without an end date has none here either.
        let forever = License {
            grace_ends_at: None,
            status: "PAID".into(),
            ..trial()
        };
        assert_eq!(forever.read_only("2040-01-01T00:00:00.000Z"), None);
        let locked = License {
            status: "LOCKED".into(),
            ..forever
        };
        assert_eq!(locked.read_only("2020-01-01T00:00:00.000Z"), Some(RENEW));
        // The clock was turned back after the plan had ended.
        let late = License {
            issued_at: "2027-02-01T00:00:00.000Z".into(),
            ..trial()
        };
        assert_eq!(late.read_only("2026-12-25T00:00:00.000Z"), Some(RENEW));
    }
}
