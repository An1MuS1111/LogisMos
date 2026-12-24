use std::fmt;

use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{Error, PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use crate::{AuthError, AuthResult};

/// A password that is allowed for a new account. Every new hash needs one, so the length
/// rule cannot be skipped.
pub struct Password(String);

impl Password {
    pub fn new(password: String) -> AuthResult<Self> {
        if (15..=128).contains(&password.chars().count()) {
            Ok(Self(password))
        } else {
            Err(AuthError::PasswordLength)
        }
    }
}

// Hand-written so the password never ends up in logs.
impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(<redacted>)")
    }
}

fn hasher() -> Argon2<'static> {
    // 64 MiB of memory, 3 passes, 1 lane
    let params = Params::new(64 * 1024, 3, 1, None).expect("valid argon2 params");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

pub fn hash_password(password: &Password) -> Result<String, Error> {
    let hash = hasher().hash_password(password.0.as_bytes())?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, stored: &str) -> Result<bool, Error> {
    let stored = PasswordHash::new(stored)?;
    match hasher().verify_password(password.as_bytes(), &stored) {
        Ok(()) => Ok(true),
        Err(Error::PasswordInvalid) => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn password(text: &str) -> Password {
        Password::new(text.to_owned()).unwrap()
    }

    #[test]
    fn hashes_and_verifies() {
        let hash = hash_password(&password("correct horse battery")).unwrap();
        assert!(hash.starts_with("$argon2id$v=19$m=65536,t=3,p=1$"));
        assert!(verify_password("correct horse battery", &hash).unwrap());
        assert!(!verify_password("wrong", &hash).unwrap());
    }

    #[test]
    fn length_is_counted_in_characters() {
        for (len, ok) in [
            (0, false),
            (14, false),
            (15, true),
            (128, true),
            (129, false),
        ] {
            assert_eq!(Password::new("é".repeat(len)).is_ok(), ok, "{len}");
        }
    }

    #[test]
    fn debug_hides_the_password() {
        let debug = format!("{:?}", password("correct horse battery"));
        assert!(!debug.contains("horse"));
    }
}
