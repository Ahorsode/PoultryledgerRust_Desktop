//! The password is never stored, only an argon2id hash of it, for signing in
//! without internet.

use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;

pub fn hash(password: &str) -> Option<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|error| tracing::error!(%error, "hashing a password failed"))
        .ok()
}

pub fn matches(password: &str, hash: &str) -> bool {
    argon2::PasswordHash::new(hash).is_ok_and(|h| {
        Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_same_password() {
        let h = hash("Hens-and-eggs-42").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(matches("Hens-and-eggs-42", &h));
        assert!(!matches("hens-and-eggs-42", &h));
        assert!(!matches("", &h));
        assert!(!matches("Hens-and-eggs-42", "not a hash"));
        assert_ne!(h, hash("Hens-and-eggs-42").unwrap());
    }
}
