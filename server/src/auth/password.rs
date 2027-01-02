//! Password hashing and password-strength checks.
//!
//! Hashing is CPU-heavy and blocking, so callers run it on the blocking pool.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use getrandom::fill;

use crate::error::{AppError, Result};

/// Shortest password the server accepts.
pub const MIN_PASSWORD_LEN: usize = 8;

/// Longest password the server accepts, in bytes.
///
/// Argon2 itself has no limit; the cap keeps a request body from tying up the
/// blocking pool.
pub const MAX_PASSWORD_LEN: usize = 1024;

/// Check that a new password is acceptable.
///
/// # Errors
///
/// Returns a `400` error when the password is empty, too short, too long, or
/// does not contain a visible character.
pub fn validate(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::bad_request(
            "password_too_short",
            format!("the password must be at least {MIN_PASSWORD_LEN} characters"),
        ));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::bad_request(
            "password_too_long",
            "the password is too long",
        ));
    }
    if password.trim().is_empty() {
        return Err(AppError::bad_request(
            "password_blank",
            "the password must contain a visible character",
        ));
    }
    Ok(())
}

/// Hash a password with Argon2id.
///
/// # Errors
///
/// Returns an internal error when the hasher fails, which only happens on a
/// broken build or an exhausted random source.
pub fn hash(password: &str) -> Result<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|error| AppError::internal("password_hash", error.to_string()))?;
    Ok(hash.to_string())
}

/// Check a password against a stored hash.
///
/// # Errors
///
/// Returns an internal error when the stored hash cannot be parsed. A wrong
/// password is `Ok(false)`.
pub fn verify(password: &str, stored: &str) -> Result<bool> {
    let parsed = PasswordHash::new(stored)
        .map_err(|error| AppError::internal("password_verify", error.to_string()))?;
    match Argon2::default().verify_password(password.as_bytes(), &parsed) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::PasswordInvalid) => Ok(false),
        Err(error) => Err(AppError::internal("password_verify", error.to_string())),
    }
}

/// A one-time code printed at first start, used to set the password.
#[derive(Debug, Clone)]
pub struct SetupCode {
    /// The code shown in the server log.
    pub code: String,
    /// Unix milliseconds after which the code stops working.
    pub expires_at: i64,
}

impl SetupCode {
    /// Generate a code that is easy to copy from a terminal: eight characters
    /// from an unambiguous uppercase alphabet.
    #[must_use]
    pub fn generate(now: i64, ttl_ms: i64) -> Self {
        const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut bytes = [0u8; 8];
        fill(&mut bytes).expect("the operating system random source is available");
        let code = bytes
            .iter()
            .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
            .collect();
        Self {
            code,
            expires_at: now + ttl_ms,
        }
    }

    /// Whether the code still accepts attempts.
    #[must_use]
    pub fn is_valid_at(&self, now: i64) -> bool {
        now < self.expires_at
    }

    /// Compare a submitted code without leaking where it differs.
    #[must_use]
    pub fn matches(&self, submitted: &str) -> bool {
        let expected = self.code.as_bytes();
        let submitted = submitted.trim().as_bytes();
        if expected.len() != submitted.len() {
            return false;
        }
        expected
            .iter()
            .zip(submitted)
            .fold(0u8, |acc, (left, right)| acc | (left ^ right))
            == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies() {
        let stored = hash("correct horse battery").expect("hash");
        assert!(verify("correct horse battery", &stored).expect("verify"));
        assert!(!verify("wrong password", &stored).expect("verify"));
    }

    #[test]
    fn two_hashes_of_one_password_differ() {
        let first = hash("correct horse battery").expect("hash");
        let second = hash("correct horse battery").expect("hash");
        assert_ne!(first, second);
    }

    #[test]
    fn rejects_short_blank_and_huge_passwords() {
        assert!(validate("short").is_err());
        assert!(validate("        ").is_err());
        assert!(validate(&"a".repeat(MAX_PASSWORD_LEN + 1)).is_err());
        assert!(validate("long enough").is_ok());
    }

    #[test]
    fn setup_codes_expire_and_match_exactly() {
        let code = SetupCode::generate(1_000, 100);
        assert!(code.is_valid_at(1_099));
        assert!(!code.is_valid_at(1_100));
        assert!(code.matches(&code.code));
        assert!(!code.matches("AAAAAAAA"));
    }
}
